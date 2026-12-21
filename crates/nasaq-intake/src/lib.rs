//! Istilam, the intake stage (pipeline.md §5, layer 3): a request and its attachments become a
//! `REQ` record, `SRC` sources with digests, extracted text for search, and a classification with
//! the planning mode.
//!
//! - [`text`] is the built-in Qari for text-like files; PDFs, Word files and images are read by a
//!   [`Reader`] the application plugs in (ADR 0008, ADR 0014). This crate never calls a model.
//! - What may go to a model is decided here, from the request, the project's `[sources]` settings
//!   and the default ([`SourcesSettings`], [`effective_cloud`]); gate G0 is a [`Gate`].
//! - Source text is data. Lines that try to instruct an AI are listed under `suspicious`
//!   ([`suspicious`]), never followed.

pub mod chunk;
pub mod classify;
pub mod discover;
pub mod lane;
pub mod model;
pub mod reader;
pub mod search;
pub mod stage;
pub mod state;
pub mod store;
pub mod suspicious;
pub mod text;

use std::path::{Path, PathBuf};

use serde::Deserialize;

pub use lane::FastLaneSettings;
pub use model::*;
pub use reader::{Gate, GateAnswer, GateItem, Later, ModelPlan, PageOut, ReadJob, ReadOut, Reader};
pub use stage::{Classifier, Istilam, TypeAnswer, approve};
pub use state::{ProjectKind, ProjectState, Snapshot};
pub use store::{ReadText, Store};

/// Why an intake operation failed.
#[derive(Debug, thiserror::Error)]
pub enum IntakeError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error(transparent)]
    Storage(#[from] nasaq_storage::StorageError),
    #[error("{path}: {message}")]
    Yaml { path: PathBuf, message: String },
    #[error("no request `{0}` (see `nasaq task list`)")]
    UnknownRequest(String),
    #[error("no source `{0}` (see `nasaq source list`)")]
    UnknownSource(String),
    #[error("{0}")]
    Pages(String),
    #[error(
        "the text of {0} isn't on this computer (it was read on another one); attach the file again to read it here"
    )]
    NotHere(String),
    #[error("{0}")]
    NotAllowed(String),
    #[error("{0}")]
    Input(String),
    #[error("another NASAQ is changing the source index; try again")]
    Busy,
}

/// Result type for this crate.
pub type Result<T> = std::result::Result<T, IntakeError>;

/// The project's `[sources]` settings in `.nasaq/project.toml` (pipeline.md §5.5), and its
/// top-level `local_only` flag.
#[derive(Debug, Clone, PartialEq)]
pub struct SourcesSettings {
    pub cloud: Option<SourcesCloud>,
    /// Most pages one request may send to a model without asking.
    pub max_pages_to_model: u32,
    /// Most USD one request may spend reading without asking.
    pub budget_usd: f64,
    /// A local-only project never sends anything (`cloud` is `never` whatever is set).
    pub local_only: bool,
}

impl Default for SourcesSettings {
    fn default() -> Self {
        Self { cloud: None, max_pages_to_model: 40, budget_usd: 1.0, local_only: false }
    }
}

impl SourcesSettings {
    /// Reads them from the project in `root` (defaults when the file or the table is missing).
    pub fn load(root: &Path) -> Self {
        #[derive(Deserialize, Default)]
        struct Sources {
            cloud: Option<String>,
            max_pages_to_model: Option<u32>,
            budget_usd: Option<f64>,
        }
        #[derive(Deserialize, Default)]
        struct File {
            #[serde(default)]
            local_only: bool,
            #[serde(default)]
            sources: Sources,
        }
        let f: File = std::fs::read_to_string(root.join(".nasaq").join("project.toml"))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default();
        let d = Self::default();
        Self {
            cloud: f.sources.cloud.as_deref().and_then(SourcesCloud::parse),
            max_pages_to_model: f.sources.max_pages_to_model.unwrap_or(d.max_pages_to_model),
            budget_usd: f.sources.budget_usd.filter(|b| *b >= 0.0).unwrap_or(d.budget_usd),
            local_only: f.local_only,
        }
    }
}

/// What may leave the computer for one request, and why: a local-only project forces `never`;
/// then the request's own setting, the project's `[sources] cloud`, and `default` (the general
/// privacy setting, `ask` unless changed).
pub fn effective_cloud(
    request: Option<SourcesCloud>,
    settings: &SourcesSettings,
    default: SourcesCloud,
) -> (SourcesCloud, String) {
    if settings.local_only {
        return (SourcesCloud::Never, "the project is local-only".into());
    }
    if let Some(r) = request {
        return (r, format!("the request says {}", r.name()));
    }
    if let Some(p) = settings.cloud {
        return (p, format!("the project's [sources] cloud is {}", p.name()));
    }
    (default, format!("the default is {}", default.name()))
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::model::*;

    /// A plain text source record.
    pub fn record(id: &str, name: &str) -> SourceRecord {
        SourceRecord {
            id: id.into(),
            name: name.into(),
            path: name.into(),
            kind: SourceKind::Text,
            size: 1,
            sha256: String::new(),
            pages: 1,
            structure: Structure::default(),
            summary: String::new(),
            digest: String::new(),
            method: "builtin".into(),
            confidence: Confidence::High,
            page_reads: Vec::new(),
            cost_usd: 0.0,
            flags: Vec::new(),
            needs: Vec::new(),
            suspicious: Vec::new(),
            requests: Vec::new(),
            added_unix: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_from_project_toml_with_defaults() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(SourcesSettings::load(d.path()), SourcesSettings::default());
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        std::fs::write(
            d.path().join(".nasaq/project.toml"),
            "schema_version = 1\nname = \"x\"\nlocal_only = true\n[sources]\ncloud = \"allow\"\nmax_pages_to_model = 5\nbudget_usd = 0.25\n",
        )
        .unwrap();
        let s = SourcesSettings::load(d.path());
        assert_eq!(
            (s.cloud, s.max_pages_to_model, s.budget_usd, s.local_only),
            (Some(SourcesCloud::Allow), 5, 0.25, true)
        );
    }

    #[test]
    fn the_request_beats_the_project_beats_the_default_and_local_only_beats_all() {
        let mut s = SourcesSettings::default();
        assert_eq!(effective_cloud(None, &s, SourcesCloud::Ask).0, SourcesCloud::Ask);
        s.cloud = Some(SourcesCloud::Allow);
        assert_eq!(effective_cloud(None, &s, SourcesCloud::Ask).0, SourcesCloud::Allow);
        assert_eq!(effective_cloud(Some(SourcesCloud::Never), &s, SourcesCloud::Ask).0, SourcesCloud::Never);
        s.local_only = true;
        let (p, why) = effective_cloud(Some(SourcesCloud::Allow), &s, SourcesCloud::Allow);
        assert_eq!(p, SourcesCloud::Never);
        assert!(why.contains("local-only"));
    }
}
