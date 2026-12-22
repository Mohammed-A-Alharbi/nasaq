//! The stage `plan` (pipeline.md §6.4): clarify or assume, Asas, decompose, validate and fix,
//! critic and revise (Mufassal, Shamil), emit the revision, open G1.
//!
//! Input (`plan_request` and `nasaq plan` build it): `request` (`REQ-0003`), `mode?`
//! (`auto`, `lamha`…), `clarification?` (`ask`, `skip`), `feedback?`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use nasaq_domain::NewEvent;
use nasaq_domain::Value;
use nasaq_domain::stage::{ArtifactRef, GateSpec, Question, StageInfo, StageOutcome};
use nasaq_intake::{ChangeType, Clarification, PlanningMode, Store as Intake, SubmitterKind};
use nasaq_mimar::modes::{self, Mode};
use nasaq_mimar::*;
use nasaq_pipeline::{Stage, StageCx};
use serde_json::json;

use crate::draft::{self, Asas};
use crate::prompt::{self, Brief, SourceBrief};
use crate::questions::{self, Asked, Questions, State};
use crate::{Answer, Call, Model, Spend, gate, propose};

/// The planner stage.
pub struct Mukhattit {
    model: Arc<dyn Model>,
}

impl Mukhattit {
    /// The stage, calling the planner role through `model`.
    pub fn new(model: Arc<dyn Model>) -> Self {
        Self { model }
    }
}

/// The stage's input, checked.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanInput {
    pub request: String,
    pub mode: Option<String>,
    pub clarification: Option<Clarification>,
    pub feedback: Option<String>,
}

impl PlanInput {
    /// From the stage input.
    pub fn parse(v: &Value) -> Result<Self, String> {
        let request = v["request"].as_str().map(str::trim).filter(|r| !r.is_empty()).ok_or("`request` is required")?;
        let mode = v["mode"].as_str().map(str::trim).filter(|m| !m.is_empty()).map(String::from);
        let clarification = match v["clarification"].as_str() {
            None => None,
            Some("ask") => Some(Clarification::Ask),
            Some("skip") => Some(Clarification::Skip),
            Some(o) => return Err(format!("clarification must be ask or skip, not `{o}`")),
        };
        let feedback = v["feedback"].as_str().map(str::trim).filter(|f| !f.is_empty()).map(String::from);
        Ok(Self { request: nasaq_intake::store::normalize_request_id(request), mode, clarification, feedback })
    }
}

/// Whether the project has its foundation: Asas in the live plan, or a rules file at the root.
pub fn has_foundation(root: &Path, live: Option<&Plan>) -> bool {
    let in_plan = live.is_some_and(|p| p.tree.iter().any(|n| n.asas && n.status != Status::Superseded));
    in_plan || ["NASAQ.md", "AGENTS.md", "CLAUDE.md"].iter().any(|f| root.join(f).is_file())
}

/// Whether the plan must, may or mustn't have an Asas pillar: required only for a new project
/// without a foundation; allowed when the request changes the foundation; otherwise forbidden.
pub(crate) fn asas_rule(foundation: bool, foundation_change: bool, new_project: bool, small_or_delta: bool) -> Asas {
    match (foundation, foundation_change) {
        (true, true) => Asas::Allowed,
        (false, true) if new_project => Asas::Required,
        (false, true) => Asas::Allowed,
        (true, false) => Asas::Forbidden,
        (false, false) if small_or_delta || !new_project => Asas::Forbidden,
        (false, false) => Asas::Required,
    }
}

/// Up to `limit` project files (relative, `/`), skipping build output and hidden folders.
fn project_files(root: &Path, limit: usize) -> Vec<String> {
    const SKIP: [&str; 8] = ["target", "node_modules", "dist", "build", "out", "vendor", "__pycache__", "venv"];
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries.into_iter().rev() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || SKIP.contains(&name.as_str()) {
                continue;
            }
            let path = e.path();
            if path.is_dir() {
                if depth < 4 {
                    stack.push((path, depth + 1));
                }
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
            }
        }
    }
    out.sort();
    out.truncate(limit);
    out
}

impl Stage for Mukhattit {
    fn info(&self) -> StageInfo {
        StageInfo {
            id: "plan".into(),
            title: "Plan · Al-Mukhattit".into(),
            consumes: vec!["request".into(), "sources".into(), "capabilities".into(), "project-state".into()],
            produces: vec!["mimar".into()],
            gate: Some(GateSpec { id: "G1".into(), title: "Approve the plan".into() }),
            available: true,
        }
    }

