//! Plugging readers in (pipeline.md §5.5): PDFs, Word files and images are read by Qurra that live
//! outside this crate (the application runs the `document.read` and `image.read` capabilities), and
//! gate G0 is answered by whoever is in front of the screen. Both are traits, so intake stays free
//! of model calls and of any particular front end.

use std::path::PathBuf;

use futures_util::future::BoxFuture;

use crate::model::{Confidence, Need, SourceKind, Structure};

/// One file for a reader.
#[derive(Debug, Clone)]
pub struct ReadJob {
    /// The project folder.
    pub root: PathBuf,
    /// `SRC3`.
    pub source: String,
    /// The name the user knows it by.
    pub name: String,
    pub kind: SourceKind,
    /// The local copy to read (inside the project).
    pub file: PathBuf,
    /// The source's local folder, for page images and other working files.
    pub dir: PathBuf,
}

/// The text of one page, and how it was got.
#[derive(Debug, Clone, PartialEq)]
pub struct PageOut {
    pub page: u32,
    pub text: String,
    /// `text-layer`, `python-docx`, `ocr:tesseract`, `vision:<provider:model>`, `unread`.
    pub method: String,
    pub confidence: Confidence,
    pub cost_usd: Option<f64>,
}

/// What a local read found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadOut {
    /// Every page, read or not (an unread page has method `unread` and low confidence).
    pub pages: Vec<PageOut>,
    pub page_count: u32,
    /// Pages a model step could read.
    pub needs: Vec<Need>,
    pub flags: Vec<String>,
    pub structure: Structure,
    /// The digest's description (`PDF: 12 pages, "Spend caps"`), when the reader has one.
    pub summary: Option<String>,
}

/// The model a model step would use, and what it would cost per page.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelPlan {
    /// `provider:model`.
    pub model: String,
    /// Where it runs: true for a model on this computer (it may be used under `never`).
    pub local: bool,
    pub per_page_usd: Option<f64>,
}

/// Reads PDFs, Word files and images.
pub trait Reader: Send + Sync {
    /// The local pass: built-in and local tools only, nothing leaves the computer. Pages it can't
    /// read come back as `needs`, never dropped. `Err`: the file couldn't be read at all (with what
    /// to do about it).
    fn read<'a>(&'a self, job: &'a ReadJob) -> BoxFuture<'a, Result<ReadOut, String>>;

    /// The model step for `pages` (`ocr` or `vision` through the model registry): one call per
    /// page. Pages it couldn't do are left out of the answer.
    fn read_with_model<'a>(
        &'a self,
        job: &'a ReadJob,
        pages: &'a [u32],
        capability: &'a str,
    ) -> BoxFuture<'a, Result<Vec<PageOut>, String>>;

    /// The model the registry would use for `capability`, if one is reachable.
    fn model_plan(&self, capability: &str) -> Option<ModelPlan>;
}

/// Pages waiting for gate G0, as shown to the person who decides.
#[derive(Debug, Clone, PartialEq)]
pub struct GateItem {
    pub request: String,
    pub source: String,
    pub name: String,
    pub pages: String,
    pub capability: String,
    /// `provider:model`, when one is reachable.
    pub model: Option<String>,
    pub estimated_cost_usd: Option<f64>,
    pub reason: String,
}

/// The answer at gate G0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateAnswer {
    /// Send these pages to the model now.
    Approve,
    /// Don't send them; they stay flagged as unread.
    Deny,
    /// Nobody can answer now: they wait (`source approve`), and the request needs input.
    Later,
}

/// Answers gate G0, once per request for all its waiting pages.
pub trait Gate: Send + Sync {
    /// Decides on `items`.
    fn decide<'a>(&'a self, items: &'a [GateItem]) -> BoxFuture<'a, GateAnswer>;
}

/// A gate nobody is at: every item waits.
pub struct Later;

impl Gate for Later {
    fn decide<'a>(&'a self, _items: &'a [GateItem]) -> BoxFuture<'a, GateAnswer> {
        Box::pin(async { GateAnswer::Later })
    }
}
