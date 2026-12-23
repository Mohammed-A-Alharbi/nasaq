//! Files attached to a request. The agent's tools only reach inside the project, so a file from
//! elsewhere (dropped or pasted in a front end) is copied into `.nasaq/local/attachments/`; a file
//! already in the project is referred to where it is. The request then ends with an
//! `<attachments>` block listing the paths, and the agent reads them with its tools and skills,
//! using whichever model the user chose.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use nasaq_domain::Value;

/// Where copies of attached files go, relative to the project root.
pub const DIR: &str = ".nasaq/local/attachments";

/// The largest file that may be attached.
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// One attached file, as the agent will see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    /// The name the user knows it by.
    pub name: String,
    pub bytes: u64,
}

/// Reads the `send` command's `attachments`: `[{"path": "…"}]` for files on disk, or
/// `[{"name": "…", "data": "<base64>"}]` for content without a file (a pasted image).
pub fn from_json(root: &Path, list: &Value) -> Result<Vec<Attached>> {
    let Some(items) = list.as_array() else {
        return if list.is_null() { Ok(Vec::new()) } else { Err(anyhow!("`attachments` must be a list")) };
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if let Some(p) = item["path"].as_str() {
            out.push(add_path(root, Path::new(p))?);
        } else if let (Some(name), Some(data)) = (item["name"].as_str(), item["data"].as_str()) {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(data)
                .with_context(|| format!("attachment {name}: `data` isn't base64"))?;
            out.push(add_bytes(root, name, &bytes)?);
        } else {
            bail!("each attachment needs `path`, or `name` and `data`");
        }
    }
    Ok(out)
}

/// Attaches a file on disk: referred to in place inside the project, copied otherwise.
pub fn add_path(root: &Path, path: &Path) -> Result<Attached> {
    let meta = std::fs::metadata(path).with_context(|| format!("can't attach {}", path.display()))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    if !meta.is_file() {
        bail!("{name} is a folder: attach files, or work in that folder as a project");
    }
    if meta.len() > MAX_BYTES {
        bail!("{name} is larger than {} MB", MAX_BYTES / (1024 * 1024));
    }
    let root = dunce(root.canonicalize().with_context(|| format!("project folder {}", root.display()))?);
    let full = dunce(path.canonicalize().with_context(|| format!("can't attach {}", path.display()))?);
    if let Ok(rel) = full.strip_prefix(&root) {
        return Ok(Attached { path: slash(rel), name, bytes: meta.len() });
    }
    let dest = unique(&prepare(&root)?, &name);
    std::fs::copy(&full, &dest).with_context(|| format!("couldn't copy {name} into the project"))?;
    Ok(Attached { path: slash(dest.strip_prefix(&root).unwrap_or(&dest)), name, bytes: meta.len() })
}

/// Attaches content without a file, saved into the attachments folder as `name`.
pub fn add_bytes(root: &Path, name: &str, bytes: &[u8]) -> Result<Attached> {
    if bytes.len() as u64 > MAX_BYTES {
        bail!("{name} is larger than {} MB", MAX_BYTES / (1024 * 1024));
    }
    let root = dunce(root.canonicalize().with_context(|| format!("project folder {}", root.display()))?);
    let dest = unique(&prepare(&root)?, name);
    nasaq_storage::write_atomic(&dest, bytes).with_context(|| format!("couldn't save {name} into the project"))?;
    Ok(Attached {
        path: slash(dest.strip_prefix(&root).unwrap_or(&dest)),
        name: name.to_string(),
        bytes: bytes.len() as u64,
    })
}

/// The block appended to the request text; empty without attachments.
pub fn note(items: &[Attached]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut s = String::from("\n\n<attachments>\n");
    for a in items {
        s.push_str(&format!("- {} ({}, {})\n", a.path, a.name, size(a.bytes)));
    }
    s.push_str("</attachments>");
    s
}