    fn run<'a>(&'a self, cx: &'a StageCx) -> BoxFuture<'a, StageOutcome> {
        Box::pin(async move {
            match self.go(cx).await {
                Ok(o) => o,
                Err(e) => StageOutcome::Failed { error: e },
            }
        })
    }
}

/// Everything a run works with.
struct Job<'a> {
    cx: &'a StageCx,
    model: &'a dyn Model,
    mode: Mode,
    route: String,
    spend: Spend,
    /// The progress step now, and of how many.
    step: (u32, u32),
}

fn route(r: &str) -> String {
    if r.contains(':') { r.to_string() } else { format!("route:{r}") }
}

impl Job<'_> {
    async fn call(&mut self, step: &str, purpose: &str, input: String) -> Result<Answer, String> {
        let route = if step == "critic" {
            self.mode.critic_route.as_deref().map(route).unwrap_or_else(|| self.route.clone())
        } else {
            self.route.clone()
        };
        let call = Call {
            step: step.into(),
            purpose: purpose.into(),
            route,
            max_tokens: if step == "plan" || step == "patch" { self.mode.max_tokens } else { 4000 },
            input,
        };
        let a = self
            .model
            .call(&self.cx.root, &call)
            .await
            .map_err(|e| format!("the planner's {purpose} call failed: {e}"))?;
        self.spend.add(&a);
        Ok(a)
    }
}

/// A draft checked by the converter and the validator.
struct Checked {
    output: Value,
    built: draft::Built,
    problems: Vec<String>,
}

