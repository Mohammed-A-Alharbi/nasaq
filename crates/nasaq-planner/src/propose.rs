//! AI edit proposals (pipeline.md §13): the planner answers an instruction with a patch and its
//! reasons; nothing changes until a person accepts it. The same patch loop adds a new request to
//! a plan that already exists (a delta revision).

use std::path::Path;

use nasaq_domain::NewEvent;
use nasaq_mimar::modes::{self, Mode};
use nasaq_mimar::*;
use serde_json::{Map, Value, json};

use crate::{Call, Model, PlannerError, Spend, prompt};

/// A patch the planner proposed, checked against the live plan.
pub struct Proposed {
    pub patch: Patch,
    pub rationale: String,
    pub report: Report,
    pub diff: Diff,
}

/// The patch in a `plan_patch` answer, with keys that don't belong to an op dropped.
pub fn to_patch(output: &Value, base_rev: u32) -> Result<Patch, String> {
    let mut ops = Vec::new();
    for (i, op) in output["ops"].as_array().into_iter().flatten().enumerate() {
        let name = op["op"].as_str().unwrap_or_default();
        let keep: &[&str] = match name {
            "add" => &["parent", "ref", "node"],
            "update" => &["code", "set"],
            "move" => &["code", "to"],
            "supersede" => &["code", "reason"],
            other => return Err(format!("op {i}: `{other}` isn't an op (add, update, move, supersede)")),
        };
        let mut o = Map::new();
        o.insert("op".into(), json!(name));
        for k in keep {
            match op.get(*k) {
                Some(Value::Null) | None if *k == "parent" => {
                    o.insert("parent".into(), Value::Null);
                }
                Some(Value::Null) | None => {}
                Some(v) => {
                    o.insert((*k).into(), v.clone());
                }
            }
        }
        ops.push(Value::Object(o));
    }
    let v = json!({ "patch": 1, "base_rev": base_rev, "summary": output["summary"], "ops": ops });
    serde_json::from_value(v).map_err(|e| format!("not a valid patch: {e}"))
}

/// Asks for a patch with `input` until it applies to the live plan with no validator errors, at
/// most `1 + rounds` calls. Returns the last patch that applied (with its errors, if any).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn patch_loop(
    model: &dyn Model,
    root: &Path,
    store: &PlanStore,
    mode: Option<&Mode>,
    route: &str,
    max_tokens: u32,
    input: String,
    purpose: &str,
    rounds: u32,
    spend: &mut Spend,
) -> Result<Proposed, String> {
    let live = store.live().map_err(|e| e.to_string())?.ok_or("there's no live plan")?;
    let mut prompt_text = input.clone();
    let mut last: Option<Proposed> = None;
    let mut last_err = String::new();
    for round in 0..=rounds {
        let call = Call {
            step: "patch".into(),
            purpose: if round == 0 { purpose.into() } else { "fix".into() },
            route: route.into(),
            max_tokens,
            input: prompt_text.clone(),
        };
        let answer = model.call(root, &call).await?;
        spend.add(&answer);
        let problems = match to_patch(&answer.output, live.meta.rev) {
            Err(e) => vec![e],
            Ok(patch) => match store.preview_patch(&patch, mode) {
                Err(e) => vec![e.to_string()],
                Ok((_, report, diff)) => {
                    let errors = report.error_lines();
                    let rationale = answer.output["rationale"].as_str().unwrap_or_default().to_string();
                    last = Some(Proposed { patch, rationale, report, diff });
                    if errors.is_empty() {
                        return Ok(last.take().expect("set just above"));
                    }
                    errors
                }
            },
        };
        last_err = problems.join("; ");
        prompt_text = prompt::fix_patch(&input, &answer.output, &problems);
    }
    last.ok_or(last_err)
}

fn mode_of(root: &Path, plan: &Plan) -> Option<Mode> {
    let all = modes::load(root).ok()?;
    modes::find(&all, &plan.meta.mode).cloned()
}

