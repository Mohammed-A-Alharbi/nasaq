//! fs_read, fs_write, fs_edit.

use futures_util::future::BoxFuture;
use nasaq_domain::{Capability, Subject, ToolSpec, Value};
use serde_json::json;

use crate::{Tool, ToolContext, ToolOutput, arg_str, path_subject};

const MAX_LINES: usize = 2000;
const MAX_LINE_CHARS: usize = 2000;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const BOM: &[u8] = b"\xEF\xBB\xBF";

macro_rules! try_out {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(o) => return o,
        }
    };
}

/// Decoded text file: content without BOM, and how to write it back.
struct TextFile {
    text: String,
    bom: bool,
    crlf: bool,
}

fn load_text(path: &std::path::Path) -> Result<TextFile, ToolOutput> {
    let meta = std::fs::metadata(path).map_err(|e| ToolOutput::err(format!("cannot read: {e}")))?;
    if meta.is_dir() {
        return Err(ToolOutput::err("that is a directory; use search_glob to list files"));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ToolOutput::err(format!("file is too large ({} bytes)", meta.len())));
    }
    let bytes = std::fs::read(path).map_err(|e| ToolOutput::err(format!("cannot read: {e}")))?;
    let (bom, body) = match bytes.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, &bytes[..]),
    };
    if body.iter().take(8192).any(|&b| b == 0) {
        return Err(ToolOutput::err("binary file; not shown"));
    }
    let text = String::from_utf8(body.to_vec()).map_err(|_| ToolOutput::err("file is not valid UTF-8; not shown"))?;
    let crlf = text.contains("\r\n");
    Ok(TextFile { text, bom, crlf })
}

/// Most lines a refused write or edit shows of the file it found.
const UNSEEN_LINES: usize = 300;

/// The refusal for changing a file not read yet. A short text file comes back with its content and
/// counts as read, so the next call can go ahead without a separate fs_read.
fn unseen(path: &std::path::Path, ctx: &ToolContext, action: &str) -> ToolOutput {
    match load_text(path) {
        Ok(f) if f.text.lines().count() <= UNSEEN_LINES => {
            ctx.mark_seen(path);
            let numbered: String = f.text.lines().enumerate().map(|(i, l)| format!("{}\t{l}\n", i + 1)).collect();
            ToolOutput::err(format!(
                "Not {action}: this file exists and hadn't been read. Its current content is below and now \
                 counts as read; call again if you still want to change it.\n{numbered}"
            ))
        }
        _ => ToolOutput::err(format!("Not {action}: read the file with fs_read first")),
    }
}

fn save_text(path: &std::path::Path, text: &str, bom: bool) -> Result<(), ToolOutput> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| ToolOutput::err(format!("cannot create folder: {e}")))?;
    }
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if bom {
        bytes.extend_from_slice(BOM);
    }
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes).map_err(|e| ToolOutput::err(format!("cannot write: {e}")))
}

pub struct Read;

impl Tool for Read {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "fs_read".into(),
            description: "Read a text file in the workspace. Returns numbered lines (`N\\tline`). \
                Use offset/limit to page through long files."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path, relative to the workspace root" },
                    "offset": { "type": "integer", "description": "First line to return (1-based)", "minimum": 1 },
                    "limit": { "type": "integer", "description": "Maximum lines to return (default 2000)", "minimum": 1 }
                },
                "required": ["path"]
            }),
        }
    }
    fn capability(&self) -> Capability {
        Capability::Read
    }
    fn subject(&self, args: &Value, ctx: &ToolContext) -> Subject {
        path_subject(args, ctx, "path")
    }
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let raw = try_out!(arg_str(&args, "path"));
            let path = try_out!(ctx.resolve(raw).map_err(ToolOutput::err));
            let file = try_out!(load_text(&path));
            ctx.mark_seen(&path);
            let offset = args["offset"].as_u64().unwrap_or(1).max(1) as usize;
            let limit = args["limit"].as_u64().map_or(MAX_LINES, |n| (n as usize).clamp(1, MAX_LINES));
            let lines: Vec<&str> = file.text.lines().collect();
            if lines.is_empty() {
                return ToolOutput::ok("(empty file)");
            }
            if offset > lines.len() {
                return ToolOutput::err(format!("offset {offset} is past the end ({} lines)", lines.len()));
            }
            let end = (offset - 1 + limit).min(lines.len());
            let mut out = String::new();
            for (i, line) in lines[offset - 1..end].iter().enumerate() {
                let line: String = if line.chars().count() > MAX_LINE_CHARS {
                    line.chars().take(MAX_LINE_CHARS).collect::<String>() + " …"
                } else {
                    line.to_string()
                };
                out.push_str(&format!("{}\t{}\n", offset + i, line));
            }
            if end < lines.len() {
                out.push_str(&format!("… ({} more lines; continue with offset {})\n", lines.len() - end, end + 1));
            }
            ToolOutput::ok(out)
        })
    }
}

