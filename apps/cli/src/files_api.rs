//! The project's files for front ends: list a folder, preview a file, open it in the system app.
//! Everything stays inside the project folder, and files the permission rules treat as secrets
//! (`.env`, keys) are listed but never previewed.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use nasaq_domain::{Capability, Subject, Value};
use nasaq_policy::{Decision, Mode, Policy};
use serde_json::json;

/// The most entries `list_dir` returns for one folder.
const MAX_ENTRIES: usize = 2000;
/// Default and largest preview of a text file.
const TEXT_DEFAULT: u64 = 512 * 1024;
const TEXT_MAX: u64 = 4 * 1024 * 1024;
/// Largest image or PDF sent for preview.
const IMAGE_MAX: u64 = 8 * 1024 * 1024;
const PDF_MAX: u64 = 32 * 1024 * 1024;

/// `root/rel`, refusing anything that leaves `root` (`..`, absolute paths, links pointing out).
pub fn inside(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = rel.trim().trim_start_matches(['/', '\\']);
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| matches!(c, Component::ParentDir | Component::Prefix(_) | Component::RootDir)) {
        bail!("`{rel}` is outside the project");
    }
    let root = dunce(root.canonicalize().with_context(|| format!("can't open {}", root.display()))?);
    let full = root.join(rel_path);
    let real = dunce(full.canonicalize().with_context(|| format!("`{rel}` doesn't exist"))?);
    if !real.starts_with(&root) {
        bail!("`{rel}` points outside the project");
    }
    Ok(real)
}

fn dunce(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    }
}

fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// True when the permission rules never let the agent read `rel` (secrets).
fn secret(rel: &str) -> bool {
    matches!(
        Policy::defaults(Mode::Ask).evaluate("fs_read", Capability::Read, &Subject::Path(rel.into())),
        Decision::Deny(_)
    )
}

/// `dir`: one folder's entries, folders first. `ignored` marks what `.gitignore` leaves out.
pub fn list_dir(root: &Path, rel: &str) -> Result<Value> {
    let dir = inside(root, rel)?;
    if !dir.is_dir() {
        bail!("`{rel}` isn't a folder");
    }
    let root = dunce(root.canonicalize()?);
    let walk = |standard: bool| -> Vec<PathBuf> {
        ignore::WalkBuilder::new(&dir)
            .max_depth(Some(1))
            .hidden(false)
            .standard_filters(standard)
            .hidden(false)
            .require_git(false)
            .build()
            .filter_map(|e| e.ok())
            .map(|e| e.into_path())
            .filter(|p| p != &dir)
            .collect()
    };
    let shown: std::collections::HashSet<PathBuf> = walk(true).into_iter().collect();
    let mut entries: Vec<(bool, String, Value)> = Vec::new();
    for path in walk(false) {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name == ".git" {
            continue;
        }
        let meta = std::fs::symlink_metadata(&path).ok();
        let is_dir = path.is_dir();
        let rel = rel_of(&root, &path);
        entries.push((
            is_dir,
            name.to_lowercase(),
            json!({
                "name": name,
                "path": rel,
                "kind": if is_dir { "dir" } else { "file" },
                "size": if is_dir { Value::Null } else { json!(meta.as_ref().map(|m| m.len()).unwrap_or(0)) },
                "ignored": !shown.contains(&path),
                "secret": !is_dir && secret(&rel),
                "link": meta.is_some_and(|m| m.file_type().is_symlink()),
            }),
        ));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let truncated = entries.len() > MAX_ENTRIES;
    let items: Vec<Value> = entries.into_iter().take(MAX_ENTRIES).map(|(_, _, v)| v).collect();
    Ok(json!({ "type": "dir", "path": rel_of(&root, &dir), "items": items, "truncated": truncated }))
}

/// A short language name from the file name, for highlighting.
fn language(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "rs" => "rust",
        "dart" => "dart",
        "py" => "python",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "jsx" => "jsx",
        "json" | "jsonc" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" => "css",
        "sql" => "sql",
        "sh" | "bash" => "bash",
        "ps1" | "psm1" => "powershell",
        "c" | "h" => "c",
        "cpp" | "cc" | "hpp" => "cpp",
        "go" => "go",
        "java" => "java",
        "kt" => "kotlin",
        "swift" => "swift",
        "xml" => "xml",
        "svg" => "svg",
        _ if lower == "dockerfile" => "dockerfile",
        _ => "text",
    }
}