impl Mukhattit {
    async fn go(&self, cx: &StageCx) -> Result<StageOutcome, String> {
        let input = PlanInput::parse(&cx.input)?;
        let id = input.request.clone();
        let intake = Intake::new(&cx.root);
        let req = intake.load_request(&id).map_err(|e| e.to_string())?;
        if req.status != nasaq_intake::RequestStatus::Ready {
            return Err(format!("{id} isn't ready for planning (intake status: {})", req.status.name()));
        }
        let class = intake.load_classification(&id).map_err(|e| e.to_string())?;
        let all = modes::load(&cx.root).map_err(|e| e.to_string())?;
        let asked = input.mode.as_deref().filter(|m| *m != "auto");
        let from_req = Some(req.preferences.planning_mode).filter(|m| *m != PlanningMode::Auto).map(|m| m.name());
        let mode_id = asked.or(from_req).or(class.as_ref().map(|c| c.mode.name())).unwrap_or("mujaz").to_string();
        let mode = modes::find(&all, &mode_id)
            .cloned()
            .ok_or_else(|| format!("no planning mode `{mode_id}` (see `nasaq plan modes`)"))?;
        let agent = req.submitter.kind == SubmitterKind::Agent;
        let clarification =
            if agent { Clarification::Skip } else { input.clarification.unwrap_or(req.preferences.clarification) };
        let store = PlanStore::new(&cx.root);
        let live = store.live().map_err(|e| e.to_string())?;
        let foundation = has_foundation(&cx.root, live.as_ref());
        let foundation_change = class.as_ref().is_some_and(|c| c.kind == ChangeType::FoundationChange);
        // Asas is a new project's foundation (pipeline.md §6.5, A51): a repository that already
        // has code isn't given NASAQ.md, conventions and contracts it didn't ask for; its own
        // files are its foundation. Only a request that changes the foundation adds Asas work.
        let files = project_files(&cx.root, 200);
        let new_project = class.as_ref().map_or(files.is_empty(), |c| c.kind == ChangeType::NewProject);
        let asas = asas_rule(foundation, foundation_change, new_project, mode.id == "lamha" || live.is_some());
        let total = 3 + u32::from(mode.questions > 0) + u32::from(mode.critic);
        let mut step = 1;

        // Sources: digests, and as much text as the mode allows.
        let index = intake.index().map_err(|e| e.to_string())?;
        let mut paths = BTreeMap::new();
        let mut digests = BTreeMap::new();
        let mine: Vec<_> = req.sources.iter().filter_map(|s| index.get(s)).collect();
        let share = mode.source_chars / mine.len().max(1);
        let mut sources = Vec::new();
        for s in &mine {
            paths.insert(s.id.clone(), s.path.clone());
            digests.insert(s.id.clone(), s.summary.clone());
            let read = if share > 200 { intake.read(&s.id, None, Some(share)).ok() } else { None };
            sources.push(SourceBrief {
                id: s.id.clone(),
                name: s.name.clone(),
                digest: s.digest.clone(),
                truncated: read.as_ref().is_some_and(|r| r.truncated),
                text: read.map(|r| r.text),
            });
        }

        let mut brief = Brief {
            request: &id,
            text: &req.text,
            classification: class.as_ref().map(|c| c.short()),
            mode: &mode,
            sources,
            answers: Vec::new(),
            assumptions: Vec::new(),
            feedback: input.feedback.clone(),
            asas,
            files,
        };
        let mut job = Job {
            cx,
            model: self.model.as_ref(),
            mode: mode.clone(),
            route: route(&mode.route),
            spend: Spend::default(),
            step: (step, total),
        };

        // 1. Clarify or assume.
        if mode.questions > 0 {
            cx.progress(step, total, "Looking for blocking questions");
            step += 1;
            match questions::load(&cx.root, &id).map_err(|e| e.to_string())? {
                Some(q) if q.state == State::Asked => {
                    if clarification == Clarification::Skip {
                        let q = questions::answer(&cx.root, &id, &BTreeMap::new(), &questions::Skip::All)
                            .map_err(|e| e.to_string())?;
                        cx.record(answered_event(&q));
                        brief.assumptions = q.assumptions();
                    } else {
                        return Ok(needs_input(&q));
                    }
                }
                Some(q) => {
                    brief.answers = q.answer_lines();
                    brief.assumptions = q.assumptions();
                }
                None if clarification == Clarification::Ask => {
                    let a = job.call("questions", "clarify", prompt::clarify(&brief)).await?;
                    let items: Vec<Asked> = a.output["questions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .take(mode.questions as usize)
                        .enumerate()
                        .map(|(i, q)| Asked {
                            id: format!("Q{}", i + 1),
                            text: q["text"].as_str().unwrap_or_default().trim().to_string(),
                            why: q["why"].as_str().unwrap_or_default().trim().to_string(),
                            default: q["default"].as_str().unwrap_or_default().trim().to_string(),
                        })
                        .filter(|q| !q.text.is_empty())
                        .collect();
                    if !items.is_empty() {
                        let q = Questions {
                            questions: questions::QUESTIONS_SCHEMA,
                            request: id.clone(),
                            mode: mode.id.clone(),
                            state: State::Asked,
                            items,
                            answers: BTreeMap::new(),
                            skipped: Vec::new(),
                            asked_unix: store::now_unix(),
                            closed_unix: None,
                        };
                        questions::save(&cx.root, &q).map_err(|e| e.to_string())?;
                        cx.record(NewEvent::new("plan.questions_asked").payload(json!({
                            "request": id, "mode": mode.id, "questions": q.items.len(),
                            "model": a.model, "cost_usd": a.cost_usd,
                        })));
                        return Ok(needs_input(&q));
                    }
                }
                None => {}
            }
        }

        // 2. A plan exists: add this request to it as a patch.
        if let Some(live) = live {
            cx.progress(step, total, format!("Adding {id} to the plan (rev {})", live.meta.rev));
            step += 1;
            let mut impact = crate::impact::analyze(&id, &req.text, class.as_ref(), &live, &brief.files);
            let lines = impact.prompt_lines();
            let input = prompt::delta(&brief, &live, Some(&lines));
            let p = propose::patch_loop(
                job.model,
                &cx.root,
                &store,
                Some(&mode),
                &job.route,
                mode.max_tokens,
                input,
                "delta",
                mode.fix_rounds,
                &mut job.spend,
            )
            .await?;
            cx.progress(step, total, "Saving the revision");
            let (mut next, _) = patch::apply(&live, &p.patch, &store.used_codes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            next.meta.request = id.clone();
            next.meta.mode = mode.id.clone();
            next.meta.created_unix = 0;
            next.meta.planner = Some(job.spend.info());
            next.meta.cause = Cause {
                kind: CauseKind::Planner,
                by: "role:mukhattit".into(),
                summary: if p.patch.summary.is_empty() { format!("Added {id}") } else { p.patch.summary.clone() },
                proposal: None,
            };
            for a in &brief.assumptions {
                if !next.project.assumptions.contains(a) {
                    next.project.assumptions.push(a.clone());
                }
            }
            // The conflict check (pipeline.md §9.3): overlaps with bricks in flight.
            let rule = crate::impact::Resolution::load(&cx.root);
            let mut found = crate::impact::conflicts(&live, &next, rule);
            crate::impact::resolve(&mut next, &mut found);
            for c in &found {
                cx.record(NewEvent::new("plan.conflict").payload(json!({
                    "request": id, "brick": c.brick, "in_flight": c.in_flight, "overlap": c.overlap,
                    "resolution": c.resolution, "applied": c.applied,
                })));
            }
            impact.conflicts = found;
            impact.rev = Some(store.revision_numbers().map_err(|e| e.to_string())?.last().copied().unwrap_or(0) + 1);
            crate::impact::save(&cx.root, &impact).map_err(|e| e.to_string())?;
            cx.record(NewEvent::new("plan.impact").payload(json!({
                "request": id, "rev": impact.rev, "bricks": impact.bricks.iter().map(|b| &b.code).collect::<Vec<_>>(),
                "files": impact.files, "conflicts": impact.conflicts.len(),
            })));
            return self.emit(cx, &store, next, &mode, Some(&live));
        }

        // 3. Draft, validate and fix.
        cx.progress(step, total, format!("Drafting the plan ({})", mode.display.en));
        job.step = (step, total);
        step += 1;
        let ctx = draft::Ctx { request: &id, mode: &mode.id, sources: &paths, digests: &digests, asas };
        let first = job.call("plan", "draft", prompt::draft(&brief)).await?;
        let mut best = self.settle(&mut job, &brief, &ctx, &store, first.output).await?;

        // 4. Critic and revise.
        if mode.critic {
            cx.progress(step, total, "Critic pass: gaps, overlap, oversize bricks");
            job.step = (step, total);
            step += 1;
            // The critic improves a plan that already exists: if it or the revision fails, the
            // plan before it stands, and the event says why.
            match job.call("critic", "critic", prompt::critic(&brief, &best.output, &best.built.plan)).await {
                Err(e) => {
                    cx.record(NewEvent::new("plan.critic").payload(json!({ "request": id, "issues": [], "error": e })))
                }
                Ok(review) => {
                    let issues = review.output["issues"].clone();
                    if issues.as_array().is_some_and(|a| !a.is_empty()) {
                        match job.call("plan", "revise", prompt::revise(&brief, &best.output, &issues)).await {
                            Err(e) => cx.record(
                                NewEvent::new("plan.critic")
                                    .payload(json!({ "request": id, "issues": issues, "error": e })),
                            ),
                            Ok(revised) => {
                                cx.record(
                                    NewEvent::new("plan.critic").payload(json!({ "request": id, "issues": issues })),
                                );
                                let after = self.settle(&mut job, &brief, &ctx, &store, revised.output).await?;
                                if after.problems.is_empty() || !best.problems.is_empty() {
                                    best = after;
                                }
                            }
                        }
                    }
                }
            }
        }

        cx.progress(step, total, "Saving the revision");
        let mut plan = best.built.plan;
        for a in &brief.assumptions {
            if !plan.project.assumptions.contains(a) {
                plan.project.assumptions.push(a.clone());
            }
        }
        plan.meta.planner = Some(job.spend.info());
        plan.meta.cause = Cause {
            kind: CauseKind::Planner,
            by: "role:mukhattit".into(),
            summary: format!("Planned {id} ({})", mode.id),
            proposal: None,
        };
        if !best.problems.is_empty() {
            cx.record(NewEvent::new("plan.unresolved").payload(json!({ "request": id, "problems": best.problems })));
        }
        self.emit(cx, &store, plan, &mode, None)
    }

    /// Builds and checks `output`, sending the problems back up to the mode's `fix_rounds`.
    async fn settle(
        &self,
        job: &mut Job<'_>,
        brief: &Brief<'_>,
        ctx: &draft::Ctx<'_>,
        store: &PlanStore,
        mut output: Value,
    ) -> Result<Checked, String> {
        let mut round = 0;
        // The draft with the fewest problems so far: a fix that makes things worse (b08: one error
        // became five) doesn't replace it.
        let mut best: Option<Checked> = None;
        loop {
            let built = draft::build(&output, ctx);
            let report = store.check(&built.plan, None, Some(&job.mode)).map_err(|e| e.to_string())?;
            let mut problems = built.problems.clone();
            problems.extend(report.error_lines());
            let done = problems.is_empty();
            best = Some(better(best, Checked { output: output.clone(), built, problems }));
            if done || round >= job.mode.fix_rounds {
                return Ok(best.expect("set just above"));
            }
            round += 1;
            job.cx.progress(
                job.step.0,
                job.step.1,
                format!(
                    "Fixing {} validator errors (round {round})",
                    best.as_ref().map(|b| b.problems.len()).unwrap_or(0)
                ),
            );
            // A failed fix call leaves the draft as it was: saved as a draft with its problems.
            // The next fix starts from the best draft.
            let b = best.as_ref().expect("set just above");
            match job.call("plan", "fix", prompt::fix(brief, &b.output, &b.built.plan, &b.problems)).await {
                Ok(fixed) => output = fixed.output,
                Err(e) => {
                    let mut b = best.expect("set just above");
                    b.problems.push(e);
                    return Ok(b);
                }
            }
        }
    }

    /// Saves `plan` as the next revision, records its events and opens G1.
    fn emit(
        &self,
        cx: &StageCx,
        store: &PlanStore,
        plan: Plan,
        mode: &Mode,
        before: Option<&Plan>,
    ) -> Result<StageOutcome, String> {
        let saved = store.save_revision(plan, Some(mode)).map_err(|e| e.to_string())?;
        let p = &saved.plan;
        for ev in revision_events(before, p) {
            cx.record(ev);
        }
        let record = |ev: NewEvent| cx.record(ev);
        gate::open(&cx.root, p, &record).map_err(|e| e.to_string())?;
        let mut artifacts = vec![ArtifactRef { kind: "mimar".into(), path: store.relative(&saved.path) }];
        if saved.live {
            artifacts.push(ArtifactRef { kind: "mimar-md".into(), path: store.relative(&store.markdown_path()) });
        }
        Ok(StageOutcome::Done { artifacts })
    }
}

/// Of the draft kept so far and the latest, the one with fewer problems (the latest on a tie).
fn better(kept: Option<Checked>, latest: Checked) -> Checked {
    match kept {
        Some(k) if k.problems.len() < latest.problems.len() => k,
        _ => latest,
    }
}

/// The events for a new revision `after` of `before`: `plan.revision_created`, then a
/// `plan.node.*` event for each node that changed (every node is added in rev 1).
pub fn revision_events(before: Option<&Plan>, after: &Plan) -> Vec<NewEvent> {
    let m = &after.meta;
    let mut out = vec![NewEvent::new("plan.revision_created").payload(json!({
        "rev": m.rev, "parent_rev": m.parent_rev, "request": m.request, "state": m.state.name(),
        "errors": m.validator.errors, "warnings": m.validator.warnings, "cause": m.cause, "planner": m.planner,
    }))];
    out.extend(node_events(before, after));
    out
}

/// `plan.node.*` events for what changed from `before` to `after` (everything is added for rev 1).
fn node_events(before: Option<&Plan>, after: &Plan) -> Vec<NewEvent> {
    let rev = after.meta.rev;
    let ty = |code: &str| after.find(code).map(|n| n.node_type.name()).unwrap_or("node");
    let ev = |kind: &str, code: &str| {
        NewEvent::new(format!("plan.node.{kind}")).payload(json!({ "node": code, "node_type": ty(code), "rev": rev }))
    };
    let Some(before) = before else {
        return after.walk().iter().map(|w| ev("added", &w.node.id)).collect();
    };
    let d = diff(before, after);
    let mut out: Vec<NewEvent> = d.added.iter().map(|a| ev("added", &a.code)).collect();
    out.extend(d.changed.iter().map(|c| ev("changed", &c.code)));
    out.extend(d.moved.iter().map(|m| ev("moved", &m.code)));
    out.extend(d.superseded.iter().map(|s| ev("superseded", &s.code)));
    out
}

fn needs_input(q: &Questions) -> StageOutcome {
    StageOutcome::NeedsInput {
        questions: q.items.iter().map(|i| Question { id: i.id.clone(), text: i.text.clone() }).collect(),
    }
}

/// The `plan.questions_answered` event.
pub fn answered_event(q: &Questions) -> NewEvent {
    NewEvent::new("plan.questions_answered").payload(json!({
        "request": q.request, "answered": q.answers.keys().collect::<Vec<_>>(), "skipped": q.skipped,
    }))
}
