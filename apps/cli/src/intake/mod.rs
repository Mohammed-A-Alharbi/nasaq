//! Istilam in the app (pipeline.md §5): the intake stage with the app's Qurra for PDFs, Word files
//! and images, gate G0 for the terminal and for front ends, the `nasaq task` and `nasaq source`
//! commands, and the engine protocol's intake commands.

pub mod api;
pub mod cli;
pub mod reader;

use std::path::Path;
use std::sync::Arc;

use nasaq_intake::{Gate, Istilam, SourcesCloud, Submitter};
use nasaq_pipeline::Pipeline;

use crate::config::Config;

/// The privacy setting intake falls back to when neither the request nor the project's
/// `[sources] cloud` sets one: the capability setting (project, then default), else `ask`.
pub fn default_cloud(root: &Path) -> SourcesCloud {
    let policy = Config::load().map(|c| crate::capabilities::cloud_policy(&c, root)).unwrap_or_default();
    SourcesCloud::parse(policy.name()).unwrap_or_default()
}

/// The intake stage for `root`, answering gate G0 with `gate`.
pub fn stage(root: &Path, http: &reqwest::Client, gate: Arc<dyn Gate>) -> Istilam {
    let reader = reader::CapReader::new(root, http);
    Istilam::new(Some(Arc::new(reader)), gate, default_cloud(root))
        .with_snapshot(Arc::new(crate::existing::reconciler(http)))
        .with_classifier(Arc::new(crate::existing::RoleClassifier { http: http.clone() }))
}

/// The pipeline with the built stages (intake, the planner) in place of the planned ones.
pub fn pipeline(root: &Path, http: &reqwest::Client, gate: Arc<dyn Gate>) -> Pipeline {
    Pipeline::builtin()
        .replace(Arc::new(stage(root, http, gate)))
        .replace(Arc::new(crate::plan::stage(http)))
        .replace(Arc::new(crate::assign::stage(http)))
        .replace(Arc::new(crate::muassis::stage(http, None)))
}

/// The person at this computer, as a request's submitter. Always `user:local`: `request.yaml` is
/// committed and a project may be public, so the OS account name is never written into it.
pub fn submitter() -> Submitter {
    Submitter::human("local")
}

/// The registered project id of `root` (empty when it isn't registered).
pub fn project_id(root: &Path) -> String {
    crate::store::registry().ok().and_then(|r| r.find(root).ok().flatten()).map(|p| p.id).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_submitter_never_carries_the_os_account_name() {
        assert_eq!(super::submitter().id, "user:local");
    }
}
