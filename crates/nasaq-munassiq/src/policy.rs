//! The failure and conflict policy (ADR 0025), pure code: what happens to a brick after a failed
//! attempt or a merge conflict. A coordinator model may only choose among the options this code
//! offers ([`crate::coordinator`]).

use nasaq_banna::BrickRun;
use nasaq_mimar::validate::overlaps;
use nasaq_mimar::{Acceptance, Node};

/// A transient model error is retried by the coordinator this many times on the same model
/// (after the agent loop's own retries).
pub const TRANSIENT_RETRIES: usize = 1;
/// A reviewer that failed is asked again this many times.
pub const REVIEWER_RETRIES: usize = 2;
/// Provider outages in a row, across bricks, that pause the run.
pub const OUTAGES_TO_PAUSE: u32 = 3;

/// A brick's models besides the one it has: from its MIMAR+ assignment, resolved.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Models {
    /// `fallback`, in order, as `provider:model`.
    pub fallback: Vec<String>,
    /// Escalate after this many failed attempts on a route.
    pub escalate_after: Option<u32>,
    /// The route one up, and its model now.
    pub escalate_to: Option<(String, String)>,
}

/// What the coordinator does after a failed attempt.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// The same model again (a transient error, a reviewer that failed).
    Retry,
    /// The next model of the assignment's `fallback`.
    Fallback(String),
    /// One route up: the route and its model.
    Escalate(String, String),
    /// Another attempt as it is (attempts are left).
    Again,
    /// Nothing until the budget allows (the attempt didn't count).
    Wait,
    /// No attempt or model left.
    Blocked(String),
    /// Blocked, and every attempt failed verification: the plan may be wrong.
    SendBack(String),
}

impl Action {
    /// The protocol's name (`run_failure.action`).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Retry => "retry",
            Self::Fallback(_) => "fallback",
            Self::Escalate(..) => "escalate",
            Self::Again | Self::Wait => "again",
            Self::Blocked(_) => "blocked",
            Self::SendBack(_) => "send_back",
        }
    }
}

/// The action for `b` after its attempt ended in `rework` or `blocked`, with `models` it may move
/// to. `kind` is the last failure's kind (`None`: an attempt that came back without a recorded
/// failure, such as no changes).
pub fn after_failure(b: &BrickRun, models: &Models) -> Action {
    let last = b.failures.last().filter(|f| f.attempt == b.attempt && f.action.is_none());
    let kind = last.map_or("verification", |f| f.kind.as_str());
    let since_model: Vec<&nasaq_banna::run::Failure> =
        b.failures.iter().rev().take_while(|f| f.model == b.builder.model).collect();
    let used_up = b.attempt >= b.max_attempts;
    match kind {
        "transient" => {
            let n = since_model.iter().filter(|f| f.kind == "transient").count();
            if n <= TRANSIENT_RETRIES { Action::Retry } else { next_model(b, models) }
        }
        "provider" => next_model(b, models),
        "reviewer" => {
            let n = since_model.iter().filter(|f| f.kind == "reviewer").count();
            if n <= REVIEWER_RETRIES {
                Action::Retry
            } else {
                Action::Blocked("the reviewer's model kept failing".into())
            }
        }
        "budget" => Action::Wait,
        "interrupted" => Action::Again,
        _ => {
            let counted: Vec<&nasaq_banna::run::Failure> =
                b.failures.iter().filter(|f| matches!(f.kind.as_str(), "verification" | "limit")).collect();
            if used_up {
                let why = format!(
                    "{} attempts used: {}",
                    b.attempt,
                    b.reason.clone().unwrap_or_else(|| "the last one didn't pass".into())
                );
                return if !counted.is_empty() && counted.iter().all(|f| f.kind == "verification") {
                    Action::SendBack(why)
                } else {
                    Action::Blocked(why)
                };
            }
            let on_route = since_model.iter().filter(|f| matches!(f.kind.as_str(), "verification" | "limit")).count();
            match (&models.escalate_to, models.escalate_after) {
                (Some((route, model)), Some(after))
                    if b.escalated.is_none() && on_route as u32 >= after.max(1) && model != &b.builder.model =>
                {
                    Action::Escalate(route.clone(), model.clone())
                }
                _ => Action::Again,
            }
        }
    }
}

/// The next model after a provider failure: a fallback not tried yet, else one route up, else
/// blocked.
fn next_model(b: &BrickRun, models: &Models) -> Action {
    if let Some(m) = models.fallback.iter().find(|m| !b.models_tried.contains(m) && **m != b.builder.model) {
        return Action::Fallback(m.clone());
    }
    if let Some((route, model)) = &models.escalate_to
        && b.escalated.is_none()
        && !b.models_tried.contains(model)
    {
        return Action::Escalate(route.clone(), model.clone());
    }
    Action::Blocked(format!(
        "no model left: {} failed",
        if b.models_tried.is_empty() { b.builder.model.clone() } else { b.models_tried.join(", ") }
    ))
}

/// What to do with a merge conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnConflict {
    /// The brick's builder rebases and resolves (a rework attempt).
    Rebase,
    /// Code adds an integration brick.
    IntegrationBrick,
}

impl OnConflict {
    /// The protocol's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rebase => "rebase",
            Self::IntegrationBrick => "integration_brick",
        }
    }
}

/// Code's default for a conflict on `files` of a brick with `touches` that conflicted `before`
/// times: the first time, and only inside its own touch set, the builder rebases and resolves.
pub fn on_conflict(before: u32, files: &[String], touches: &[String]) -> OnConflict {
    let inside = files.iter().all(|f| touches.iter().any(|t| overlaps(f, t)));
    if before == 0 && inside { OnConflict::Rebase } else { OnConflict::IntegrationBrick }
}

