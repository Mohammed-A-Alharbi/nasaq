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
    let local = root.join(".nasaq").join("local");
    let dir = root.join(DIR);
    std::fs::create_dir_all(&dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    let ignore = local.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "# Local to this computer: never committed.\n*\n")
            .with_context(|| format!("couldn't write {}", ignore.display()))?;
    }
    Ok(dir)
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

fn size(bytes: u64) -> String {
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