/// Creates the attachments folder, keeping `.nasaq/local/` out of git.
fn prepare(root: &Path) -> Result<PathBuf> {
    nasaq_storage::local_dir(root, "attachments")
        .with_context(|| format!("couldn't create {}", root.join(DIR).display()))
}

/// `dir/name`, or `dir/stem-2.ext` and so on when taken. The name loses any folder part.
fn unique(dir: &Path, name: &str) -> PathBuf {
    let clean: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .chars()
        .map(|c| if c.is_control() || r#"<>:"|?*"#.contains(c) { '_' } else { c })
        .collect();
    let clean = match clean.trim().trim_matches('.') {
        "" => "file".to_string(),
        c => c.to_string(),
    };
    let first = dir.join(&clean);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (clean.clone(), String::new()),
    };
    (2..).map(|n| dir.join(format!("{stem}-{n}{ext}"))).find(|p| !p.exists()).expect("an unused name exists")
}

fn slash(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// Drops Windows' `\\?\` prefix so paths compare and print normally.
fn dunce(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    }
}

/// The files a paste names, when all of it is paths to existing regular files: what a terminal
/// pastes for a dropped file. Handles quotes (`"C:\a b.png"`, `'…'`), PowerShell's `& ` prefix,
/// `file://` URLs (percent-encoded), `\ ` escaped spaces, `~/`, several paths separated by spaces
/// or new lines, and paths relative to `root`. `None`: it stays text.
pub fn dropped_paths(text: &str, root: &Path, home: Option<&Path>) -> Option<Vec<PathBuf>> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let line = line.strip_prefix("& ").map(str::trim_start).unwrap_or(line);
        // One path with spaces, pasted bare (`C:\My Shots\a.png`).
        let whole = resolve(line, root, home);
        if is_file(&whole) {
            out.push(whole);
            continue;
        }
        for word in words(line) {
            let p = resolve(&word, root, home);
            if !is_file(&p) {
                return None;
            }
            out.push(p);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The `@path` tokens of `text` that name existing regular files (relative to `root`, absolute,
/// `~/…`, or quoted: `@"a b.png"`), with the text left once they are taken out.
pub fn at_files(text: &str, root: &Path, home: Option<&Path>) -> (String, Vec<PathBuf>) {
    let chars: Vec<char> = text.chars().collect();
    let mut kept = String::with_capacity(text.len());
    let mut files = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let starts = chars[i] == '@' && (i == 0 || chars[i - 1].is_whitespace());
        if starts {
            let (token, end) = at_token(&chars, i + 1);
            let p = resolve(&token, root, home);
            if !token.is_empty() && is_file(&p) {
                files.push(p);
                i = end;
                // One space goes with the token, so no double space is left.
                if kept.ends_with(' ') && chars.get(i) == Some(&' ') {
                    i += 1;
                }
                continue;
            }
        }
        kept.push(chars[i]);
        i += 1;
    }
    (kept.trim().to_string(), files)
}

/// The token after an `@` at `start`: quoted, or up to the next space; and where it ends.
fn at_token(chars: &[char], start: usize) -> (String, usize) {
    match chars.get(start) {
        Some(&q @ ('"' | '\'')) => match chars[start + 1..].iter().position(|&c| c == q) {
            Some(n) => (chars[start + 1..start + 1 + n].iter().collect(), start + n + 2),
            None => (String::new(), start),
        },
        _ => {
            let n = chars[start..].iter().position(|c| c.is_whitespace()).unwrap_or(chars.len() - start);
            let mut t: String = chars[start..start + n].iter().collect();
            // A sentence's full stop or comma isn't part of the path.
            while t.ends_with(['.', ',', ';', ':', '!', '?', ')']) && !t.ends_with("..") {
                t.pop();
            }
            let end = start + t.chars().count();
            (t, end)
        }
    }
}

/// The words of a pasted line: quoted words whole, `\ ` as a space in a bare word.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') if cur.is_empty() => quote = Some(c),
            (None, '\\') if chars.peek() == Some(&' ') => {
                cur.push(' ');
                chars.next();
            }
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A pasted word as a path: `file://` URLs decoded, `~/` from `home`, relative to `root`.
fn resolve(word: &str, root: &Path, home: Option<&Path>) -> PathBuf {
    let w = unurl(word.trim().trim_matches(|c| c == '"' || c == '\''));
    if let (Some(rest), Some(h)) = (w.strip_prefix("~/").or_else(|| w.strip_prefix("~\\")), home) {
        return h.join(rest);
    }
    let p = PathBuf::from(&w);
    if p.is_absolute() || w.is_empty() { p } else { root.join(p) }
}

/// A `file://` URL's path, decoded (`file:///C:/a%20b.png` is `C:/a b.png`); other text as it is.
fn unurl(w: &str) -> String {
    let Some(rest) = w.strip_prefix("file://") else { return w.to_string() };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let decoded = percent_decode(rest);
    let b = decoded.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        decoded[1..].to_string()
    } else {
        decoded
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_file(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file())
}

/// An RGBA image (a clipboard picture) as a PNG file.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        bail!("the picture's size doesn't match its pixels");
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().context("couldn't encode the picture")?;
    w.write_image_data(rgba).context("couldn't encode the picture")?;
    w.finish().context("couldn't encode the picture")?;
    Ok(out)
}