/// The code of the integration brick for `code`.
pub fn integration_code(code: &str) -> String {
    format!("{code}-int")
}

/// The contract of the integration brick for `orig`: it applies `orig`'s changes on the run
/// branch and resolves the conflicts in `files` with the bricks already merged (`merged`). Its
/// touch set is `orig`'s and the conflicting files, set by code; its acceptance is both bricks'.
pub fn integration_node(orig: &Node, files: &[String], merged: &[&Node]) -> Node {
    let mut n = orig.clone();
    n.id = integration_code(&orig.id);
    n.title = format!("Integrate {} with the run branch", orig.id);
    n.statement = format!(
        "Brick {} conflicts with bricks already merged ({}) in: {}. Keep what both sides do.",
        orig.id,
        merged.iter().map(|m| m.id.as_str()).collect::<Vec<_>>().join(", "),
        files.join(", ")
    );
    n.deliverable =
        format!("{} merged into the run branch with the conflicts in {} resolved", orig.id, files.join(", "));
    for f in files {
        if !n.touches.iter().any(|t| overlaps(f, t)) {
            n.touches.push(f.clone());
        }
    }
    let mut acc: Vec<Acceptance> = orig.acceptance.clone();
    for m in merged {
        for a in &m.acceptance {
            if !acc.iter().any(|x| x.text == a.text && x.check == a.check) {
                acc.push(a.clone());
            }
        }
    }
    n.acceptance = acc;
    n.depends_on = Vec::new();
    n.children = Vec::new();
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_banna::run::{Builder, Escalated, Failure};
    use nasaq_mimar::NodeType;

    fn brick(model: &str) -> BrickRun {
        BrickRun {
            brick: "1.1".into(),
            attempt: 1,
            max_attempts: 3,
            builder: Builder { model: model.into(), ..Builder::default() },
            models_tried: vec![model.into()],
            ..BrickRun::default()
        }
    }

    fn fail(b: &mut BrickRun, kind: &str) {
        let (attempt, model) = (b.attempt, b.builder.model.clone());
        b.failures.push(Failure { attempt, kind: kind.into(), model, ..Failure::default() });
    }

    fn models() -> Models {
        Models {
            fallback: vec!["p:b".into(), "p:c".into()],
            escalate_after: Some(2),
            escalate_to: Some(("balanced".into(), "p:big".into())),
        }
    }

    #[test]
    fn provider_failures_fall_back_then_escalate_then_block() {
        let mut b = brick("p:a");
        fail(&mut b, "provider");
        assert_eq!(after_failure(&b, &models()), Action::Fallback("p:b".into()));
        b.models_tried = vec!["p:a".into(), "p:b".into(), "p:c".into()];
        b.builder.model = "p:c".into();
        fail(&mut b, "provider");
        assert_eq!(after_failure(&b, &models()), Action::Escalate("balanced".into(), "p:big".into()));
        b.escalated = Some(Escalated::default());
        assert!(matches!(after_failure(&b, &models()), Action::Blocked(_)));
    }

    #[test]
    fn transient_errors_retry_once_then_fall_back() {
        let mut b = brick("p:a");
        fail(&mut b, "transient");
        assert_eq!(after_failure(&b, &models()), Action::Retry);
        b.attempt = 2;
        fail(&mut b, "transient");
        assert_eq!(after_failure(&b, &models()), Action::Fallback("p:b".into()));
        fail(&mut b, "budget");
        b.failures.last_mut().unwrap().attempt = 2;
        b.failures.iter_mut().rev().nth(1).unwrap().action = Some("fallback".into());
        assert_eq!(after_failure(&b, &models()), Action::Wait);
    }

    #[test]
    fn verification_failures_escalate_then_send_back() {
        let mut b = brick("p:a");
        fail(&mut b, "verification");
        assert_eq!(after_failure(&b, &models()), Action::Again);
        b.attempt = 2;
        fail(&mut b, "verification");
        assert_eq!(after_failure(&b, &models()), Action::Escalate("balanced".into(), "p:big".into()));
        b.escalated = Some(Escalated::default());
        b.attempt = 3;
        fail(&mut b, "verification");
        assert!(matches!(after_failure(&b, &models()), Action::SendBack(_)), "all verification: the plan may be wrong");
        fail(&mut b, "limit");
        assert!(matches!(after_failure(&b, &models()), Action::Blocked(_)));
    }

    #[test]
    fn conflicts_rebase_first_then_an_integration_brick() {
        let t = vec!["src/**".to_string()];
        assert_eq!(on_conflict(0, &["src/a.rs".into()], &t), OnConflict::Rebase);
        assert_eq!(on_conflict(1, &["src/a.rs".into()], &t), OnConflict::IntegrationBrick);
        assert_eq!(on_conflict(0, &["README.md".into()], &t), OnConflict::IntegrationBrick, "outside its touch set");
        let mut a = Node::new("1.1", NodeType::Brick, "A");
        a.touches = vec!["src/a.rs".into()];
        a.acceptance = vec![Acceptance { text: "a works".into(), check: Some("cargo test a".into()) }];
        let mut m = Node::new("1.2", NodeType::Brick, "B");
        m.acceptance = vec![Acceptance { text: "b works".into(), check: None }];
        let n = integration_node(&a, &["src/a.rs".into(), "src/shared.rs".into()], &[&m]);
        assert_eq!(n.id, "1.1-int");
        assert_eq!(n.touches, ["src/a.rs", "src/shared.rs"]);
        assert_eq!(n.acceptance.len(), 2);
    }
}