pub struct Write;

impl Tool for Write {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "fs_write".into(),
            description: "Create a file or overwrite it completely. To change part of an existing \
                file, prefer fs_edit. Overwriting an existing file requires reading it first."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path, relative to the workspace root" },
                    "content": { "type": "string", "description": "The complete new file content" }
                },
                "required": ["path", "content"]
            }),
        }
    }
    fn capability(&self) -> Capability {
        Capability::Write
    }
    fn subject(&self, args: &Value, ctx: &ToolContext) -> Subject {
        path_subject(args, ctx, "path")
    }
    fn must_ask(&self, args: &Value, ctx: &ToolContext) -> Option<String> {
        ctx.write_must_ask(args)
    }
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let raw = try_out!(arg_str(&args, "path"));
            let content = try_out!(arg_str(&args, "content"));
            let path = try_out!(ctx.resolve(raw).map_err(ToolOutput::err));
            try_out!(ctx.check_write(&path).map_err(ToolOutput::err));
            let existed = path.exists();
            let mut bom = false;
            let mut content = content.to_string();
            if existed {
                if !ctx.was_seen(&path) {
                    return unseen(&path, ctx, "overwritten");
                }
                if let Ok(old) = load_text(&path) {
                    bom = old.bom;
                    if old.crlf && !content.contains("\r\n") {
                        content = content.replace('\n', "\r\n");
                    }
                }
            }
            try_out!(save_text(&path, &content, bom));
            ctx.mark_seen(&path);
            let verb = if existed { "Overwrote" } else { "Created" };
            ToolOutput::ok(format!("{verb} {} ({} lines)", ctx.display(&path), content.lines().count()))
        })
    }
}

pub struct Edit;