fn image_type(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    Some(match lower.rsplit('.').next()? {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

/// `file`: a preview of one file. `kind` is `text`, `image`, `pdf`, `binary`, `secret` or `too_large`.
pub fn read_file(root: &Path, rel: &str, max_bytes: Option<u64>) -> Result<Value> {
    let path = inside(root, rel)?;
    if path.is_dir() {
        bail!("`{rel}` is a folder");
    }
    let root = dunce(root.canonicalize()?);
    let rel = rel_of(&root, &path);
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let size = std::fs::metadata(&path)?.len();
    let mut out = json!({ "type": "file", "path": rel, "name": name, "size": size });
    if secret(&rel) {
        out["kind"] = json!("secret");
        return Ok(out);
    }
    if let Some(media) = image_type(&name) {
        if size > IMAGE_MAX {
            out["kind"] = json!("too_large");
            return Ok(out);
        }
        let bytes = std::fs::read(&path)?;
        out["kind"] = json!("image");
        out["media_type"] = json!(media);
        out["data"] = json!(base64::engine::general_purpose::STANDARD.encode(&bytes));
        if media == "image/svg+xml" {
            out["text"] = json!(String::from_utf8_lossy(&bytes));
            out["language"] = json!("svg");
        }
        return Ok(out);
    }
    if name.to_lowercase().ends_with(".pdf") {
        if size > PDF_MAX {
            out["kind"] = json!("too_large");
            return Ok(out);
        }
        out["kind"] = json!("pdf");
        out["media_type"] = json!("application/pdf");
        out["data"] = json!(base64::engine::general_purpose::STANDARD.encode(std::fs::read(&path)?));
        return Ok(out);
    }
    let limit = max_bytes.unwrap_or(TEXT_DEFAULT).clamp(1024, TEXT_MAX);
    let mut bytes = Vec::new();
    use std::io::Read;
    std::fs::File::open(&path)?.take(limit).read_to_end(&mut bytes)?;
    if bytes.iter().take(8192).any(|b| *b == 0) {
        out["kind"] = json!("binary");
        return Ok(out);
    }
    let truncated = size > bytes.len() as u64;
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            // A cut in the middle of a character at the limit is fine; anything else isn't text.
            let valid = e.utf8_error().valid_up_to();
            let bytes = e.into_bytes();
            if !truncated || bytes.len() - valid > 3 {
                out["kind"] = json!("binary");
                return Ok(out);
            }
            String::from_utf8_lossy(&bytes[..valid]).into_owned()
        }
    };
    out["kind"] = json!("text");
    out["language"] = json!(language(&name));
    out["lines"] = json!(text.lines().count());
    out["truncated"] = json!(truncated);
    out["text"] = json!(text);
    Ok(out)
}

/// Opens a project file or folder in the system app, or shows it in the file manager.
pub fn open_path(root: &Path, rel: &str, reveal: bool) -> Result<()> {
    let path = inside(root, rel)?;
    nasaq_platform::open::open_path(&path, reveal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        std::fs::create_dir_all(r.join("src")).unwrap();
        std::fs::create_dir_all(r.join("target/debug")).unwrap();
        std::fs::create_dir_all(r.join(".git")).unwrap();
        std::fs::write(r.join(".gitignore"), "target/\n").unwrap();
        std::fs::write(r.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(r.join("README.md"), "# Hi\n").unwrap();
        std::fs::write(r.join(".env"), "TOKEN=secret\n").unwrap();
        std::fs::write(r.join("logo.png"), [0x89, b'P', b'N', b'G', 0, 0]).unwrap();
        std::fs::write(r.join("blob.bin"), [1, 2, 0, 3]).unwrap();
        d
    }

    #[test]
    fn folders_list_folders_first_mark_ignored_and_secret_and_skip_git() {
        let d = project();
        let v = list_dir(d.path(), "").unwrap();
        let names: Vec<&str> = v["items"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names[..2], ["src", "target"], "{names:?}");
        assert!(!names.contains(&".git"));
        let find = |n: &str| v["items"].as_array().unwrap().iter().find(|e| e["name"] == n).unwrap().clone();
        assert_eq!(find("target")["ignored"], true);
        assert_eq!(find("src")["ignored"], false);
        assert_eq!(find(".env")["secret"], true);
        assert_eq!(find("README.md")["size"], 5);
        let src = list_dir(d.path(), "src").unwrap();
        assert_eq!(src["items"][0]["path"], "src/main.rs");
    }

    #[test]
    fn previews_text_images_binaries_and_hide_secrets() {
        let d = project();
        let t = read_file(d.path(), "src/main.rs", None).unwrap();
        assert_eq!(
            (t["kind"].as_str(), t["language"].as_str(), t["lines"].as_u64()),
            (Some("text"), Some("rust"), Some(1))
        );
        assert_eq!(t["text"], "fn main() {}\n");
        let i = read_file(d.path(), "logo.png", None).unwrap();
        assert_eq!((i["kind"].as_str(), i["media_type"].as_str()), (Some("image"), Some("image/png")));
        assert!(i["data"].as_str().unwrap().starts_with("iVBORw"));
        assert_eq!(read_file(d.path(), "blob.bin", None).unwrap()["kind"], "binary");
        std::fs::write(d.path().join("spec.pdf"), b"%PDF-1.7\n").unwrap();
        let pdf = read_file(d.path(), "spec.pdf", None).unwrap();
        assert_eq!((pdf["kind"].as_str(), pdf["data"].as_str()), (Some("pdf"), Some("JVBERi0xLjcK")));
        let s = read_file(d.path(), ".env", None).unwrap();
        assert_eq!(s["kind"], "secret");
        assert!(s.get("text").is_none(), "a secret's content never leaves the engine");
    }

    #[test]
    fn long_files_are_cut_at_the_limit() {
        let d = project();
        std::fs::write(d.path().join("big.txt"), "é".repeat(4000)).unwrap(); // 8000 bytes
        let v = read_file(d.path(), "big.txt", Some(1025)).unwrap();
        assert_eq!(v["kind"], "text");
        assert_eq!(v["truncated"], true);
        assert_eq!(v["text"].as_str().unwrap().chars().count(), 512, "cut on a character boundary");
    }

    #[test]
    fn nothing_outside_the_project() {
        let d = project();
        assert!(list_dir(d.path(), "..").is_err());
        assert!(read_file(d.path(), "../x", None).is_err());
        assert!(read_file(d.path(), "src/../../x", None).is_err());
        // Absolute paths: a drive prefix is refused; a leading slash is read as project-relative.
        assert!(read_file(d.path(), "C:\\Windows\\win.ini", None).is_err());
        assert!(read_file(d.path(), "/etc/hostname", None).is_err());
        assert_eq!(read_file(d.path(), "/README.md", None).unwrap()["path"], "README.md");
        assert!(read_file(d.path(), "missing.txt", None).is_err());
    }
}
