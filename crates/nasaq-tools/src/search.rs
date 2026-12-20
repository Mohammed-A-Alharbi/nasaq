//! search_glob and search_grep (.gitignore-aware).

use futures_util::future::BoxFuture;
use globset::GlobBuilder;
use ignore::WalkBuilder;
use nasaq_domain::{Capability, Subject, ToolSpec, Value};
use regex::RegexBuilder;
use serde_json::json;

use crate::{Tool, ToolContext, ToolOutput, arg_str, path_subject};

const MAX_RESULTS: usize = 200;
const MAX_GREP_FILE: u64 = 2 * 1024 * 1024;

fn walker(ctx: &ToolContext, args: &Value) -> Result<(std::path::PathBuf, WalkBuilder), ToolOutput> {
    let base = match args.get("path").and_then(Value::as_str) {
        Some(p) if !p.is_empty() => ctx.resolve(p).map_err(ToolOutput::err)?,
        _ => ctx.root().to_path_buf(),
    };
    if !base.exists() {
        return Err(ToolOutput::err(format!("`{}` does not exist", ctx.display(&base))));
    }
    let mut w = WalkBuilder::new(&base);
    w.hidden(false).git_ignore(true).git_exclude(true).require_git(false).filter_entry(|e| e.file_name() != ".git");
    Ok((base, w))
}

fn rel_to(base: &std::path::Path, p: &std::path::Path) -> String {
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

pub struct Glob;

impl Tool for Glob {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "search_glob".into(),
            description: "Find files by glob pattern, e.g. `**/*.rs` or `src/**/test_*.py`. \
                Respects .gitignore. Returns workspace-relative paths."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "Glob, matched against paths relative to `path`" },
                    "path": { "type": "string", "description": "Folder to search (default: workspace root)" }
                },
                "required": ["pattern"]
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
            let pattern = match arg_str(&args, "pattern") {
                Ok(p) => p,
                Err(o) => return o,
            };
            let matcher = match GlobBuilder::new(pattern)
                .literal_separator(true)
                .case_insensitive(nasaq_platform::paths::case_insensitive())
                .build()
            {
                Ok(g) => g.compile_matcher(),
                Err(e) => return ToolOutput::err(format!("bad glob: {e}")),
            };
            let (base, w) = match walker(ctx, &args) {
                Ok(v) => v,
                Err(o) => return o,
            };
            let mut found = Vec::new();
            for entry in w.build().flatten() {
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    continue;
                }
                let rel = rel_to(&base, entry.path());
                if matcher.is_match(&rel) {
                    found.push(ctx.display(entry.path()));
                }
            }
            found.sort();
            let total = found.len();
            if total == 0 {
                return ToolOutput::ok("No files matched.");
            }
            let mut out = found.into_iter().take(MAX_RESULTS).collect::<Vec<_>>().join("\n");
            if total > MAX_RESULTS {
                out.push_str(&format!("\n… {} more; narrow the pattern", total - MAX_RESULTS));
            }
            ToolOutput::ok(out)
        })
    }
}

pub struct Grep;

impl Tool for Grep {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "search_grep".into(),
            description: "Search file contents with a regular expression (Rust regex syntax). \
                Respects .gitignore. Returns `path:line: text`."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "Regular expression" },
                    "path": { "type": "string", "description": "Folder or file to search (default: workspace root)" },
                    "glob": { "type": "string", "description": "Only search files matching this glob, e.g. `*.ts`" },
                    "case_insensitive": { "type": "boolean" }
                },
                "required": ["pattern"]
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
            let pattern = match arg_str(&args, "pattern") {
                Ok(p) => p,
                Err(o) => return o,
            };
            let re = match RegexBuilder::new(pattern)
                .case_insensitive(args["case_insensitive"].as_bool().unwrap_or(false))
                .build()
            {
                Ok(r) => r,
                Err(e) => return ToolOutput::err(format!("bad regex: {e}")),
            };
            let file_glob = match args.get("glob").and_then(Value::as_str) {
                Some(g) => {
                    match GlobBuilder::new(g).case_insensitive(nasaq_platform::paths::case_insensitive()).build() {
                        Ok(g) => Some(g.compile_matcher()),
                        Err(e) => return ToolOutput::err(format!("bad glob: {e}")),
                    }
                }
                None => None,
            };
            let (base, w) = match walker(ctx, &args) {
                Ok(v) => v,
                Err(o) => return o,
            };
            let mut hits = Vec::new();
            let mut more = 0usize;
            for entry in w.build().flatten() {
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    continue;
                }
                let path = entry.path();
                if let Some(g) = &file_glob {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if !g.is_match(&name) && !g.is_match(rel_to(&base, path)) {
                        continue;
                    }
                }
                if entry.metadata().map(|m| m.len() > MAX_GREP_FILE).unwrap_or(true) {
                    continue;
                }
                let Ok(bytes) = std::fs::read(path) else { continue };
                if bytes.iter().take(8192).any(|&b| b == 0) {
                    continue;
                }
                let text = String::from_utf8_lossy(&bytes);
                for (i, line) in text.lines().enumerate() {
                    if re.is_match(line) {
                        if hits.len() < MAX_RESULTS {
                            let line: String = line.trim_end().chars().take(300).collect();
                            hits.push(format!("{}:{}: {}", ctx.display(path), i + 1, line));
                        } else {
                            more += 1;
                        }
                    }
                }
            }
            if hits.is_empty() {
                return ToolOutput::ok("No matches.");
            }
            let mut out = hits.join("\n");
            if more > 0 {
                out.push_str(&format!("\n… {more} more matches; narrow the search"));
            }
            ToolOutput::ok(out)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn glob_and_grep_respect_gitignore() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::write(root.join(".gitignore"), "target/\n").unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {\n    todo!()\n}\n").unwrap();
        std::fs::write(root.join("target/gen.rs"), "todo!()\n").unwrap();
        let ctx = ToolContext::new(root).unwrap();

        let out = Glob.execute(json!({"pattern": "**/*.rs"}), &ctx).await;
        assert_eq!(out.content, "src/main.rs");

        let out = Grep.execute(json!({"pattern": "todo!", "glob": "*.rs"}), &ctx).await;
        assert_eq!(out.content, "src/main.rs:2:     todo!()");
    }
}
