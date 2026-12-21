//! The code map (`.nasaq/local/codemap.json`, not committed): the project's files with their
//! language and size, so impact analysis and the canvas can see the code without walking it again.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ExistingError;

/// Schema version of the code map.
pub const CODEMAP_SCHEMA: u32 = 1;

/// One file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub path: String,
    pub language: Option<String>,
    pub bytes: u64,
}

/// The code map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodeMap {
    pub codemap: u32,
    pub files: Vec<File>,
    pub languages: BTreeMap<String, u32>,
    pub created_unix: u64,
}

/// `.nasaq/local/codemap.json`.
pub fn path(root: &Path) -> std::path::PathBuf {
    root.join(".nasaq").join("local").join("codemap.json")
}

/// The code map of `root` now (reads only).
pub fn build(root: &Path) -> CodeMap {
    let (list, _) = nasaq_intake::discover::files(root);
    let mut languages = BTreeMap::new();
    let files = list
        .into_iter()
        .filter(|f| !f.starts_with(".nasaq/"))
        .map(|f| {
            let language = nasaq_intake::discover::language_of(&f).map(String::from);
            if let Some(l) = &language {
                *languages.entry(l.clone()).or_insert(0) += 1;
            }
            let bytes = std::fs::metadata(root.join(&f)).map(|m| m.len()).unwrap_or(0);
            File { path: f, language, bytes }
        })
        .collect();
    CodeMap { codemap: CODEMAP_SCHEMA, files, languages, created_unix: nasaq_mimar::store::now_unix() }
}

/// Builds and writes the code map; returns how many files it has.
pub fn write(root: &Path) -> Result<usize, ExistingError> {
    let map = build(root);
    let text = serde_json::to_string(&map).map_err(|e| ExistingError::Parse(e.to_string()))?;
    nasaq_storage::write_atomic(&path(root), text.as_bytes())?;
    Ok(map.files.len())
}

/// The saved code map's paths, if there is one.
pub fn paths(root: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(path(root)).ok()?;
    let map: CodeMap = serde_json::from_str(&text).ok()?;
    Some(map.files.into_iter().map(|f| f.path).collect())
}
