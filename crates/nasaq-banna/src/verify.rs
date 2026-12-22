//! Verification of an attempt through Al-Mudaqqiq (execution.md §3.3): the diff checks and every
//! acceptance and project check in a clean, detached checkout of the brick's head (removed
//! afterwards), then, when layer 1 passed, the review on a different model.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use nasaq_mimar::Node;
use nasaq_mudaqqiq::{
    CheckResult, CompletionReport, Diff, Layer1, Review, ReviewerChoice, checks, command, diff, layer1, review,
};
use serde_json::json;

use crate::builder::run_checks;
use crate::git::Git;
use crate::settings::Settings;
use crate::{ExecError, ExecHost};

/// What verification found.
#[derive(Debug, Clone)]
pub struct Verification {
    pub checks: Vec<CheckResult>,
    pub layer1: Layer1,
    pub review: Review,
    pub patch: String,
    pub diff: Diff,
    pub verify_secs: u64,
    pub review_secs: u64,
    pub review_tokens: (u64, u64),
    /// The review couldn't run (the model failed): why.
    pub review_error: Option<String>,
    /// Who reviewed: the model that answered, checked again against the builder's.
    pub reviewer: ReviewerChoice,
}

impl Verification {
    /// Layer 1 and the review passed.
    pub fn passed(&self) -> bool {
        self.layer1 == Layer1::Passed && self.review.passed()
    }
}

/// The project checks and the acceptance checks layer 1 runs for `brick`.
pub fn specs(brick: &Node, settings: &Settings) -> Vec<command::CheckSpec> {
    let acc = command::acceptance(brick);
    let mut all = acc.clone();
    all.extend(command::project(&settings.checks, &acc));
    all
}

/// What verification needs.
pub struct VerifyInput<'a> {
    pub host: Arc<dyn ExecHost>,
    pub root: &'a Path,
    pub checkout: &'a Path,
    pub run: &'a str,
    pub brick: &'a Node,
    pub attempt: u32,
    pub base: &'a str,
    pub head: &'a str,
    pub report: Option<&'a CompletionReport>,
    pub settings: &'a Settings,
    pub reviewer: &'a ReviewerChoice,
    /// The builder's `provider:model`.
    pub builder: &'a str,
    /// The container tier: the checks run in a container with the clean checkout (ADR 0028).
    pub sandbox: Option<&'a nasaq_tools::sandbox::Sandbox>,
    /// The builder's worktree: its outputs (ignored files its commands made, ADR 0029) are in
    /// the checkout while the checks run.
    pub worktree: Option<&'a Path>,
}

/// Verifies the attempt from `base` to `head`.
pub async fn verify(v: VerifyInput<'_>) -> Result<Verification, ExecError> {
    let started = Instant::now();
    let git = Git::new(v.root);
    let patch = git.diff(v.base, v.head).await?;
    let parsed = diff::parse(&patch);
    let emit = |c: &CheckResult| {
        v.host.emit(json!({ "type": "check_result", "run": v.run, "brick": v.brick.id, "attempt": v.attempt, "layer": "1", "check": c }));
    };
    let mut results = checks::diff_checks(&parsed, v.brick);
    for r in &results {
        emit(r);
    }
    let specs = specs(v.brick, v.settings);
    if v.settings.checks.is_empty() {
        let r = CheckResult {
            id: "project:0".into(),
            kind: nasaq_mudaqqiq::CheckKind::Project,
            text: "No project checks are configured ([verify] checks in .nasaq/project.toml)".into(),
            command: None,
            ok: false,
            severity: nasaq_mudaqqiq::Severity::Warning,
            exit_code: None,
            timed_out: false,
            ms: 0,
            output_tail: String::new(),
            findings: Vec::new(),
        };
        emit(&r);
        results.push(r);
    }
    // Commands run only when the diff checks don't block: a brick that wrote outside its touch set
    // or added a secret isn't run.
    if layer1(&results) != Layer1::Blocked && !specs.is_empty() {
        git.worktree_detached(v.checkout, v.head).await?;
        if let Some(wt) = v.worktree {
            crate::outputs::take(wt, v.checkout).await;
        }
        let ran = run_checks(
            v.host.as_ref(),
            &specs,
            v.checkout,
            v.settings.timeout_secs,
            (v.run, &v.brick.id, v.attempt, json!("1")),
            v.sandbox,
        )
        .await;
        if let Some(wt) = v.worktree {
            crate::outputs::take(v.checkout, wt).await;
        }
        git.worktree_remove(v.checkout).await;
        results.extend(ran);
    }
    nasaq_mudaqqiq::contested(&mut results, v.report);
    let l1 = layer1(&results);
    let verify_secs = started.elapsed().as_secs();
    let review_started = Instant::now();
    let mut review_error = None;
    let mut tokens = (0, 0);
    let mut reviewer = v.reviewer.clone();
    let review = if l1 != Layer1::Passed {
        Review::skipped("layer 1 failed")
    } else {
        let mut prompt = review::prompt(v.brick, &results, v.report, &patch);
        // The person's request, which the contract is a reading of: names, signatures and formats.
        let plan = nasaq_mimar::PlanStore::new(v.root).live().ok().flatten();
        if let Some(req) = plan.and_then(|p| crate::context::request_text(v.root, &p.meta.request)) {
            let (req, _) =
                crate::context::cut(&nasaq_mudaqqiq::secrets::redact(&req), crate::context::MAX_REQUEST_CHARS);
            prompt = format!(
                "<request note=\"the person's request; the brick builds its part of it, with the names and formats \
                 it gives\">\n{}\n</request>\n\n{prompt}",
                req.trim()
            );
        }
        // A failed review call (the model's answer didn't fit the verdict's form, or the provider
        // failed) is tried once more before it counts against the brick (A53).
        let mut answer = v.host.review(v.root, &v.reviewer.model, prompt.clone()).await;
        if answer.is_err() {
            answer = v.host.review(v.root, &v.reviewer.model, prompt).await;
        }
        match answer {
            Ok(a) => {
                tokens = (a.input_tokens, a.output_tokens);
                // The model that answered decides, whatever was asked for.
                if !review::same_model(&a.model, &reviewer.model) || review::same_model(&a.model, v.builder) {
                    let same = review::same_model(&a.model, v.builder);
                    reviewer = ReviewerChoice {
                        model: a.model.clone(),
                        same_model: same,
                        reason: same
                            .then(|| {
                                "The review ran on the builder's own model, so a person reviews the brick".to_string()
                            })
                            .or(reviewer.reason.clone()),
                    };
                }
                let mut r = Review::from_output(&a.output, &reviewer.model, reviewer.same_model, a.cost_usd);
                // What the builder contested goes to a person (the review gate the engine raises).
                let contested: Vec<u32> =
                    v.report.map(|x| x.contested.iter().map(|c| c.item).collect()).unwrap_or_default();
                r.defer_contested(&contested);
                r
            }
            Err(e) => {
                let e = nasaq_mudaqqiq::secrets::redact(&e);
                review_error = Some(e.clone());
                Review::skipped(format!("the review couldn't run: {e}"))
            }
        }
    };
    Ok(Verification {
        checks: results,
        layer1: l1,
        review,
        patch,
        diff: parsed,
        verify_secs,
        review_secs: review_started.elapsed().as_secs(),
        review_tokens: tokens,
        review_error,
        reviewer,
    })
}