/// `1.2 KB`, `3.4 MB`: a size as people read it.
pub fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1024 => format!("{b} B"),
        b if b < 1024 * 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn files_outside_are_copied_and_inside_are_referred_to() {
        let project = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::write(elsewhere.path().join("report.pdf"), b"%PDF-1.7").unwrap();
        std::fs::create_dir(project.path().join("src")).unwrap();
        std::fs::write(project.path().join("src").join("main.py"), b"print(1)").unwrap();

        let list = json!([
            { "path": elsewhere.path().join("report.pdf") },
            { "path": project.path().join("src").join("main.py") },
            { "path": elsewhere.path().join("report.pdf") },
        ]);
        let got = from_json(project.path(), &list).unwrap();
        assert_eq!(got[0].path, ".nasaq/local/attachments/report.pdf");
        assert_eq!(got[1].path, "src/main.py");
        assert_eq!(got[2].path, ".nasaq/local/attachments/report-2.pdf", "a second copy doesn't overwrite");
        assert_eq!(std::fs::read(project.path().join(DIR).join("report.pdf")).unwrap(), b"%PDF-1.7");
        let ignore = std::fs::read_to_string(project.path().join(".nasaq/local/.gitignore")).unwrap();
        assert!(ignore.lines().any(|l| l == "*"));
        assert_eq!(
            note(&got[..2]),
            "\n\n<attachments>\n- .nasaq/local/attachments/report.pdf (report.pdf, 8 B)\n\
             - src/main.py (main.py, 8 B)\n</attachments>"
        );
    }

    #[test]
    fn pasted_content_is_saved_under_a_safe_name() {
        let project = tempfile::tempdir().unwrap();
        let list = json!([{ "name": "../../evil:shot?.png", "data": "iVBORw0KGgo=" }]);
        let got = from_json(project.path(), &list).unwrap();
        assert_eq!(got[0].path, ".nasaq/local/attachments/evil_shot_.png");
        assert_eq!(got[0].bytes, 8);
    }

    #[test]
    fn a_pasted_path_to_a_file_becomes_an_attachment() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::write(root.join("a b.png"), b"x").unwrap();
        std::fs::write(root.join("c.txt"), b"x").unwrap();
        std::fs::create_dir(root.join("docs")).unwrap();
        let ab = root.join("a b.png");
        let c = root.join("c.txt");
        let at = |t: &str| dropped_paths(t, root, Some(root));
        let abs = ab.display().to_string();
        assert_eq!(at(&format!("\"{abs}\"")), Some(vec![ab.clone()]), "double quotes");
        assert_eq!(at(&format!("'{abs}'")), Some(vec![ab.clone()]), "single quotes");
        assert_eq!(at(&format!("& '{abs}'")), Some(vec![ab.clone()]), "PowerShell's & prefix");
        assert_eq!(at(&abs), Some(vec![ab.clone()]), "bare, with a space");
        assert_eq!(at("a\\ b.png"), Some(vec![root.join("a b.png")]), "an escaped space, relative");
        assert_eq!(at("~/c.txt"), Some(vec![root.join("c.txt")]), "home");
        assert_eq!(at(&format!("\"{abs}\" {}", c.display())), Some(vec![ab.clone(), c.clone()]), "two at once");
        assert_eq!(
            at(&format!("{}\n{}\n", c.display(), c.display())),
            Some(vec![c.clone(), c.clone()]),
            "one per line"
        );
        assert_eq!(at("c.txt missing.txt"), None, "one that isn't there keeps it all text");
        assert_eq!(at("docs"), None, "a folder stays text");
        assert_eq!(at("fix the failing test"), None);
        assert_eq!(at(""), None);
        // file:// URLs, percent-encoded, in both forms.
        let slashed = abs.replace('\\', "/").replace(' ', "%20");
        let url = format!("file://{}{slashed}", if slashed.starts_with('/') { "" } else { "/" });
        assert_eq!(at(&url).map(|v| v.len()), Some(1), "{url}");
        assert_eq!(unurl("file:///C:/My%20Shots/a.png"), "C:/My Shots/a.png");
        assert_eq!(unurl("file:///home/me/a%2Bb%E2%9C%93.png"), "/home/me/a+b✓.png");
        assert_eq!(unurl("file://localhost/tmp/x.png"), "/tmp/x.png");
        assert_eq!(unurl("/tmp/100%25"), "/tmp/100%25", "only URLs are decoded");
        assert_eq!(words(r#"& "C:\a b.png" 'x y' z\ w"#), ["&", "C:\\a b.png", "x y", "z w"]);
    }

    #[test]
    fn at_tokens_name_files_and_leave_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").unwrap();
        std::fs::write(root.join("my notes.md"), b"x").unwrap();
        let (text, files) = at_files("explain @src/main.rs, please", root, None);
        assert_eq!((text.as_str(), files), ("explain , please", vec![root.join("src/main.rs")]));
        let (text, files) = at_files("read @\"my notes.md\" and @src/main.rs", root, None);
        assert_eq!(text, "read and");
        assert_eq!(files, vec![root.join("my notes.md"), root.join("src/main.rs")]);
        let abs = format!("@{}", root.join("src").join("main.rs").display());
        assert_eq!(at_files(&abs, root, None).1.len(), 1, "absolute");
        let (text, files) = at_files("mail me@example.com about @missing.rs and @src", root, None);
        assert_eq!((text.as_str(), files.len()), ("mail me@example.com about @missing.rs and @src", 0));
    }

    #[test]
    fn a_clipboard_picture_is_saved_as_png() {
        let bytes = png(2, 1, &[255, 0, 0, 255, 0, 255, 0, 128]).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png(2, 2, &[0; 4]).is_err());
        assert_eq!(size(1536), "1.5 KB");
    }

    #[test]
    fn bad_attachments_are_refused() {
        let project = tempfile::tempdir().unwrap();
        assert!(from_json(project.path(), &Value::Null).unwrap().is_empty());
        assert!(from_json(project.path(), &json!("x")).is_err());
        assert!(from_json(project.path(), &json!([{ "path": project.path().join("missing.txt") }])).is_err());
        let folder = from_json(project.path(), &json!([{ "path": project.path() }])).unwrap_err();
        assert!(format!("{folder:#}").contains("folder"));
        assert!(from_json(project.path(), &json!([{ "name": "a.png", "data": "not base64!" }])).is_err());
        assert!(from_json(project.path(), &json!([{ "other": 1 }])).is_err());
    }
}
