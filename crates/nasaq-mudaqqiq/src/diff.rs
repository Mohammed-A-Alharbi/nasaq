//! A brick's diff, read from `git diff` output: each file with its status, and its added and
//! removed lines with line numbers, for the checks that read the diff.

use serde::{Deserialize, Serialize};

/// What happened to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// One changed line: its number in the new file (added) or the old one (removed), and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub no: u32,
    pub text: String,
}

/// One file of the diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// The path after the change (`/`-separated).
    pub path: String,
    /// The path before a rename.
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub binary: bool,
    pub added: Vec<Line>,
    pub removed: Vec<Line>,
}

/// A whole diff.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Diff {
    pub files: Vec<FileDiff>,
}

/// A file's line counts, as the evidence pack lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStat {
    pub path: String,
    pub status: FileStatus,
    pub added: u32,
    pub removed: u32,
}

impl Diff {
    /// Every path the diff changes (both sides of a rename).
    pub fn paths(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for f in &self.files {
            out.push(f.path.as_str());
            if let Some(o) = &f.old_path {
                out.push(o.as_str());
            }
        }
        out
    }

    /// Lines added and removed in all files.
    pub fn size(&self) -> (u32, u32) {
        self.files.iter().fold((0, 0), |(a, r), f| (a + f.added.len() as u32, r + f.removed.len() as u32))
    }

    /// Per-file counts.
    pub fn stats(&self) -> Vec<FileStat> {
        self.files
            .iter()
            .map(|f| FileStat {
                path: f.path.clone(),
                status: f.status,
                added: f.added.len() as u32,
                removed: f.removed.len() as u32,
            })
            .collect()
    }
}

fn strip_prefix(p: &str) -> String {
    let p = p.trim();
    let p = p.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(p);
    p.strip_prefix("a/").or_else(|| p.strip_prefix("b/")).unwrap_or(p).to_string()
}

/// Reads `git diff --no-color -M` output.
pub fn parse(text: &str) -> Diff {
    let mut files: Vec<FileDiff> = Vec::new();
    let (mut old_no, mut new_no) = (0u32, 0u32);
    let mut in_hunk = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            in_hunk = false;
            // `a/x b/x`: the new path is the second half (paths with spaces are fixed by `+++`).
            let path = rest.rsplit_once(" b/").map(|(_, b)| b.to_string()).unwrap_or_else(|| strip_prefix(rest));
            files.push(FileDiff {
                path,
                old_path: None,
                status: FileStatus::Modified,
                binary: false,
                added: Vec::new(),
                removed: Vec::new(),
            });
            continue;
        }
        let Some(f) = files.last_mut() else { continue };
        if !in_hunk {
            if line.starts_with("new file mode") {
                f.status = FileStatus::Added;
            } else if line.starts_with("deleted file mode") {
                f.status = FileStatus::Deleted;
            } else if let Some(p) = line.strip_prefix("rename from ") {
                f.status = FileStatus::Renamed;
                f.old_path = Some(p.trim().to_string());
            } else if let Some(p) = line.strip_prefix("rename to ") {
                f.path = p.trim().to_string();
            } else if line.starts_with("Binary files ") {
                f.binary = true;
            } else if let Some(p) = line.strip_prefix("+++ ").filter(|p| p.trim() != "/dev/null") {
                f.path = strip_prefix(p);
            } else if let Some(p) =
                line.strip_prefix("--- ").filter(|p| p.trim() != "/dev/null" && f.status == FileStatus::Deleted)
            {
                f.path = strip_prefix(p);
            }
        }
        if let Some(h) = line.strip_prefix("@@ ") {
            in_hunk = true;
            // `-a,b +c,d @@`
            let mut parts = h.split_whitespace();
            let num = |s: Option<&str>| -> u32 {
                s.and_then(|x| x.get(1..)).and_then(|x| x.split(',').next()).and_then(|x| x.parse().ok()).unwrap_or(1)
            };
            old_no = num(parts.next());
            new_no = num(parts.next());
            continue;
        }
        if !in_hunk {
            continue;
        }
        if let Some(t) = line.strip_prefix('+') {
            f.added.push(Line { no: new_no, text: t.to_string() });
            new_no += 1;
        } else if let Some(t) = line.strip_prefix('-') {
            f.removed.push(Line { no: old_no, text: t.to_string() });
            old_no += 1;
        } else if line.starts_with(' ') || line.is_empty() {
            old_no += 1;
            new_no += 1;
        }
    }
    Diff { files }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const SAMPLE: &str = "\
diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,4 @@
 pub fn add(a: i32, b: i32) -> i32 {
-    a - b
+    a + b
+    // fixed
 }
diff --git a/tests/old.rs b/tests/old.rs
deleted file mode 100644
index 3333333..0000000
--- a/tests/old.rs
+++ /dev/null
@@ -1,2 +0,0 @@
-#[test]
-fn t() { assert_eq!(1, 1); }
diff --git a/docs/new.md b/docs/new.md
new file mode 100644
--- /dev/null
+++ b/docs/new.md
@@ -0,0 +1 @@
+hello
diff --git a/a.txt b/b.txt
similarity index 100%
rename from a.txt
rename to b.txt
";

    #[test]
    fn reads_files_statuses_and_numbered_lines() {
        let d = parse(SAMPLE);
        let paths: Vec<_> = d.files.iter().map(|f| (f.path.as_str(), f.status)).collect();
        assert_eq!(
            paths,
            [
                ("src/lib.rs", FileStatus::Modified),
                ("tests/old.rs", FileStatus::Deleted),
                ("docs/new.md", FileStatus::Added),
                ("b.txt", FileStatus::Renamed)
            ]
        );
        let lib = &d.files[0];
        assert_eq!(lib.removed, [Line { no: 2, text: "    a - b".into() }]);
        assert_eq!(lib.added[1], Line { no: 3, text: "    // fixed".into() });
        assert_eq!(d.files[1].removed.len(), 2);
        assert_eq!(d.size(), (3, 3));
        assert!(d.paths().contains(&"a.txt"), "both sides of a rename");
    }
}