/// Asks the planner for a patch that does `instruction`, and saves it as an open proposal.
pub async fn propose(
    root: &Path,
    model: &dyn Model,
    instruction: &str,
    nodes: &[String],
    record: &(dyn Fn(NewEvent) + Send + Sync),
) -> Result<Proposal, PlannerError> {
    if instruction.trim().is_empty() {
        return Err(PlannerError::Input("say what to change".into()));
    }
    let store = PlanStore::new(root);
    let live = store.live()?.ok_or(MimarError::NoPlan)?;
    for n in nodes {
        if live.find(n).is_none() {
            return Err(PlannerError::Input(format!("the plan has no node {n}")));
        }
    }
    let mode = mode_of(root, &live);
    let (route, max_tokens, rounds) = match &mode {
        Some(m) => (m.route.clone(), m.max_tokens.min(16_000), m.fix_rounds),
        None => ("route:balanced".to_string(), 16_000, 2),
    };
    let route = if route.contains(':') { route } else { format!("route:{route}") };
    let mut spend = Spend::default();
    let input = prompt::propose(&live, instruction, nodes);
    let p = patch_loop(model, root, &store, mode.as_ref(), &route, max_tokens, input, "propose", rounds, &mut spend)
        .await
        .map_err(PlannerError::Model)?;
    let proposal = store.add_proposal(Proposal {
        proposal: 1,
        id: String::new(),
        base_rev: live.meta.rev,
        instruction: instruction.trim().to_string(),
        nodes: nodes.to_vec(),
        status: ProposalStatus::Open,
        rationale: p.rationale,
        patch: p.patch,
        validation: p.report,
        diff: p.diff,
        model: spend.model.clone(),
        cost_usd: spend.cost_usd,
        created_unix: store::now_unix(),
        decided_unix: None,
        accepted_rev: None,
        comment: None,
    })?;
    record(NewEvent::new("plan.proposal_created").payload(json!({
        "proposal": proposal.id, "base_rev": proposal.base_rev, "errors": proposal.validation.errors,
        "model": proposal.model, "cost_usd": proposal.cost_usd,
    })));
    Ok(proposal)
}

fn open(store: &PlanStore, id: &str) -> Result<Proposal, PlannerError> {
    let p = store.proposal(&id.to_uppercase())?;
    if p.status != ProposalStatus::Open {
        return Err(PlannerError::Input(format!("{} is {}, not open", p.id, p.status.name())));
    }
    Ok(p)
}

/// Applies proposal `id` to the live plan as a new revision. A proposal made on an older
/// revision is applied when its ops still fit; else it becomes `stale` and this is a conflict.
pub fn accept(
    root: &Path,
    id: &str,
    by: &str,
    record: &dyn Fn(NewEvent),
) -> Result<(Saved, Diff, Proposal), PlannerError> {
    let store = PlanStore::new(root);
    let mut p = open(&store, id)?;
    let live = store.live()?.ok_or(MimarError::NoPlan)?;
    let mut patch = p.patch.clone();
    patch.base_rev = Some(live.meta.rev);
    let cause = Cause {
        kind: CauseKind::Proposal,
        by: by.to_string(),
        summary: if patch.summary.is_empty() { p.instruction.clone() } else { patch.summary.clone() },
        proposal: Some(p.id.clone()),
    };
    let mode = mode_of(root, &live);
    match store.apply_patch(&patch, cause, mode.as_ref()) {
        Ok((saved, diff)) => {
            for ev in crate::revision_events(Some(&live), &saved.plan) {
                record(ev);
            }
            p.status = ProposalStatus::Accepted;
            p.decided_unix = Some(store::now_unix());
            p.accepted_rev = Some(saved.plan.meta.rev);
            store.save_proposal(&p)?;
            record(NewEvent::new("plan.proposal_accepted").payload(json!({
                "proposal": p.id, "rev": saved.plan.meta.rev, "by": by,
            })));
            Ok((saved, diff, p))
        }
        Err(MimarError::Patch(e)) if p.base_rev != live.meta.rev => {
            p.status = ProposalStatus::Stale;
            p.decided_unix = Some(store::now_unix());
            p.comment = Some(format!("no longer fits rev {}: {e}", live.meta.rev));
            store.save_proposal(&p)?;
            Err(MimarError::Conflict { base: p.base_rev, live: live.meta.rev }.into())
        }
        Err(e) => Err(e.into()),
    }
}

/// Rejects proposal `id`, keeping it with the comment.
pub fn reject(
    root: &Path,
    id: &str,
    comment: Option<&str>,
    by: &str,
    record: &dyn Fn(NewEvent),
) -> Result<Proposal, PlannerError> {
    let store = PlanStore::new(root);
    let mut p = open(&store, id)?;
    p.status = ProposalStatus::Rejected;
    p.decided_unix = Some(store::now_unix());
    p.comment = comment.map(str::trim).filter(|c| !c.is_empty()).map(String::from);
    store.save_proposal(&p)?;
    record(
        NewEvent::new("plan.proposal_rejected").payload(json!({ "proposal": p.id, "by": by, "comment": p.comment })),
    );
    Ok(p)
}