impl Tool for Edit {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "fs_edit".into(),
            description: "Replace exact text in a file. `old_text` must appear exactly once unless \
                `replace_all` is true; include enough surrounding lines to make it unique. Read the \
                file first. Line endings and BOM are preserved."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "old_text": { "type": "string", "description": "Exact text to find (without line-number prefixes)" },
                    "new_text": { "type": "string", "description": "Replacement text" },
                    "replace_all": { "type": "boolean", "description": "Replace every occurrence" }
                },
                "required": ["path", "old_text", "new_text"]
            }),
        }
    }
    fn capability(&self) -> Capability {
        Capability::Write
    }
    fn subject(&self, args: &Value, ctx: &ToolContext) -> Subject {
        path_subject(args, ctx, "path")
    }
    fn must_ask(&self, args: &Value, ctx: &ToolContext) -> Option<String> {
        ctx.write_must_ask(args)
    }
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let raw = try_out!(arg_str(&args, "path"));
            let old = try_out!(arg_str(&args, "old_text"));
            let new = try_out!(arg_str(&args, "new_text"));
            let replace_all = args["replace_all"].as_bool().unwrap_or(false);
            let path = try_out!(ctx.resolve(raw).map_err(ToolOutput::err));
            try_out!(ctx.check_write(&path).map_err(ToolOutput::err));
            if !path.exists() {
                return ToolOutput::err("file does not exist; create it with fs_write");
            }
            if !ctx.was_seen(&path) {
                return unseen(&path, ctx, "edited");
            }
            if old.is_empty() {
                return ToolOutput::err("old_text is empty");
            }
            if old == new {
                return ToolOutput::err("old_text and new_text are identical");
            }
            let file = try_out!(load_text(&path));
            let (old, new) = if file.crlf && !old.contains("\r\n") {
                (old.replace('\n', "\r\n"), new.replace("\r\n", "\n").replace('\n', "\r\n"))
            } else {
                (old.to_string(), new.to_string())
            };
            let count = file.text.matches(&old).count();
            let updated = match (count, replace_all) {
                (0, _) => {
                    return ToolOutput::err(
                        "old_text was not found. Check whitespace and indentation, or re-read the file",
                    );
                }
                (1, _) => file.text.replacen(&old, &new, 1),
                (_, true) => file.text.replace(&old, &new),
                (n, false) => {
                    return ToolOutput::err(format!(
                        "old_text appears {n} times; add surrounding context to make it unique, or set replace_all"
                    ));
                }
            };
            try_out!(save_text(&path, &updated, file.bom));
            let n = if replace_all { count } else { 1 };
            ToolOutput::ok(format!("Edited {} ({n} replacement{})", ctx.display(&path), if n == 1 { "" } else { "s" }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, ToolContext) {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        (dir, ctx)
    }

    #[tokio::test]
    async fn a_write_scope_refuses_paths_outside_the_touch_set_and_nasaqs_records() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/other.rs"), "keep\n").unwrap();
        let touches = crate::TouchSet::new(&["src/lib.rs".into(), "tests/**".into()]).unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap().with_write_scope(touches);
        let ok = Write.execute(json!({"path": "src/lib.rs", "content": "x"}), &ctx).await;
        assert!(!ok.is_error, "{}", ok.content);
        let ok = Write.execute(json!({"path": "tests/a/b.rs", "content": "x"}), &ctx).await;
        assert!(!ok.is_error, "{}", ok.content);
        let out = Write.execute(json!({"path": "src/main.rs", "content": "x"}), &ctx).await;
        assert!(out.is_error && out.content.contains("touch set"), "{}", out.content);
        assert!(!dir.path().join("src/main.rs").exists());
        Read.execute(json!({"path": "src/other.rs"}), &ctx).await;
        let out = Edit.execute(json!({"path": "src/other.rs", "old_text": "keep", "new_text": "gone"}), &ctx).await;
        assert!(out.is_error && out.content.contains("touch set"), "{}", out.content);
        assert_eq!(std::fs::read_to_string(dir.path().join("src/other.rs")).unwrap(), "keep\n");
        let wide = crate::TouchSet::new(&["**".into()]).unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap().with_write_scope(wide);
        let out = Write.execute(json!({"path": ".nasaq/plans/gates.yaml", "content": "x"}), &ctx).await;
        assert!(out.is_error && out.content.contains("own record"), "even `**` never covers gates: {}", out.content);
    }

    #[tokio::test]
    async fn write_requires_read_for_existing() {
        let (dir, ctx) = setup();
        std::fs::write(dir.path().join("a.txt"), "x").unwrap();
        let out = Write.execute(json!({"path": "a.txt", "content": "y"}), &ctx).await;
        assert!(out.is_error);
        Read.execute(json!({"path": "a.txt"}), &ctx).await;
        let out = Write.execute(json!({"path": "a.txt", "content": "y"}), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        let out = Write.execute(json!({"path": "new/b.txt", "content": "z"}), &ctx).await;
        assert!(!out.is_error);
        assert_eq!(std::fs::read_to_string(dir.path().join("new/b.txt")).unwrap(), "z");
    }

    #[tokio::test]
    async fn a_refused_write_shows_the_file_so_the_retry_goes_through() {
        let (dir, ctx) = setup();
        std::fs::write(dir.path().join("stub.py"), "def f():\n    pass\n").unwrap();
        let out = Write.execute(json!({"path": "stub.py", "content": "def f():\n    return 1\n"}), &ctx).await;
        assert!(out.is_error && out.content.contains("1\tdef f():"), "{}", out.content);
        assert_eq!(std::fs::read_to_string(dir.path().join("stub.py")).unwrap(), "def f():\n    pass\n", "not written");
        let out = Write.execute(json!({"path": "stub.py", "content": "def f():\n    return 1\n"}), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
    }

    #[tokio::test]
    async fn read_pages_and_numbers() {
        let (dir, ctx) = setup();
        let text: String = (1..=10).map(|i| format!("line {i}\n")).collect();
        std::fs::write(dir.path().join("f.txt"), text).unwrap();
        let out = Read.execute(json!({"path": "f.txt", "offset": 3, "limit": 2}), &ctx).await;
        assert_eq!(out.content.lines().take(2).collect::<Vec<_>>(), ["3\tline 3", "4\tline 4"]);
        assert!(out.content.contains("continue with offset 5"));
    }

    #[tokio::test]
    async fn edit_unique_and_preserves_crlf_bom() {
        let (dir, ctx) = setup();
        let p = dir.path().join("w.cs");
        std::fs::write(&p, b"\xEF\xBB\xBFa\r\nb\r\na\r\n").unwrap();
        Read.execute(json!({"path": "w.cs"}), &ctx).await;
        let out = Edit.execute(json!({"path": "w.cs", "old_text": "a", "new_text": "c"}), &ctx).await;
        assert!(out.is_error && out.content.contains("2 times"));
        let out = Edit.execute(json!({"path": "w.cs", "old_text": "b\na", "new_text": "B\nA"}), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert_eq!(std::fs::read(&p).unwrap(), b"\xEF\xBB\xBFa\r\nB\r\nA\r\n");
    }

    #[tokio::test]
    async fn rejects_binary() {
        let (dir, ctx) = setup();
        std::fs::write(dir.path().join("x.bin"), [0u8, 1, 2]).unwrap();
        assert!(Read.execute(json!({"path": "x.bin"}), &ctx).await.is_error);
    }
}
