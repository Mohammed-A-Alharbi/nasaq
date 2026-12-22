//! The run engine (execution.md §4): start rules, the brick state machine, B-gates, the merge into
//! the run branch, and the commands a person uses on a run (decide a gate, send back, retry, skip,
//! stop). M8 runs one brick at a time with no coordinator model.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nasaq_intake::state::ProjectState;
use nasaq_mimar::{Node, NodeType, Status};
use nasaq_mudaqqiq::evidence::{self, AttemptOutcome, Commits, Cost, DiffSummary, Evidence, Models, Timings};
use nasaq_mudaqqiq::{Layer1, ReviewerChoice, findings_text, review};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::git::Git;
use crate::run::{
    self, BrickRun, BrickState, Builder, Gate, GateDecision, GateKind, GateSource, GateStatus, HistoryItem, Limits,
    Run, RunStatus, RunStore, Snapshot, Verifier,
};
use crate::settings::{self, Settings};
use crate::verify::{self, VerifyInput};
use crate::{ExecError, ExecHost, builder, context, worktrees_dir};

/// How a run is started.
#[derive(Debug, Clone)]
pub struct StartOptions {
    pub brick: String,
    pub by: String,
}

/// The start rules for one brick, and what its run would be.
#[derive(Debug, Clone, Default)]
pub struct Preflight {
    pub ok: bool,
    /// Start rules not met.
    pub problems: Vec<String>,
    /// A rule only a person can change (a brick of a person, autonomy below 2).
    pub not_allowed: Option<String>,
    pub warnings: Vec<String>,
    pub brick: String,
    pub title: String,
    pub builder: Builder,
    pub verifier: Verifier,
    pub gates: Vec<Gate>,
    pub limits: Limits,
    pub checks: Vec<Value>,
    pub run_branch: String,
    pub max_attempts: u32,
    pub cap_usd: Option<f64>,
    pub per_brick_cap: Option<f64>,
    /// What the run would start from.
    pub snapshot: Snapshot,
}

impl Preflight {
    /// The `run_preflight` message's fields.
    pub fn message(&self) -> Value {
        json!({
            "ok": self.ok, "problems": self.problems, "warnings": self.warnings, "brick": self.brick,
            "builder": self.builder, "verifier": self.verifier, "gates": self.gates, "limits": self.limits,
            "checks": self.checks, "run_branch": self.run_branch,
        })
    }
}

/// A decision on a B-gate.
#[derive(Debug, Clone, Copy)]
pub struct Decide<'a> {
    pub brick: &'a str,
    pub gate: GateKind,
    /// `approve`, `send_back` or `cancel`.
    pub decision: &'a str,
    pub comment: &'a str,
    /// `user:<name>`.
    pub by: &'a str,
    pub run: Option<&'a str>,
    /// The request to answer with the `brick_gate` message.
    pub req: Option<&'a str>,
    /// The minutes the person says the review took.
    pub minutes: Option<u32>,
}

/// A waves run held in memory by its coordinator and shared with the bricks it runs at once:
/// each brick's changes are merged into it by code, and it is saved after each change.
#[derive(Clone, Debug)]
pub struct Shared(Arc<std::sync::Mutex<Run>>);

impl Shared {
    /// Shares `run`.
    pub fn new(run: Run) -> Self {
        Self(Arc::new(std::sync::Mutex::new(run)))
    }

    /// A copy of the run now.
    pub fn get(&self) -> Run {
        match self.0.lock() {
            Ok(r) => r.clone(),
            Err(p) => p.into_inner().clone(),
        }
    }

    /// Changes the run with `f` (in memory; [`Exec::save_shared`] saves it).
    pub fn update<R>(&self, f: impl FnOnce(&mut Run) -> R) -> R {
        match self.0.lock() {
            Ok(mut r) => f(&mut r),
            Err(p) => f(&mut p.into_inner()),
        }
    }
}

/// How a merge into the run branch went.
#[derive(Debug, Clone, PartialEq)]
pub enum Merged {
    /// Merged now: the merge commit.
    Now(String),
    /// The brick's head was in the run branch already (a merge done before a restart).
    Already(String),
    /// It doesn't merge cleanly: the conflicting files.
    Conflict(Vec<String>),
}

/// The review minutes recorded for a decision (the `brick_gate` message's `review`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ReviewNote {
    pub minutes: u32,
    /// `reported`, `measured` or `estimate`.
    pub source: String,
    pub estimate_min: u32,
}

/// Execution in one project.
#[derive(Clone)]
pub struct Exec {
    root: PathBuf,
    host: Arc<dyn ExecHost>,
    store: RunStore,
    /// Waves runs: the run the coordinator holds, and its live spend.
    shared: Option<Shared>,
    meter: Option<Arc<crate::meter::Meter>>,
}

/// Whether `by` names a person (`user:<name>`).
pub fn by_person(by: &str) -> bool {
    by.strip_prefix("user:").is_some_and(|n| !n.trim().is_empty())
}

impl Exec {
    /// Execution for the project at `root`.
    pub fn new(root: &Path, host: Arc<dyn ExecHost>) -> Self {
        Self { root: root.to_path_buf(), host, store: RunStore::new(root), shared: None, meter: None }
    }

    /// Every message that needs a person is followed by its `run_notice` and OS notification
    /// (single runs and deliveries advanced in this process; ADR 0028).
    pub fn with_notices(mut self) -> Self {
        self.host = crate::notice::noticing(&self.root, self.host);
        self
    }

    /// Execution of a waves run the coordinator holds in `shared`, metering spend in `meter`.
    pub fn with_shared(mut self, shared: Shared, meter: Arc<crate::meter::Meter>) -> Self {
        self.shared = Some(shared);
        self.meter = Some(meter);
        self
    }

    /// The run store.
    pub fn store(&self) -> &RunStore {
        &self.store
    }

    /// The host.
    pub fn host(&self) -> &Arc<dyn ExecHost> {
        &self.host
    }

    /// The project folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Saves `r`. In a waves run only brick `i`'s changes are taken (the coordinator owns the
    /// rest), the shared run is saved, and `r` becomes a fresh copy of it.
    fn persist(&self, r: &mut Run, i: Option<usize>) -> Result<(), ExecError> {
        let Some(shared) = &self.shared else { return self.store.save(r) };
        let store = self.store.clone();
        let fresh = shared.update(|s| {
            if let Some(b) = i.and_then(|i| r.bricks.get(i)) {
                match s.bricks.iter_mut().find(|x| x.brick == b.brick) {
                    Some(x) => *x = b.clone(),
                    None => s.bricks.push(b.clone()),
                }
            }
            store.save(s).map(|_| s.clone())
        })?;
        // Bricks keep their places in the shared run, so brick `i` is still at `i`.
        *r = fresh;
        Ok(())
    }

    /// Saves the shared run of a waves run as it is.
    pub fn save_shared(&self) -> Result<Run, ExecError> {
        let Some(shared) = &self.shared else { return Err(ExecError::Failed("not a waves run".into())) };
        let store = self.store.clone();
        shared.update(|s| store.save(s).map(|_| s.clone()))
    }

    /// The run `id`: the shared copy in a waves run, else from disk.
    fn load(&self, id: &str) -> Result<Run, ExecError> {
        match &self.shared {
            Some(s) => {
                let r = s.get();
                if r.id == id { Ok(r) } else { self.store.load(id) }
            }
            None => self.store.load(id),
        }
    }

    fn git(&self) -> Git {
        Git::new(&self.root)
    }

    // ---- start ---------------------------------------------------------------------------------

    /// Checks the start rules for `brick`; writes nothing.
    pub async fn preflight(&self, code: &str) -> Result<Preflight, ExecError> {
        let state = self.host.snapshot(&self.root).await;
        self.preflight_in(code, &state, &[]).await
    }

    /// Checks the start rules for `code` with the project's `state` read once; a dependency in
    /// `in_run` (the same waves run) counts as ready. Writes nothing.
    pub async fn preflight_in(
        &self,
        code: &str,
        state: &Result<ProjectState, String>,
        in_run: &[String],
    ) -> Result<Preflight, ExecError> {
        let mut p = Preflight { brick: code.to_string(), ..Preflight::default() };
        let mut problems = Vec::new();
        let git = self.git();
        if !git.has_commits().await {
            problems.push("the project isn't a Git repository with a commit".to_string());
        }
        match state {
            Ok(s) => {
                match &s.plan {
                    Some(pl) if pl.live_rev.is_some() => {
                        if pl.gate != "approved" {
                            problems.push(format!("G1 isn't approved for the live plan (it is {})", pl.gate));
                        }
                    }
                    _ => problems.push("there is no live plan (plan and approve G1 first)".into()),
                }
                match &s.assignment {
                    Some(a) => {
                        if a.gate != "approved" {
                            problems.push(format!("G2 isn't approved for the assignment (it is {})", a.gate));
                        }
                        if s.plan.as_ref().and_then(|p| p.live_rev).is_some_and(|r| r != a.plan_rev) {
                            problems
                                .push(format!("the assignment is for plan revision {}, not the live one", a.plan_rev));
                        }
                        if let Some(st) = a.stale.iter().find(|st| st.brick == code) {
                            problems.push(format!(
                                "the brick's assignment is stale ({}): assign again",
                                st.reasons.join(", ")
                            ));
                        }
                    }
                    None => problems.push("there is no assignment (MIMAR+): assign first".into()),
                }
                match &s.env {
                    Some(e) => {
                        if e.gate != "approved" {
                            problems.push(format!("G3 isn't approved for the environment (it is {})", e.gate));
                        }
                        if !e.ready {
                            problems.push("the environment isn't ready (see the readiness report)".into());
                        }
                        if !e.drift.is_empty() {
                            problems.push(format!(
                                "the environment drifted from env.lock: {}",
                                e.drift.iter().map(|d| d.what.as_str()).collect::<Vec<_>>().join(", ")
                            ));
                        }
                    }
                    None => problems.push("there is no environment plan (run init and approve G3)".into()),
                }
                let dirty = s.git.uncommitted_count;
                if dirty > 0 {
                    p.warnings.push(format!("{dirty} uncommitted changes in your branch aren't in the run"));
                }
            }
            Err(e) => problems.push(format!("the project's state couldn't be read: {e}")),
        }

        let plans = nasaq_mimar::PlanStore::new(&self.root);
        let plan = plans.live()?;
        let node = plan.as_ref().and_then(|pl| pl.find(code)).cloned();
        let plus = nasaq_assign::AssignStore::new(&self.root).current().ok().flatten();
        let settings = settings::load(&self.root);
        match &node {
            None => problems.push(format!("brick {code} isn't in the live plan")),
            Some(n) if n.node_type != NodeType::Brick => {
                problems.push(format!("{code} is a {}, not a brick", n.node_type.name()))
            }
            Some(n) => {
                p.title = n.title.clone();
                if !matches!(n.status, Status::Draft | Status::Ready | Status::Rework) {
                    problems.push(format!("brick {code} is {}, not ready", n.status.name()));
                }
                problems.extend(not_ready(n));
                let pl = plan.as_ref().expect("node came from the plan");
                for d in &n.depends_on {
                    if !in_run.contains(d) && pl.find(d).is_some_and(|dn| dn.status != Status::Done) {
                        problems.push(format!("it depends on {d}, which isn't done"));
                    }
                }
                p.gates = settings::gates(n);
                p.checks = verify::specs(n, &settings)
                    .iter()
                    .map(|s| json!({ "id": s.id, "kind": s.kind, "command": s.command }))
                    .chain(
                        ["touch_set", "forbidden_paths", "secret_scan", "false_fix", "diff_size", "conflict_markers"]
                            .iter()
                            .map(|id| json!({ "id": id, "kind": id, "command": null })),
                    )
                    .collect();
            }
        }
        let assignment = plus.as_ref().and_then(|m| m.assignments.get(code));
        match (&node, assignment) {
            (Some(_), None) => problems.push(format!("brick {code} has no assignment")),
            (Some(n), Some(a)) => {
                if a.agent == "human" {
                    p.not_allowed = Some(format!("brick {code} is assigned to a person"));
                } else if settings::mode(a.autonomy).is_none() {
                    p.not_allowed = Some(format!("brick {code} has autonomy {}: a person builds it", a.autonomy));
                }
                let model = a.model.pin.clone().or_else(|| a.model.resolved.clone());
                let est = a.estimate.ai_cost_usd;
                let per_brick = plus.as_ref().and_then(|m| m.budget.per_brick_cap_usd);
                p.limits = settings::limits(n, est, per_brick, &settings);
                p.per_brick_cap = per_brick;
                p.cap_usd = plus.as_ref().and_then(|m| m.budget.ai_cost_usd_cap);
                p.builder = Builder {
                    model: model.clone().unwrap_or_default(),
                    route: a.model.route.clone(),
                    autonomy: a.autonomy,
                    mode: settings::mode(a.autonomy).map(|m| m.name().to_string()).unwrap_or_default(),
                };
                match model {
                    Some(m) => {
                        let choice =
                            review::pick_reviewer(&m, a.verifier.resolved.as_deref(), &self.host.models(&self.root));
                        p.verifier = verifier_of(&choice);
                        raise_for_same_model(&mut p.gates, &choice);
                    }
                    None => problems.push(format!("brick {code} has no model (assign again with a model connected)")),
                }
            }
            _ => {}
        }
        p.max_attempts = settings.max_attempts;
        let next = self.store.ids().iter().filter_map(|i| i[4..].parse::<u32>().ok()).max().unwrap_or(0) + 1;
        p.run_branch = format!("nasaq/run-{next:04}");
        p.snapshot = self.snapshot(plan.as_ref(), plus.as_ref()).await;
        p.ok = problems.is_empty() && p.not_allowed.is_none();
        p.problems = problems;
        Ok(p)
    }

    async fn snapshot(&self, plan: Option<&nasaq_mimar::Plan>, plus: Option<&nasaq_assign::MimarPlus>) -> Snapshot {
        let git = self.git();
        let env = nasaq_muassis::EnvStore::new(&self.root);
        let lock = std::fs::read(env.lock_path()).ok().map(|b| {
            let h = Sha256::digest(&b);
            format!("sha256:{}", h.iter().map(|x| format!("{x:02x}")).collect::<String>())
        });
        let env_plan = nasaq_muassis::gate::view(&self.root).ok().and_then(|v| v.plan);
        Snapshot {
            request: plan.map(|p| p.meta.request.clone()).unwrap_or_default(),
            plan_rev: plan.map(|p| p.meta.rev).unwrap_or(0),
            assign_rev: plus.map(|m| m.meta.rev).unwrap_or(0),
            env_plan,
            env_lock: lock,
            target: git.branch().await.unwrap_or_else(|| "HEAD".into()),
            base: git.rev("HEAD").await.unwrap_or_default(),
            branch: String::new(),
        }
    }

    /// Starts a run for `opts.brick` and returns its id; [`Exec::announce`] tells, [`Exec::advance`] then moves it. A brick in
    /// `rework` in an earlier, unfinished run continues there.
    pub async fn start(&self, opts: &StartOptions) -> Result<String, ExecError> {
        if let Some(r) = self.store.with_brick(&opts.brick)
            && !matches!(r.status, RunStatus::Done | RunStatus::Failed)
            && r.brick(&opts.brick).is_some_and(|b| b.state == BrickState::Rework)
        {
            return Ok(r.id);
        }
        if let Some(r) = self.store.with_brick(&opts.brick)
            && r.brick(&opts.brick).is_some_and(|b| !b.state.terminal() && b.state != BrickState::Ready)
            && matches!(r.status, RunStatus::Running | RunStatus::Waiting)
        {
            return Err(ExecError::Conflict(format!(
                "brick {} is already in {} ({})",
                opts.brick,
                r.id,
                r.status.name()
            )));
        }
        let p = self.preflight(&opts.brick).await?;
        if let Some(why) = p.not_allowed {
            return Err(ExecError::NotAllowed(why));
        }
        if !p.ok {
            return Err(ExecError::Failed(format!("Can't start brick {}:\n- {}", opts.brick, p.problems.join("\n- "))));
        }
        let git = self.git();
        let id = self.store.next_id()?;
        let branch = format!("nasaq/run-{}", &id[4..]);
        let mut snap = p.snapshot.clone();
        snap.branch = branch.clone();
        if git.branch_exists(&branch).await {
            return Err(ExecError::Conflict(format!("the branch {branch} exists already; delete or rename it")));
        }
        git.create_branch(&branch, &snap.base).await?;
        let brick = BrickRun {
            brick: opts.brick.clone(),
            title: p.title.clone(),
            state: BrickState::Ready,
            attempt: 0,
            max_attempts: p.max_attempts,
            branch: format!("{branch}-{}", opts.brick),
            builder: p.builder.clone(),
            verifier: p.verifier.clone(),
            gates: p.gates.clone(),
            limits: p.limits.clone(),
            evidence: evidence::rel(&opts.brick),
            ..BrickRun::default()
        };
        let now = run::now();
        let mut r = Run {
            run_state: run::RUN_SCHEMA,
            id: id.clone(),
            mode: "single".into(),
            status: RunStatus::Running,
            snapshot: snap,
            bricks: vec![brick],
            cap_usd: p.cap_usd,
            warnings: p.warnings.clone(),
            by: opts.by.clone(),
            started_unix: now,
            updated_unix: now,
            ..Run::default()
        };
        self.store.save(&mut r)?;
        self.store.clear_stop(&id);
        self.store.journal(&id, "run", "start", None, json!({ "brick": opts.brick, "branch": branch }));
        self.host.log(
            &self.root,
            nasaq_domain::NewEvent::new("run.started").request(r.snapshot.request.clone()).payload(json!({
                "run": id, "bricks": [opts.brick], "branch": branch, "base": r.snapshot.base,
            })),
        );
        Ok(id)
    }

    /// Sends the `run` message (`change: "started"`) for a run [`Exec::start`] opened, after the
    /// caller's own reply.
    pub fn announce(&self, id: &str) {
        if let Ok(r) = self.store.load(id) {
            self.emit_run(&r, "started");
        }
    }

    // ---- the state machine -----------------------------------------------------------------------

    fn emit_run(&self, r: &Run, change: &str) {
        self.host.emit(json!({ "type": "run", "run": r.view(), "change": change }));
    }

    fn event(&self, r: &Run, kind: &str, brick: &str, payload: Value) {
        let mut p = payload;
        if let Some(o) = p.as_object_mut() {
            o.insert("run".into(), json!(r.id));
            o.insert("brick".into(), json!(brick));
        }
        self.host.log(
            &self.root,
            nasaq_domain::NewEvent::new(kind).request(r.snapshot.request.clone()).node(brick.to_string()).payload(p),
        );
    }

    /// Moves brick `i` of `r` to `to`, recording, saving and telling.
    fn transition(&self, r: &mut Run, i: usize, to: BrickState, reason: Option<String>) -> Result<(), ExecError> {
        let b = &mut r.bricks[i];
        let from = b.state;
        b.state = to;
        if matches!(to, BrickState::Rework | BrickState::Blocked) {
            b.reason = reason.clone();
        } else if to == BrickState::Dispatched {
            // A new attempt: why the last one came back is its input now, not the brick's state.
            b.reason = None;
        }
        let unix = run::now();
        b.history.push(HistoryItem { state: to, attempt: b.attempt, unix, note: reason.clone().unwrap_or_default() });
        let (code, attempt) = (b.brick.clone(), b.attempt);
        self.persist(r, Some(i))?;
        self.store.journal(&r.id, "transition", "end", Some(&code), json!({ "from": from.name(), "to": to.name() }));
        let mut msg = json!({ "type": "brick_state", "run": r.id, "brick": code, "from": from.name(), "to": to.name(), "attempt": attempt, "unix": unix });
        if let Some(why) = &reason {
            msg["reason"] = json!(why);
        }
        self.host.emit(msg);
        self.event(r, &format!("brick.{}", to.name()), &code, json!({ "attempt": attempt, "reason": reason }));
        Ok(())
    }

    fn emit_gate(&self, r: &Run, brick: &str, g: &Gate, req: Option<&str>) {
        let mut m = json!({ "type": "brick_gate", "run": r.id, "brick": brick, "gate": g });
        if let Some(req) = req {
            m["req"] = json!(req);
        }
        self.host.emit(m);
    }

    fn emit_gate_review(&self, r: &Run, brick: &str, g: &Gate, req: Option<&str>, review: &ReviewNote) {
        let mut m = json!({ "type": "brick_gate", "run": r.id, "brick": brick, "gate": g, "review": review });
        if let Some(req) = req {
            m["req"] = json!(req);
        }
        self.host.emit(m);
    }

    /// The brick's contract: its own (an integration brick) or the live plan's.
    fn node_of(&self, b: &BrickRun) -> Option<Node> {
        b.contract.clone().or_else(|| {
            nasaq_mimar::PlanStore::new(&self.root).live().ok().flatten().and_then(|p| p.find(&b.brick).cloned())
        })
    }

    /// Records a person's decision on brick `i`'s `gate` with its review minutes
    /// (`.nasaq/runs/reviews.yaml`).
    #[allow(clippy::too_many_arguments)]
    fn record_review(
        &self,
        r: &Run,
        i: usize,
        gate: GateKind,
        decision: &str,
        by: &str,
        reported: Option<u32>,
        unix: u64,
    ) -> ReviewNote {
        let b = &r.bricks[i];
        let estimate = if gate.reviews_work() {
            self.node_of(b).and_then(|n| n.estimate.map(|e| e.review_min)).unwrap_or(0)
        } else {
            0
        };
        let opened_gate = b.gate(gate).and_then(|g| g.opened_unix);
        let opened = crate::reviews::take_open(&self.root, &r.id, &b.brick, gate.name(), opened_gate);
        let (minutes, source) = crate::reviews::minutes(reported, opened, unix, estimate);
        let rec = crate::reviews::ReviewRecord {
            run: r.id.clone(),
            brick: b.brick.clone(),
            gate: gate.name().into(),
            decision: decision.into(),
            by: by.into(),
            minutes,
            source: source.into(),
            estimate_min: estimate,
            opened_unix: opened,
            decided_unix: unix,
            waited_secs: opened_gate.map(|o| unix.saturating_sub(o)),
        };
        if let Err(e) = crate::reviews::append(&self.root, rec) {
            self.host.emit(
                json!({ "type": "error", "code": "warning", "message": format!("the review wasn't recorded: {e}") }),
            );
        }
        self.event(
            r,
            "review.recorded",
            &b.brick,
            json!({ "gate": gate.name(), "minutes": minutes, "source": source }),
        );
        ReviewNote { minutes, source: source.into(), estimate_min: estimate }
    }

    fn open_gate(&self, r: &mut Run, i: usize, kind: GateKind) -> Result<(), ExecError> {
        let code = r.bricks[i].brick.clone();
        let Some(g) = r.bricks[i].gate_mut(kind) else { return Ok(()) };
        g.status = GateStatus::Awaiting;
        g.opened_unix = Some(run::now());
        let g = g.clone();
        if self.shared.is_none() {
            r.status = RunStatus::Waiting;
        }
        self.persist(r, Some(i))?;
        self.emit_gate(r, &code, &g, None);
        self.event(
            r,
            "gate.opened",
            &code,
            json!({ "gate": "B", "kind": kind.name(), "source": g.source, "reason": g.reason }),
        );
        Ok(())
    }

    /// Advances run `id` until it waits for a person or ends. Takes the run for this process.
    pub async fn advance(&self, id: &str) -> Result<Run, ExecError> {
        let _lock = self.store.lock(id)?;
        loop {
            let mut r = self.store.load(id)?;
            if self.store.stop_requested(id) {
                self.store.clear_stop(id);
                return self.finish(r, RunStatus::Stopped);
            }
            let Some(i) = r.bricks.iter().position(|b| !b.state.terminal()) else {
                let status = if r.bricks.iter().any(|b| b.state == BrickState::Blocked) {
                    RunStatus::Blocked
                } else {
                    RunStatus::Done
                };
                return self.conclude(r, status).await;
            };
            match r.bricks[i].state {
                BrickState::Ready => match r.bricks[i].gate(GateKind::ApproveBefore).map(|g| g.status) {
                    Some(GateStatus::Pending | GateStatus::SentBack) => {
                        self.open_gate(&mut r, i, GateKind::ApproveBefore)?;
                        self.emit_run(&r, "waiting");
                        return Ok(r);
                    }
                    Some(GateStatus::Awaiting) => return self.wait(r),
                    _ => self.attempt(&mut r, i).await?,
                },
                BrickState::Rework => {
                    let b = &r.bricks[i];
                    if b.attempt >= b.max_attempts {
                        let why = format!(
                            "{} attempts used: {}",
                            b.attempt,
                            b.reason.clone().unwrap_or_else(|| "the last one didn't pass".into())
                        );
                        self.transition(&mut r, i, BrickState::Blocked, Some(why))?;
                    } else {
                        self.attempt(&mut r, i).await?;
                    }
                }
                BrickState::InReview => return self.wait(r),
                // Single runs never leave a brick here; merge it if one is found.
                BrickState::Integrating => self.merge(&mut r, i, None).await?,
                BrickState::Dispatched | BrickState::Building | BrickState::Verifying => {
                    // A process stopped mid-attempt: the attempt is lost, its commits are kept.
                    self.transition(&mut r, i, BrickState::Rework, Some("the attempt was interrupted".into()))?;
                }
                BrickState::Done | BrickState::Blocked | BrickState::Skipped => unreachable!("not terminal"),
            }
        }
    }

    fn wait(&self, mut r: Run) -> Result<Run, ExecError> {
        if r.status != RunStatus::Waiting {
            r.status = RunStatus::Waiting;
            self.store.save(&mut r)?;
        }
        self.emit_run(&r, "waiting");
        Ok(r)
    }

    fn finish(&self, r: Run, status: RunStatus) -> Result<Run, ExecError> {
        let r = self.close(r, status)?;
        self.emit_run(&r, if status == RunStatus::Stopped { "stopped" } else { "finished" });
        Ok(r)
    }

    /// Ends the run with `status`, then opens G4 if it is `done`; the `finished` message comes
    /// after, with the delivery in it.
    async fn conclude(&self, r: Run, status: RunStatus) -> Result<Run, ExecError> {
        let r = self.close(r, status)?;
        let r = self.open_delivery(r).await?;
        self.emit_run(&r, "finished");
        Ok(r)
    }

    fn close(&self, mut r: Run, status: RunStatus) -> Result<Run, ExecError> {
        if status == RunStatus::Stopped {
            for i in 0..r.bricks.len() {
                if matches!(r.bricks[i].state, BrickState::Ready | BrickState::Rework) && r.bricks[i].attempt > 0 {
                    r.bricks[i].outcome = Some("stopped".into());
                    self.transition(&mut r, i, BrickState::Blocked, Some("the run was stopped".into()))?;
                }
            }
        }
        r.status = status;
        r.finished_unix = Some(run::now());
        self.store.save(&mut r)?;
        self.store.journal(&r.id, "run", "end", None, json!({ "status": status.name() }));
        let kind = if status == RunStatus::Stopped { "run.stopped" } else { "run.finished" };
        self.host.log(
            &self.root,
            nasaq_domain::NewEvent::new(kind).request(r.snapshot.request.clone()).payload(json!({
                "run": r.id, "status": status.name(), "cost_usd": r.cost_usd,
            })),
        );
        self.reflect(&r);
        Ok(r)
    }

    /// Writes the run's metrics and report and adds its bricks to the history (Reflection); a
    /// failure to write is logged, never fatal.
    pub fn reflect(&self, r: &Run) {
        match crate::report::write(&self.root, r) {
            Ok(m) => self.host.log(
                &self.root,
                nasaq_domain::NewEvent::new("run.reflected").request(r.snapshot.request.clone()).payload(json!({
                    "run": r.id, "first_pass_yield": m.totals.first_pass_yield, "cost_usd": m.totals.cost_usd,
                    "estimate_usd": m.totals.estimate_usd, "escape_rate": m.totals.escape_rate,
                })),
            ),
            Err(e) => self.host.emit(json!({ "type": "error", "code": "warning", "message": format!("{}: the run report wasn't written: {e}", r.id) })),
        }
    }

    /// Opens G4 for a run that ended `done` (and delivers it when auto-delivery applies); returns
    /// the run as it is then.
    pub async fn open_delivery(&self, r: Run) -> Result<Run, ExecError> {
        if r.status != RunStatus::Done || r.delivery.is_some() {
            return Ok(r);
        }
        match crate::deliver::open(self, &r.id).await? {
            Some(r) => Ok(r),
            None => Ok(r),
        }
    }

    /// One attempt at brick `i`: dispatch, build, verify, and the verdict's state.
    async fn attempt(&self, r: &mut Run, i: usize) -> Result<(), ExecError> {
        let git = self.git();
        let settings = settings::load(&self.root);
        let code = r.bricks[i].brick.clone();
        let plan = nasaq_mimar::PlanStore::new(&self.root).live()?;
        // An integration brick carries its own contract; a plan brick's comes from the plan.
        let node = r.bricks[i].contract.clone().or_else(|| plan.as_ref().and_then(|p| p.find(&code)).cloned());
        let Some(mut node) = node else {
            return self.transition(r, i, BrickState::Blocked, Some("the brick is no longer in the live plan".into()));
        };
        // A50: a whole-suite check can't hold a brick while bricks of the run it doesn't depend
        // on are still to come; it is left to the reviewer here and runs where the suite is whole.
        if let Some(pl) = plan.as_ref() {
            let others: Vec<String> = r
                .bricks
                .iter()
                .enumerate()
                .filter(|(j, b)| *j != i && b.kind == run::BrickKindRun::Plan && b.state != BrickState::Done)
                .flat_map(|(_, b)| std::iter::once(b.brick.clone()).chain(b.covers.iter().cloned()))
                .collect();
            defer_suite_checks(&mut node, pl, &others);
        }
        r.bricks[i].attempt += 1;
        r.bricks[i].outcome = None;
        r.bricks[i].verified = false;
        if r.bricks[i].start_route.is_none() {
            r.bricks[i].start_route = r.bricks[i].builder.route.clone();
        }
        let attempt = r.bricks[i].attempt;
        let started = run::now();
        let model = r.bricks[i].builder.model.clone();
        if r.bricks[i].models_tried.last() != Some(&model) {
            r.bricks[i].models_tried.push(model);
        }
        self.store.journal_keyed(
            &r.id,
            "attempt",
            "start",
            Some(&code),
            Some(&format!("attempt:{code}:{attempt}")),
            json!({ "attempt": attempt, "model": r.bricks[i].builder.model }),
        )?;
        let dir = worktrees_dir(&self.root)?;
        let wt = dir.join(format!("{}-{code}", r.id));
        let checkout = dir.join(format!("{}-{code}-verify", r.id));
        let tip = git.rev(&r.snapshot.branch).await?;
        let branch = r.bricks[i].branch.clone();
        // A later attempt goes on from the brick branch (its last checkpoint), which starts where
        // the brick branched off; the run branch may have moved on since (other bricks merged,
        // a waves run), so the brick's own changes are measured from the common ancestor.
        // A worktree left by a crash (A55): its work in the touch set is a checkpoint, and its
        // outputs are kept, before the worktree is made again.
        let found = salvage(&wt, &node).await;
        let mut base =
            if git.branch_exists(&branch).await { git.merge_base(&branch, &tip).await? } else { tip.clone() };
        if let Err(e) = git.worktree_add(&wt, &branch, &r.snapshot.branch).await {
            return self.transition(r, i, BrickState::Blocked, Some(format!("the worktree couldn't be made: {e}")));
        }
        let restored = crate::outputs::restore(&wt);
        if found || !restored.is_empty() {
            let mut note = String::from("You are continuing earlier work on this brick:");
            if found {
                note.push_str(" what an interrupted attempt had written is committed on your branch;");
            }
            if !restored.is_empty() {
                let list: Vec<&str> = restored.iter().take(8).map(String::as_str).collect();
                note.push_str(&format!(" files your commands made earlier are in place ({});", list.join(", ")));
            }
            note.push_str(" check what is done, don't redo finished steps, and finish the rest.");
            let b = &mut r.bricks[i];
            b.rework_input =
                Some(format!("{}\n\n{note}", b.rework_input.clone().unwrap_or_default()).trim().to_string());
        }
        // Rebase and resolve (a merge conflict, ADR 0025): the brick's own changes, applied
        // three-way on the run branch's head; the builder resolves what is left marked.
        if let Some(rb) = r.bricks[i].rebase.take() {
            let patch = dir.join(format!("{}-{code}.rebase.patch", r.id));
            // The worktree is reset onto the run branch's head: the brick's changes count from there.
            base = tip.clone();
            let note = match Git::new(&wt).rebase_apply(&rb.from_base, &rb.from_head, &base, &patch).await {
                Ok(files) if files.is_empty() => {
                    "Your changes were reapplied on the run branch's head without conflicts; check they still fit."
                        .to_string()
                }
                Ok(files) => format!(
                    "Your changes were reapplied on the run branch's head; these files still have conflict markers \
                     (<<<<<<< / ======= / >>>>>>>) to resolve, keeping both sides' intent: {}",
                    files.join(", ")
                ),
                Err(e) => format!(
                    "Your earlier changes couldn't be reapplied ({e}); build the brick again on the run branch."
                ),
            };
            let b = &mut r.bricks[i];
            b.rework_input =
                Some(format!("{}\n\n{note}", b.rework_input.clone().unwrap_or_default()).trim().to_string());
        }
        r.bricks[i].base = Some(base.clone());
        self.transition(r, i, BrickState::Dispatched, None)?;

        // Where its commands run: the host, or the project's container (ADR 0028).
        let mut place = crate::tier::place(&self.root, self.host.as_ref(), &r.id, &code, attempt, &wt).await;
        if let Some(mode) = settings::mode(r.bricks[i].builder.autonomy) {
            place.record.commands_ask = crate::tier::commands_ask(&place.record, mode, crate::tier::host_write_guard());
        }
        r.bricks[i].isolation = Some(place.record.clone());
        self.persist(r, Some(i))?;
        self.host.emit(json!({ "type": "brick_isolation", "run": r.id, "brick": code, "attempt": attempt,
                               "isolation": place.record }));
        self.event(
            r,
            "brick.isolation",
            &code,
            json!({ "attempt": attempt, "tier": place.record.tier, "wanted": place.record.wanted,
                    "egress": place.record.egress.applied, "fallback": place.record.fallback,
                    "commands_ask": place.record.commands_ask }),
        );
        let result = match &place.blocked {
            Some(why) => self.transition(r, i, BrickState::Blocked, Some(why.clone())),
            None => {
                self.build_and_verify(r, i, &node, &wt, &checkout, &base, &settings, started, place.sandbox.as_ref())
                    .await
            }
        };
        crate::outputs::stash(&wt).await;
        git.worktree_remove(&wt).await;
        git.worktree_remove(&checkout).await;
        let state = r.brick(&code).map(|b| b.state.name()).unwrap_or("");
        self.store.journal_keyed(
            &r.id,
            "attempt",
            "end",
            Some(&code),
            Some(&format!("attempt:{code}:{attempt}")),
            json!({ "attempt": attempt, "ok": result.is_ok(), "state": state }),
        )?;
        result
    }

    /// A failed attempt in a waves run, for the coordinator's failure policy. `counted: false`:
    /// the attempt isn't the brick's fault (the model, the budget) and doesn't use one up.
    fn fail(&self, r: &mut Run, i: usize, kind: &str, error: &str, counted: bool) {
        if self.shared.is_none() {
            return;
        }
        let b = &mut r.bricks[i];
        b.failures.push(run::Failure {
            attempt: b.attempt,
            kind: kind.into(),
            model: b.builder.model.clone(),
            error: nasaq_mudaqqiq::secrets::redact(error).chars().take(600).collect(),
            action: None,
            unix: run::now(),
        });
        if !counted {
            b.max_attempts += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn build_and_verify(
        &self,
        r: &mut Run,
        i: usize,
        node: &Node,
        wt: &Path,
        checkout: &Path,
        base: &str,
        settings: &Settings,
        started: u64,
        sandbox: Option<&nasaq_tools::sandbox::Sandbox>,
    ) -> Result<(), ExecError> {
        let code = node.id.clone();
        let attempt = r.bricks[i].attempt;
        let plan = nasaq_mimar::PlanStore::new(&self.root).live()?;
        let pack = context::build(
            &self.root,
            wt,
            plan.as_ref(),
            node,
            r.bricks[i].rework_input.as_deref(),
            settings.context_chars,
        );
        let binding = r.bricks[i].builder.model.clone();
        let model = match self.host.connect(&binding).await {
            Ok(m) => m,
            Err(e) => {
                r.bricks[i].outcome = Some("failed".into());
                let why = format!("the builder's model {binding}: {e}");
                if self.shared.is_some() {
                    // Waves: the coordinator moves the brick to a fallback model.
                    self.fail(r, i, "provider", &why, false);
                    return self.transition(r, i, BrickState::Rework, Some(why));
                }
                return self.transition(r, i, BrickState::Blocked, Some(why));
            }
        };
        let unpriced = model.price.is_none();
        let Some(mode) = settings::mode(r.bricks[i].builder.autonomy) else {
            return self.transition(r, i, BrickState::Blocked, Some("autonomy below 2: a person builds it".into()));
        };
        self.transition(r, i, BrickState::Building, None)?;
        r.total_cost();
        // An attempt that ran out of turns gets twice as many the next time (the plan's estimate
        // was low), up to the settings' ceiling; the cost and time caps still hold.
        if r.bricks[i].outcome.as_deref() == Some("max_turns") {
            r.bricks[i].limits.turns = settings::more_turns(r.bricks[i].limits.turns);
        }
        let limits = r.bricks[i].limits.clone();
        let res = builder::attempt(builder::AttemptInput {
            host: self.host.clone(),
            root: &self.root,
            worktree: wt,
            run: &r.id,
            brick: node,
            attempt,
            pack: &pack.text,
            model,
            mode,
            limits: &limits,
            run_usd: self.meter.as_ref().map_or(r.cost_usd, |m| m.total()),
            run_cap: r.cap_usd,
            check_timeout: settings.timeout_secs,
            meter: self.meter.clone(),
            compact_at_tokens: settings.compact_at_tokens,
            sandbox: sandbox.cloned(),
            commands_ask: r.bricks[i].isolation.as_ref().and_then(|x| x.commands_ask.clone()),
        })
        .await;
        if let Some(m) = &self.meter {
            m.clear(&code);
        }
        {
            let u = &mut r.bricks[i].used;
            u.turns += res.turns;
            u.input_tokens += res.input_tokens;
            u.output_tokens += res.output_tokens;
            u.builder_usd += res.cost_usd;
            u.cost_usd = u.builder_usd + u.verifier_usd;
            u.secs += res.secs;
            u.unpriced |= unpriced;
            nasaq_domain::CacheUse::sum(&mut u.cache, res.cache);
        }
        let git = self.git();
        let head = git.rev(&r.bricks[i].branch).await.ok();
        r.bricks[i].head = head.clone();
        r.bricks[i].outcome = Some(res.outcome.clone());
        let mut ev = Evidence {
            brick: code.clone(),
            run: r.id.clone(),
            attempt,
            commits: Commits {
                base: base.to_string(),
                head: head.clone(),
                list: match &head {
                    Some(h) => git.log(base, h).await,
                    None => Vec::new(),
                },
            },
            report: res.report.clone(),
            context: pack.summary(),
            models: Models { builder: binding.clone(), verifier: None, same_model: false },
            timings: Timings { build_secs: res.secs, started_unix: started, ..Timings::default() },
            guard: res.guard.clone(),
            isolation: r.bricks[i].isolation.as_ref().and_then(|x| serde_json::to_value(x).ok()),
            ..Evidence::default()
        };

        if res.outcome != "handed_over" {
            let why = match res.outcome.as_str() {
                "stopped" => "the run was stopped".to_string(),
                "budget" => "the run's budget ran out during the attempt; its commits are kept".to_string(),
                "self_check_failed" => format!(
                    "the acceptance checks still failed after {} rounds:\n{}",
                    builder::SELF_CHECK_ROUNDS,
                    findings_text(&res.self_checks)
                ),
                "failed" => res.error.clone().unwrap_or_else(|| "the builder failed".into()),
                other => format!("the attempt reached a limit ({other})"),
            };
            ev.checks = res.self_checks.clone();
            if self.shared.is_some() {
                // Waves: the model's or the budget's fault doesn't use up an attempt, and the
                // coordinator decides what comes next (retry, fallback, a budget pause).
                let kind = match (res.outcome.as_str(), res.model_error) {
                    ("budget", _) => Some("budget"),
                    ("failed", Some(true)) => Some("transient"),
                    ("failed", Some(false)) => Some("provider"),
                    _ => None,
                };
                if let Some(kind) = kind {
                    self.fail(r, i, kind, &why, false);
                    self.save_evidence(r, i, ev, "failed", Some(&why), "")?;
                    r.bricks[i].rework_input = Some(match kind {
                        "budget" => {
                            "The run's budget ran out during your last attempt. Continue from your commits.".to_string()
                        }
                        _ => "The model failed during your last attempt. Continue from your commits.".to_string(),
                    });
                    return self.transition(r, i, BrickState::Rework, Some(why));
                }
                if res.outcome != "stopped" && res.outcome != "failed" {
                    self.fail(r, i, "limit", &why, true);
                }
            }
            let blocked = matches!(res.outcome.as_str(), "stopped" | "failed");
            if !blocked {
                r.bricks[i].quality_failed();
            }
            self.save_evidence(r, i, ev, if blocked { "blocked" } else { "failed" }, Some(&why), "")?;
            r.bricks[i].rework_input = Some(why.clone());
            let to = if blocked { BrickState::Blocked } else { BrickState::Rework };
            return self.transition(r, i, to, Some(why));
        }
        // Outputs alone (a step run, an environment installed) are a change too, and a spike,
        // research or review brick's result is its report: none of them needs a commit.
        let unchanged = head.as_deref() == Some(base);
        let report_only = res.report.is_some() && no_commit_needed(node);
        let outputs_only = unchanged && !report_only && !crate::outputs::list(wt).await.is_empty();
        let Some(head) = head.filter(|h| h != base || outputs_only || report_only) else {
            r.bricks[i].outcome = Some("no_changes".into());
            r.bricks[i].quality_failed();
            let why = "the builder handed over without changing anything".to_string();
            self.save_evidence(r, i, ev, "failed", Some(&why), "")?;
            r.bricks[i].rework_input = Some(why.clone());
            return self.transition(r, i, BrickState::Rework, Some(why));
        };

        self.transition(r, i, BrickState::Verifying, None)?;
        let assigned = nasaq_assign::AssignStore::new(&self.root)
            .current()
            .ok()
            .flatten()
            .and_then(|m| m.assignments.get(&code).and_then(|a| a.verifier.resolved.clone()));
        let choice = review::pick_reviewer(&binding, assigned.as_deref(), &self.host.models(&self.root));
        r.bricks[i].verifier = verifier_of(&choice);
        raise_for_same_model(&mut r.bricks[i].gates, &choice);
        let v = verify::verify(VerifyInput {
            host: self.host.clone(),
            root: &self.root,
            checkout,
            run: &r.id,
            brick: node,
            attempt,
            base,
            head: &head,
            report: res.report.as_ref(),
            settings,
            reviewer: &choice,
            builder: &binding,
            sandbox,
            worktree: Some(wt),
        })
        .await?;
        let choice = v.reviewer.clone();
        if v.checks.iter().any(|c| !c.ok && c.text.contains("(contested by the builder:")) {
            raise_for_contest(&mut r.bricks[i].gates);
        }
        r.bricks[i].verifier = verifier_of(&choice);
        raise_for_same_model(&mut r.bricks[i].gates, &choice);
        {
            let u = &mut r.bricks[i].used;
            u.verifier_usd += v.review.cost_usd.unwrap_or(0.0);
            u.input_tokens += v.review_tokens.0;
            u.output_tokens += v.review_tokens.1;
            u.cost_usd = u.builder_usd + u.verifier_usd;
            u.secs += v.verify_secs + v.review_secs;
            u.unpriced |= v.review.skipped.is_none() && v.review.cost_usd.is_none();
        }
        for c in &v.checks {
            self.event(r, "brick.check", &code, json!({ "attempt": attempt, "id": c.id, "ok": c.ok }));
        }
        if v.review.skipped.is_none() {
            self.event(
                r,
                "brick.verdict",
                &code,
                json!({
                    "attempt": attempt, "verdict": v.review.verdict, "model": v.review.model,
                    "same_model": v.review.same_model, "cost_usd": v.review.cost_usd,
                }),
            );
        }
        ev.checks = v.checks.clone();
        ev.review = Some(v.review.clone());
        ev.models =
            Models { builder: binding.clone(), verifier: Some(choice.model.clone()), same_model: choice.same_model };
        ev.timings.verify_secs = v.verify_secs;
        ev.timings.review_secs = v.review_secs;
        let (next, why) = if v.layer1 == Layer1::Blocked {
            r.bricks[i].violation = true;
            (
                BrickState::Blocked,
                Some(format!("verification found what a person must look at:\n{}", findings_text(&v.checks))),
            )
        } else if v.layer1 == Layer1::Rework {
            (BrickState::Rework, Some(format!("verification failed:\n{}", findings_text(&v.checks))))
        } else if let Some(e) = &v.review_error {
            if self.shared.is_some() {
                // Waves: the reviewer's model failed, not the brick; the coordinator retries.
                let why = format!("the review couldn't run: {e}");
                self.fail(r, i, "reviewer", &why, false);
                (BrickState::Rework, Some(why))
            } else {
                (BrickState::Blocked, Some(format!("the review couldn't run: {e}")))
            }
        } else if !v.review.passed() {
            (BrickState::Rework, Some(review_reasons(&v.review)))
        } else if r.bricks[i].gate(GateKind::Review).is_some() {
            (BrickState::InReview, None)
        } else {
            (BrickState::Done, None)
        };
        if next == BrickState::Rework && v.review_error.is_none() {
            self.fail(r, i, "verification", why.as_deref().unwrap_or(""), true);
        }
        if (next == BrickState::Rework && v.review_error.is_none())
            || (next == BrickState::Blocked && v.layer1 == Layer1::Blocked)
        {
            r.bricks[i].quality_failed();
        }
        if v.checks.iter().any(|c| c.id == "touch_set" && !c.ok) {
            r.bricks[i].touch_violations += 1;
        }
        r.bricks[i].verified = matches!(next, BrickState::InReview | BrickState::Done);
        let outcome = match next {
            BrickState::Blocked => "blocked",
            BrickState::Rework => "failed",
            _ => "passed",
        };
        self.save_evidence(r, i, ev, outcome, why.as_deref(), &v.patch)?;
        self.host.emit(json!({
            "type": "verdict", "run": r.id, "brick": code, "attempt": attempt, "ok": v.passed(),
            "review": v.review,
            // Waves: a verified brick waits for the coordinator to merge it.
            "next": if self.shared.is_some() && next == BrickState::Done { "integrating" } else { next.name() },
        }));
        match next {
            BrickState::InReview => {
                self.transition(r, i, BrickState::InReview, None)?;
                self.open_gate(r, i, GateKind::Review)?;
            }
            // Waves: the coordinator merges, one brick at a time, in dependency order.
            BrickState::Done if self.shared.is_some() => self.transition(r, i, BrickState::Integrating, None)?,
            BrickState::Done => self.merge(r, i, None).await?,
            other => {
                r.bricks[i].rework_input = why.clone();
                self.transition(r, i, other, why)?;
            }
        }
        Ok(())
    }

    // ---- the coordinator's steps (waves runs) ---------------------------------------------------

    /// One attempt at brick `code` of the shared waves run, from dispatch to its verdict's state.
    pub async fn attempt_brick(&self, code: &str) -> Result<(), ExecError> {
        let Some(shared) = &self.shared else { return Err(ExecError::Failed("not a waves run".into())) };
        let mut r = shared.get();
        let i = r
            .bricks
            .iter()
            .position(|b| b.brick == code)
            .ok_or_else(|| ExecError::Conflict(format!("brick {code} isn't in {}", r.id)))?;
        self.attempt(&mut r, i).await
    }

    /// Moves brick `code` of the shared waves run to `to`, recording and telling.
    pub fn move_brick(&self, code: &str, to: BrickState, reason: Option<String>) -> Result<(), ExecError> {
        self.move_brick_with(code, to, reason, |_| {})
    }

    /// Changes brick `code` with `f` and moves it to `to` in one save of the shared waves run, so a
    /// crash leaves it either as it was or both changed and moved, never changed but not moved.
    pub fn move_brick_with(
        &self,
        code: &str,
        to: BrickState,
        reason: Option<String>,
        f: impl FnOnce(&mut BrickRun),
    ) -> Result<(), ExecError> {
        let Some(shared) = &self.shared else { return Err(ExecError::Failed("not a waves run".into())) };
        let mut r = shared.get();
        let i = r
            .bricks
            .iter()
            .position(|b| b.brick == code)
            .ok_or_else(|| ExecError::Conflict(format!("brick {code} isn't in {}", r.id)))?;
        f(&mut r.bricks[i]);
        if to == BrickState::Rework || to == BrickState::Blocked {
            r.bricks[i].rework_input = reason.clone().or(r.bricks[i].rework_input.take());
        }
        self.transition(&mut r, i, to, reason)
    }

    /// Opens brick `code`'s gate `kind` in the shared waves run.
    pub fn open_brick_gate(&self, code: &str, kind: GateKind) -> Result<(), ExecError> {
        let Some(shared) = &self.shared else { return Err(ExecError::Failed("not a waves run".into())) };
        let mut r = shared.get();
        let i = r
            .bricks
            .iter()
            .position(|b| b.brick == code)
            .ok_or_else(|| ExecError::Conflict(format!("brick {code} isn't in {}", r.id)))?;
        self.open_gate(&mut r, i, kind)
    }

    /// Merges brick `code` (`integrating`) of the shared waves run into the run branch, once: a
    /// head that is in the run branch already (a merge before a restart) isn't merged again. A
    /// clean merge moves the brick to `done`; a conflict changes nothing and names the files.
    pub async fn merge_brick(&self, code: &str) -> Result<Merged, ExecError> {
        let Some(shared) = &self.shared else { return Err(ExecError::Failed("not a waves run".into())) };
        let mut r = shared.get();
        let i = r
            .bricks
            .iter()
            .position(|b| b.brick == code)
            .ok_or_else(|| ExecError::Conflict(format!("brick {code} isn't in {}", r.id)))?;
        let git = self.git();
        let run_branch = r.snapshot.branch.clone();
        let b = r.bricks[i].clone();
        let head = git.rev(&b.branch).await?;
        let run_head = git.rev(&run_branch).await?;
        let key = format!("merge:{code}@{}", head.get(..12).unwrap_or(&head));
        self.store.journal_keyed(
            &r.id,
            "merge",
            "start",
            Some(code),
            Some(&key),
            json!({ "into": run_branch, "head": head, "run_head": run_head }),
        )?;
        let outcome = if git.is_ancestor(&head, &run_head).await {
            let sha = git.merge_of(&run_branch, &head).await.unwrap_or_else(|| run_head.clone());
            Merged::Already(sha)
        } else {
            let files = git.conflicts(&run_head, &head).await?;
            if !files.is_empty() {
                Merged::Conflict(files)
            } else {
                // The approval of the review gate, if any, goes in the message.
                let by = b
                    .gate(GateKind::Review)
                    .and_then(|g| g.decisions.iter().rev().find(|d| d.decision == "approve"))
                    .map(|d| d.by.clone());
                let mut msg = format!("nasaq: merge brick {} {}\n\n", b.brick, b.title);
                if let Some(by) = &by {
                    msg.push_str(&format!("Approved by {by}.\n\n"));
                }
                msg.push_str(&format!("Nasaq-Brick: {}\nNasaq-Run: {}\nNasaq-Evidence: {}", b.brick, r.id, b.evidence));
                match git.merge_into(&run_branch, &b.branch, &msg).await {
                    Ok(m) => Merged::Now(m),
                    Err(ExecError::Conflict(_)) => Merged::Conflict(git.conflicts(&run_head, &head).await?),
                    Err(e) => return Err(e),
                }
            }
        };
        let (ok, detail) = match &outcome {
            Merged::Now(m) | Merged::Already(m) => (true, json!({ "merge": m })),
            Merged::Conflict(f) => (false, json!({ "conflicts": f })),
        };
        let mut d = detail;
        d["ok"] = json!(ok);
        self.store.journal_keyed(&r.id, "merge", "end", Some(code), Some(&key), d)?;
        if let Merged::Now(m) | Merged::Already(m) = &outcome {
            r.bricks[i].merge = Some(m.clone());
            r.bricks[i].head = Some(head);
            r.bricks[i].integration = Some(run::Integration {
                status: "merged".into(),
                files: Vec::new(),
                conflicts: r.bricks[i].integration.as_ref().map_or(0, |x| x.conflicts),
                by: r.bricks[i].integration.as_ref().and_then(|x| x.by.clone()),
                unix: run::now(),
            });
            self.event(&r, "brick.merged", code, json!({ "merge": m, "branch": run_branch }));
            self.merged(&mut r, i)?;
        }
        Ok(outcome)
    }

    /// Brick `i` is in the run branch now: `done`, or `in_review` at its `approve_after` gate.
    fn merged(&self, r: &mut Run, i: usize) -> Result<(), ExecError> {
        let after = r.bricks[i].gate(GateKind::ApproveAfter).is_some_and(|g| g.status != GateStatus::Approved);
        if !after {
            return self.transition(r, i, BrickState::Done, None);
        }
        self.transition(r, i, BrickState::InReview, None)?;
        self.open_gate(r, i, GateKind::ApproveAfter)
    }

    /// Brick `code` of the shared waves run was merged by an integration brick: `done`, or
    /// `in_review` at its `approve_after` gate.
    pub fn settle_merged(&self, code: &str) -> Result<(), ExecError> {
        let Some(shared) = &self.shared else { return Err(ExecError::Failed("not a waves run".into())) };
        let mut r = shared.get();
        let i = r
            .bricks
            .iter()
            .position(|b| b.brick == code)
            .ok_or_else(|| ExecError::Conflict(format!("brick {code} isn't in {}", r.id)))?;
        self.merged(&mut r, i)
    }

    /// Changes brick `code` of the shared waves run with `f` and saves it.
    pub fn update_brick(&self, code: &str, f: impl FnOnce(&mut BrickRun)) -> Result<Run, ExecError> {
        let Some(shared) = &self.shared else { return Err(ExecError::Failed("not a waves run".into())) };
        let mut r = shared.get();
        let i = r
            .bricks
            .iter()
            .position(|b| b.brick == code)
            .ok_or_else(|| ExecError::Conflict(format!("brick {code} isn't in {}", r.id)))?;
        f(&mut r.bricks[i]);
        self.persist(&mut r, Some(i))?;
        Ok(r)
    }

    /// Logs event `kind` for brick `code` of run `r`.
    pub fn brick_event(&self, r: &Run, kind: &str, code: &str, payload: Value) {
        self.event(r, kind, code, payload);
    }

    fn save_evidence(
        &self,
        r: &mut Run,
        i: usize,
        mut ev: Evidence,
        outcome: &str,
        why: Option<&str>,
        patch: &str,
    ) -> Result<(), ExecError> {
        let b = &r.bricks[i];
        let d = nasaq_mudaqqiq::diff::parse(patch);
        let (added, removed) = d.size();
        ev.outcome = outcome.into();
        ev.diff = DiffSummary { files: d.stats(), added, removed, ..DiffSummary::default() };
        ev.cost = Cost {
            builder_usd: b.used.builder_usd,
            verifier_usd: b.used.verifier_usd,
            total_usd: b.used.cost_usd,
            input_tokens: b.used.input_tokens,
            output_tokens: b.used.output_tokens,
            unpriced: b.used.unpriced,
            cache: b.used.cache,
        };
        let now = run::now();
        ev.timings.finished_unix = now;
        ev.created_unix = now;
        ev.attempts = vec![AttemptOutcome {
            attempt: b.attempt,
            outcome: outcome.into(),
            reason: why.map(String::from),
            unix: now,
        }];
        evidence::save(&self.root, ev, patch)?;
        Ok(())
    }

    /// Merges brick `i` into the run branch: `done`.
    async fn merge(&self, r: &mut Run, i: usize, by: Option<&str>) -> Result<(), ExecError> {
        let b = &r.bricks[i];
        let mut msg = format!("nasaq: merge brick {} {}\n\n", b.brick, b.title);
        if let Some(by) = by {
            msg.push_str(&format!("Approved by {by}.\n\n"));
        }
        msg.push_str(&format!("Nasaq-Brick: {}\nNasaq-Run: {}\nNasaq-Evidence: {}", b.brick, r.id, b.evidence));
        let merge = match self.git().merge_into(&r.snapshot.branch, &b.branch, &msg).await {
            Ok(m) => m,
            Err(e) => {
                let why = format!("the merge into {} failed: {e}", r.snapshot.branch);
                return self.transition(r, i, BrickState::Blocked, Some(why));
            }
        };
        r.bricks[i].merge = Some(merge.clone());
        let code = r.bricks[i].brick.clone();
        self.event(r, "brick.merged", &code, json!({ "merge": merge, "branch": r.snapshot.branch }));
        self.merged(r, i)
    }

    // ---- commands --------------------------------------------------------------------------------

    fn locate(&self, brick: &str, run: Option<&str>) -> Result<(Run, usize), ExecError> {
        let r = match (run, &self.shared) {
            (Some(id), _) => self.load(id)?,
            (None, Some(s)) => s.get(),
            (None, None) => self
                .store
                .with_brick(brick)
                .ok_or_else(|| ExecError::Conflict(format!("brick {brick} isn't in a run")))?,
        };
        let i = r
            .bricks
            .iter()
            .position(|b| b.brick == brick)
            .ok_or_else(|| ExecError::Conflict(format!("brick {brick} isn't in {}", r.id)))?;
        Ok((r, i))
    }

    /// Reopens `r` after a person's command on brick `i`. In a waves run the coordinator sets the
    /// run's status; only the brick is saved.
    fn reopen(&self, r: &mut Run, i: usize) -> Result<(), ExecError> {
        if self.shared.is_none() {
            r.status =
                if r.bricks.iter().any(|b| b.awaiting().is_some()) { RunStatus::Waiting } else { RunStatus::Running };
            r.finished_unix = None;
        }
        self.persist(r, Some(i))
    }

    /// Decides a B-gate. Returns the run and the gate; `true` when the run should be advanced
    /// (an approved start, a send-back).
    pub async fn decide_gate(&self, d: &Decide<'_>) -> Result<(Run, bool), ExecError> {
        let Decide { brick, gate, decision, comment, by, run, req, minutes } = *d;
        if !by_person(by) {
            // An agent trying to decide a gate is on record, not only refused (ADR 0027).
            self.host.log(
                &self.root,
                nasaq_domain::NewEvent::new("gate.refused").node(brick.to_string()).payload(json!({
                    "gate": "B", "kind": gate.name(), "decision": decision, "by": by, "run": run,
                    "reason": "only a person decides a B-gate",
                })),
            );
            return Err(ExecError::NotAllowed(format!("only a person decides a B-gate (`user:<name>`), not `{by}`")));
        }
        let (mut r, i) = self.locate(brick, run)?;
        let status = r.bricks[i].gate(gate).map(|g| g.status);
        if status != Some(GateStatus::Awaiting) {
            return Err(ExecError::Conflict(format!("brick {brick}'s {} gate isn't waiting", gate.name())));
        }
        if decision == "send_back" && comment.trim().is_empty() {
            return Err(ExecError::Failed("sending back needs a note for the next attempt".into()));
        }
        if decision == "send_back" && gate == GateKind::ApproveBefore {
            return Err(ExecError::Conflict("nothing was built yet: approve the start or cancel the brick".into()));
        }
        if decision == "cancel" && gate == GateKind::ApproveAfter {
            return Err(ExecError::Conflict(
                "the brick is merged into the run branch already: approve it or send it back".into(),
            ));
        }
        let new_status = match decision {
            "approve" => GateStatus::Approved,
            "send_back" => GateStatus::SentBack,
            "cancel" => GateStatus::Cancelled,
            other => return Err(ExecError::Failed(format!("unknown decision `{other}` (approve, send_back, cancel)"))),
        };
        let unix = run::now();
        let review = self.record_review(&r, i, gate, decision, by, minutes, unix);
        let d = GateDecision {
            decision: decision.into(),
            by: by.into(),
            comment: comment.into(),
            unix,
            minutes: Some(review.minutes),
        };
        {
            let g = r.bricks[i].gate_mut(gate).expect("checked above");
            g.status = new_status;
            g.decisions.push(d);
        }
        let g = r.bricks[i].gate(gate).cloned().expect("checked above");
        self.reopen(&mut r, i)?;
        self.emit_gate_review(&r, brick, &g, req, &review);
        self.event(
            &r,
            "gate.decided",
            brick,
            json!({ "gate": "B", "kind": gate.name(), "decision": decision, "by": by, "comment": comment }),
        );
        let mut go_on = false;
        match (gate, new_status) {
            (GateKind::ApproveBefore, GateStatus::Approved) => go_on = true,
            (GateKind::ApproveAfter, GateStatus::Approved) => {
                self.transition(&mut r, i, BrickState::Done, None)?;
                go_on = true;
            }
            (GateKind::Review, GateStatus::Approved) => {
                if self.shared.is_some() {
                    // Waves: the coordinator merges it, in order.
                    self.transition(&mut r, i, BrickState::Integrating, None)?;
                } else {
                    self.merge(&mut r, i, Some(by)).await?;
                }
                go_on = true;
            }
            (_, GateStatus::SentBack) => {
                let b = &mut r.bricks[i];
                b.quality_failed();
                if gate == GateKind::ApproveAfter {
                    // Found after it was merged: an escape (mimar.md §10). The next attempt's
                    // changes come on top of what is merged.
                    b.escaped = true;
                    b.rework_input = Some(format!(
                        "A person sent it back after it was merged into the run branch: {comment}. Your earlier changes \
                         are in the run branch; make the follow-up change on top of them."
                    ));
                } else {
                    b.rework_input = Some(format!("A person sent it back: {comment}"));
                }
                if b.attempt >= b.max_attempts {
                    b.max_attempts = b.attempt + 1;
                }
                // The review gate opens again after the next attempt.
                self.transition(&mut r, i, BrickState::Rework, Some(format!("sent back by {by}: {comment}")))?;
                go_on = true;
            }
            (_, GateStatus::Cancelled) => {
                self.transition(&mut r, i, BrickState::Skipped, Some(format!("cancelled by {by}")))?;
                go_on = true;
            }
            _ => {}
        }
        Ok((self.load(&r.id)?, go_on))
    }

    /// Sends a brick back from `in_review` or `blocked` with `note`.
    pub async fn send_back(&self, brick: &str, note: &str, by: &str, run: Option<&str>) -> Result<Run, ExecError> {
        if note.trim().is_empty() {
            return Err(ExecError::Failed("sending back needs a note for the next attempt".into()));
        }
        let (r, i) = self.locate(brick, run)?;
        match r.bricks[i].state {
            BrickState::InReview => Ok(self
                .decide_gate(&Decide {
                    brick,
                    gate: r.bricks[i].awaiting().map_or(GateKind::Review, |g| g.gate),
                    decision: "send_back",
                    comment: note,
                    by,
                    run: Some(&r.id),
                    req: None,
                    minutes: None,
                })
                .await?
                .0),
            BrickState::Blocked => self.retry(brick, Some(note), run).await,
            s => Err(ExecError::Conflict(format!(
                "brick {brick} is {}: only in_review or blocked bricks are sent back",
                s.name()
            ))),
        }
    }

    /// Starts again a brick that is `blocked` or `rework`: attempts are counted again.
    pub async fn retry(&self, brick: &str, note: Option<&str>, run: Option<&str>) -> Result<Run, ExecError> {
        let (mut r, i) = self.locate(brick, run)?;
        if !matches!(r.bricks[i].state, BrickState::Blocked | BrickState::Rework) {
            return Err(ExecError::Conflict(format!(
                "brick {brick} is {}: only blocked or rework bricks are retried",
                r.bricks[i].state.name()
            )));
        }
        let settings = settings::load(&self.root);
        // A brick blocked for what reached its commits (outside the touch set, a secret) starts
        // again from the run branch: those commits are dropped from it.
        if r.bricks[i].violation {
            let (branch, run_branch) = (r.bricks[i].branch.clone(), r.snapshot.branch.clone());
            self.git().run(&["branch", "-f", &branch, &run_branch]).await?;
            r.bricks[i].head = None;
        }
        let b = &mut r.bricks[i];
        b.max_attempts = b.attempt + settings.max_attempts;
        b.violation = false;
        if let Some(n) = note.map(str::trim).filter(|n| !n.is_empty()) {
            b.rework_input = Some(
                format!("{}\n\nA person's note: {n}", b.rework_input.clone().unwrap_or_default()).trim().to_string(),
            );
        }
        self.store.clear_stop(&r.id);
        self.reopen(&mut r, i)?;
        if r.bricks[i].state != BrickState::Rework {
            self.transition(&mut r, i, BrickState::Rework, Some(note.unwrap_or("retried").to_string()))?;
        }
        Ok(r)
    }

    /// Takes a brick out of its run.
    pub async fn skip(&self, brick: &str, reason: &str, run: Option<&str>) -> Result<Run, ExecError> {
        if reason.trim().is_empty() {
            return Err(ExecError::Failed("skipping needs a reason".into()));
        }
        let (mut r, i) = self.locate(brick, run)?;
        if !matches!(
            r.bricks[i].state,
            BrickState::Ready | BrickState::Rework | BrickState::Blocked | BrickState::InReview
        ) {
            return Err(ExecError::Conflict(format!(
                "brick {brick} is {}: it can't be skipped now",
                r.bricks[i].state.name()
            )));
        }
        if r.bricks[i].awaiting().is_some_and(|g| g.gate == GateKind::ApproveAfter) {
            return Err(ExecError::Conflict(format!(
                "brick {brick} is merged into the run branch already: approve it or send it back"
            )));
        }
        for g in r.bricks[i].gates.iter_mut().filter(|g| g.status == GateStatus::Awaiting) {
            g.status = GateStatus::Cancelled;
        }
        let dir = worktrees_dir(&self.root)?;
        let git = self.git();
        git.worktree_remove(&dir.join(format!("{}-{brick}", r.id))).await;
        git.worktree_remove(&dir.join(format!("{}-{brick}-verify", r.id))).await;
        self.transition(&mut r, i, BrickState::Skipped, Some(reason.to_string()))?;
        if self.shared.is_none() && r.bricks.iter().all(|b| b.state.terminal()) {
            let status = if r.bricks.iter().any(|b| b.state == BrickState::Blocked) {
                RunStatus::Blocked
            } else {
                RunStatus::Done
            };
            return self.conclude(r, status).await;
        }
        Ok(r)
    }

    /// Asks run `id` (default the newest) to stop; `true` when it was running.
    pub fn stop(&self, id: Option<&str>) -> Result<(Run, bool), ExecError> {
        let r = match id {
            Some(id) => self.store.load(id)?,
            None => self.store.latest()?.ok_or_else(|| ExecError::NoRun("(none)".into()))?,
        };
        let running = r.status == RunStatus::Running;
        if running || r.status == RunStatus::Waiting {
            self.store.request_stop(&r.id)?;
        }
        Ok((r, running))
    }

    /// Stops a waiting run now (nothing is advancing it).
    pub fn stop_waiting(&self, id: &str) -> Result<Run, ExecError> {
        let r = self.store.load(id)?;
        self.store.clear_stop(id);
        self.finish(r, RunStatus::Stopped)
    }

    /// The bricks waiting for a person, oldest first.
    pub fn review_queue(&self) -> Vec<Value> {
        let plan = nasaq_mimar::PlanStore::new(&self.root).live().ok().flatten();
        let now = run::now();
        let mut items: Vec<(u64, u32, Value)> = Vec::new();
        for r in self.store.all() {
            for b in &r.bricks {
                let Some(g) = b.awaiting() else { continue };
                let node = b.contract.as_ref().or_else(|| plan.as_ref().and_then(|p| p.find(&b.brick)));
                let since = g.opened_unix.or(b.history.last().map(|h| h.unix)).unwrap_or(r.updated_unix);
                let review_min = node.and_then(|n| n.estimate.as_ref()).map(|e| e.review_min);
                let counted = if g.gate.reviews_work() { review_min.unwrap_or(0) } else { 0 };
                items.push((
                    since,
                    counted,
                    json!({
                        "run": r.id, "brick": b.brick, "title": b.title, "gate": g.gate.name(), "since_unix": since,
                        "opened_unix": g.opened_unix, "waiting_secs": now.saturating_sub(since),
                        "same_model": b.verifier.same_model,
                        "builder": b.builder, "verifier": b.verifier, "attempt": b.attempt, "cost_usd": b.used.cost_usd,
                        "risk": node.and_then(|n| n.risk).map(|x| x.name()),
                        "review_min": review_min, "estimate_min": review_min,
                        "merge": if g.gate == GateKind::ApproveAfter { json!(b.merge) } else { Value::Null },
                        "evidence": b.evidence,
                    }),
                ));
            }
        }
        items.sort_by_key(|(s, _, _)| *s);
        let cap = self.capacity_with(items.iter().map(|(_, m, _)| *m).sum());
        let mut left = cap.left_min;
        items
            .into_iter()
            .map(|(_, m, mut v)| {
                v["fits_today"] = json!(m <= left);
                left = left.saturating_sub(m);
                v
            })
            .collect()
    }

    /// Today's review capacity: what was reviewed (every run) and what waits for a person.
    pub fn capacity(&self) -> crate::reviews::Capacity {
        let plan = nasaq_mimar::PlanStore::new(&self.root).live().ok().flatten();
        let waiting = self
            .store
            .all()
            .iter()
            .flat_map(|r| r.bricks.clone())
            .filter(|b| b.awaiting().is_some_and(|g| g.gate.reviews_work()))
            .map(|b| {
                b.contract
                    .as_ref()
                    .or_else(|| plan.as_ref().and_then(|p| p.find(&b.brick)))
                    .and_then(|n| n.estimate.as_ref())
                    .map_or(0, |e| e.review_min)
            })
            .sum();
        self.capacity_with(waiting)
    }

    fn capacity_with(&self, waiting: u32) -> crate::reviews::Capacity {
        let s = settings::load(&self.root);
        crate::reviews::Capacity::new(s.minutes_per_day, crate::reviews::reviewed_today(&self.root), waiting)
    }

    /// The `review` message's fields for `brick`: what a person reviews. Records when the review
    /// of its waiting gate was first opened, to measure its minutes.
    pub fn review_view(&self, brick: &str, run: Option<&str>) -> Result<Value, ExecError> {
        let (r, i) = self.locate(brick, run)?;
        let b = &r.bricks[i];
        let gate = b.awaiting().cloned();
        let opened =
            gate.as_ref().map(|g| crate::reviews::mark_open(&self.root, &r.id, brick, g.gate.name(), g.opened_unix));
        let ev = evidence::load(&self.root, brick);
        let diff = std::fs::read_to_string(evidence::dir(&self.root, brick).join("diff.patch")).unwrap_or_default();
        Ok(json!({
            "run": r.id, "brick": b, "gate": gate, "contract": self.node_of(b),
            "evidence": ev, "diff": diff, "capacity": self.capacity(), "opened_unix": opened,
        }))
    }

    /// The `brick_run` message's fields for `brick`.
    pub fn brick_view(&self, brick: &str, run: Option<&str>) -> Result<Value, ExecError> {
        let (r, i) = self.locate(brick, run)?;
        let plan = nasaq_mimar::PlanStore::new(&self.root).live()?;
        let contract =
            plan.as_ref().and_then(|p| p.find(brick)).map(|n| serde_json::to_value(n).unwrap_or(Value::Null));
        let assignment = nasaq_assign::AssignStore::new(&self.root)
            .current()
            .ok()
            .flatten()
            .and_then(|m| m.assignments.get(brick).map(|a| serde_json::to_value(a).unwrap_or(Value::Null)));
        let ev = evidence::load(&self.root, brick).filter(|e| e.run == r.id);
        Ok(json!({
            "run": r.id, "brick": r.bricks[i], "contract": contract, "assignment": assignment,
            "checks": ev.as_ref().map(|e| json!(e.checks)).unwrap_or(json!([])),
            "review": ev.as_ref().and_then(|e| e.review.clone()),
            "report": ev.as_ref().and_then(|e| e.report.clone()),
            "commits": ev.as_ref().map(|e| json!(e.commits)),
            "context": ev.as_ref().map(|e| json!(e.context)),
        }))
    }

    /// The `evidence` message's fields for `brick`.
    pub fn evidence_view(&self, brick: &str, with_diff: bool) -> Value {
        let dir = evidence::dir(&self.root, brick);
        let files: Vec<String> = std::fs::read_dir(&dir)
            .map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        let mut v = json!({ "brick": brick, "path": evidence::rel(brick), "evidence": evidence::load(&self.root, brick), "files": files });
        if with_diff {
            v["diff"] = json!(std::fs::read_to_string(dir.join("diff.patch")).unwrap_or_default());
        }
        v
    }
}

/// What the brick misses of the Definition of Ready (mimar.md §6.3) that code can check here;
/// dependencies, the assignment and staleness are checked by the start rules.
pub fn not_ready(n: &Node) -> Vec<String> {
    let mut out = Vec::new();
    if n.deliverable.trim().is_empty() {
        out.push("the brick states no deliverable".to_string());
    }
    if n.acceptance.is_empty() {
        out.push("the brick has no acceptance items".to_string());
    }
    if n.touches.is_empty() {
        out.push("the brick declares no touch set".to_string());
    }
    if n.risk.is_none() {
        out.push("the brick has no risk set".to_string());
    }
    if n.estimate.is_none() {
        out.push("the brick has no estimate".to_string());
    }
    out
}

fn verifier_of(c: &ReviewerChoice) -> Verifier {
    Verifier { model: Some(c.model.clone()), same_model: c.same_model, reason: c.reason.clone() }
}

/// With the review on the builder's own model, a person reviews: the `review` gate is added.
fn raise_for_same_model(gates: &mut Vec<Gate>, c: &ReviewerChoice) {
    if !c.same_model || gates.iter().any(|g| g.gate == GateKind::Review) {
        return;
    }
    gates.push(Gate {
        gate: GateKind::Review,
        status: GateStatus::Pending,
        source: GateSource::SameModel,
        reason: c.reason.clone(),
        opened_unix: None,
        decisions: Vec::new(),
    });
}

/// A contested check: a person reviews the brick, whatever its plan gates (policy outside the
/// model: the builder can't excuse its own check).
fn raise_for_contest(gates: &mut Vec<Gate>) {
    if gates.iter().any(|g| g.gate == GateKind::Review) {
        return;
    }
    gates.push(Gate {
        gate: GateKind::Review,
        status: GateStatus::Pending,
        source: GateSource::Contested,
        reason: Some("the builder contested an acceptance check; judge whether the contest holds".into()),
        opened_unix: None,
        decisions: Vec::new(),
    });
}

fn review_reasons(r: &nasaq_mudaqqiq::Review) -> String {
    let mut s = format!("the review ({}) asked for rework:\n", r.model.as_deref().unwrap_or("?"));
    for x in &r.reasons {
        s.push_str(&format!("- {x}\n"));
    }
    for a in r.acceptance.iter().filter(|a| a.verdict != "met") {
        s.push_str(&format!("- acceptance {} is {}: {}\n", a.item, a.verdict, a.evidence));
    }
    for t in &r.missing_tests {
        s.push_str(&format!("- missing test: {t}\n"));
    }
    if r.false_fix.suspected {
        s.push_str(&format!("- false fix suspected: {}\n", r.false_fix.why));
    }
    s
}

/// What a crash left in the worktree `wt` of brick `node`: its uncommitted changes inside the
/// touch set are committed on the brick branch as a checkpoint, and its outputs are stashed.
/// Whether there was work to commit.
pub async fn salvage(wt: &Path, node: &Node) -> bool {
    if !wt.join(".git").exists() {
        return false;
    }
    let Ok(scope) = nasaq_tools::TouchSet::new(&node.touches) else { return false };
    let keep = move |p: &str| !nasaq_tools::protected(p) && scope.matches(p);
    let msg = format!("nasaq({}): work found in the worktree after a restart", node.id);
    let committed = matches!(Git::new(wt).commit_scoped(&msg, &keep).await, Ok((Some(_), _)));
    crate::outputs::stash(wt).await;
    committed
}

/// Whether brick `node`'s result can be its report alone, with no commit: a spike, research or
/// review brick answers a question rather than changing files.
pub fn no_commit_needed(node: &Node) -> bool {
    matches!(
        node.kind,
        Some(nasaq_mimar::BrickKind::Spike | nasaq_mimar::BrickKind::Research | nasaq_mimar::BrickKind::Review)
    )
}

/// Turns `node`'s whole-suite acceptance checks into items for the reviewer when `others` (bricks
/// of the run still to build) holds one the brick doesn't come after: the suite can still fail on
/// their part, which this brick can't fix (A50, mimar.md W10).
pub fn defer_suite_checks(node: &mut Node, plan: &nasaq_mimar::Plan, others: &[String]) {
    let mut run = vec![node.id.clone()];
    run.extend(others.iter().cloned());
    if !nasaq_mimar::suite_waits(plan, &node.id, &run) {
        return;
    }
    for a in &mut node.acceptance {
        if let Some(c) = a.check.clone().filter(|c| nasaq_mimar::review_check(c).is_none())
            && nasaq_mimar::checks::whole_suite(&c)
        {
            a.check = Some(format!(
                "review: `{}` runs the whole suite, which bricks still to come can break; judge this brick's own part \
                 of it: {}",
                c.trim(),
                a.text
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn work_a_crash_left_in_the_worktree_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = (dir.path().join("repo"), dir.path().join("RUN-0001-1.1.1.1"));
        std::fs::create_dir_all(&repo).unwrap();
        let git = |d: &Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
                .args(args)
                .current_dir(d)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join(".gitignore"), "state/\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        Git::new(&repo).worktree_add(&wt, "nasaq/run-0001-1.1.1.1", "main").await.unwrap();
        // The interrupted attempt wrote its file and ran a step, then the engine died.
        std::fs::create_dir_all(wt.join("src")).unwrap();
        std::fs::write(wt.join("src/report.py"), "def f(): pass\n").unwrap();
        std::fs::write(wt.join("outside.txt"), "not the brick's").unwrap();
        std::fs::create_dir_all(wt.join("state")).unwrap();
        std::fs::write(wt.join("state/step1.done"), "1").unwrap();
        let mut node = Node::new("1.1.1.1", NodeType::Brick, "Report");
        node.touches = vec!["src/**".into()];
        assert!(salvage(&wt, &node).await, "the work is committed");
        let files = git(&repo, &["show", "--name-only", "--format=", "nasaq/run-0001-1.1.1.1"]);
        assert_eq!(files, "src/report.py", "only the touch set");
        assert!(crate::outputs::stash_of(&wt).join("state/step1.done").is_file(), "the step's output is kept");
        // Nothing new: nothing to commit.
        assert!(!salvage(&wt, &node).await);
    }

    #[test]
    fn a_spike_is_done_by_its_report() {
        let mut n = Node::new("1.1.1.1", NodeType::Brick, "Read the store");
        n.kind = Some(nasaq_mimar::BrickKind::Spike);
        assert!(no_commit_needed(&n));
        n.kind = Some(nasaq_mimar::BrickKind::Code);
        assert!(!no_commit_needed(&n));
    }

    #[test]
    fn whole_suite_checks_wait_for_the_bricks_still_to_come() {
        use nasaq_mimar::{Acceptance, Plan};
        let brick = |id: &str, deps: &[&str]| {
            let mut b = Node::new(id, NodeType::Brick, id);
            b.acceptance = vec![
                Acceptance { text: "Its tests pass".into(), check: Some("python -m unittest tests.test_a".into()) },
                Acceptance {
                    text: "The suite passes".into(),
                    check: Some("python -m unittest discover -s tests".into()),
                },
            ];
            b.depends_on = deps.iter().map(|d| d.to_string()).collect();
            b
        };
        let mut story = Node::new("1.1.1", NodeType::Story, "S");
        story.children = vec![brick("1.1.1.1", &[]), brick("1.1.1.2", &[]), brick("1.1.1.3", &["1.1.1.1", "1.1.1.2"])];
        let mut f = Node::new("1.1", NodeType::Feature, "F");
        f.children = vec![story];
        let mut p = Node::new("1", NodeType::Pillar, "P");
        p.children = vec![f];
        let mut plan = Plan::empty(1, "REQ-0001", "mujaz");
        plan.tree = vec![p];
        // 1.1.1.2 is still to come: 1.1.1.1's suite check goes to the reviewer, its own test stays.
        let mut first = plan.find("1.1.1.1").unwrap().clone();
        defer_suite_checks(&mut first, &plan, &["1.1.1.2".into(), "1.1.1.3".into()]);
        assert_eq!(first.acceptance[0].check.as_deref(), Some("python -m unittest tests.test_a"));
        assert!(first.acceptance[1].check.as_deref().unwrap().starts_with("review: "), "{:?}", first.acceptance);
        // The last brick comes after every other: its suite check runs.
        let mut last = plan.find("1.1.1.3").unwrap().clone();
        defer_suite_checks(&mut last, &plan, &["1.1.1.1".into(), "1.1.1.2".into()]);
        assert_eq!(last.acceptance[1].check.as_deref(), Some("python -m unittest discover -s tests"));
    }

    #[test]
    fn same_model_raises_review() {
        let mut g = Vec::new();
        let c = ReviewerChoice { model: "a:x".into(), same_model: true, reason: Some("one model".into()) };
        raise_for_same_model(&mut g, &c);
        assert_eq!((g.len(), g[0].source), (1, GateSource::SameModel));
        raise_for_same_model(&mut g, &c);
        assert_eq!(g.len(), 1);
        assert!(by_person("user:local") && !by_person("agent:banna") && !by_person("user:"));
    }

    #[test]
    fn a_change_and_its_move_are_saved_together() {
        let dir = tempfile::tempdir().unwrap();
        let host = Arc::new(crate::builder::guard_tests::Host::default());
        let mut run = Run { id: "RUN-0001".into(), mode: "waves".into(), ..Run::default() };
        run.bricks.push(BrickRun { brick: "1.1.1.1".into(), state: BrickState::Integrating, ..BrickRun::default() });
        RunStore::new(dir.path()).save(&mut run).unwrap();
        let exec =
            Exec::new(dir.path(), host.clone()).with_shared(Shared::new(run), Arc::new(crate::meter::Meter::new()));
        exec.move_brick_with("1.1.1.1", BrickState::Rework, Some("merge conflict".into()), |x| {
            x.rebase = Some(crate::run::Rebase { onto: "abc".into(), ..Default::default() });
            x.verified = false;
        })
        .unwrap();
        // What is on disk once the move is: the change came with it, in the same save.
        let saved = RunStore::new(dir.path()).load("RUN-0001").unwrap();
        let b = saved.brick("1.1.1.1").unwrap();
        assert_eq!((b.state, b.rebase.as_ref().map(|r| r.onto.as_str())), (BrickState::Rework, Some("abc")));
        assert_eq!(b.rework_input.as_deref(), Some("merge conflict"));
        let moved = host.emitted.lock().unwrap().iter().filter(|m| m["type"] == "brick_state").count();
        assert_eq!(moved, 1);
    }

    #[tokio::test]
    async fn an_agent_deciding_a_gate_is_refused_and_on_record() {
        let dir = tempfile::tempdir().unwrap();
        let host = Arc::new(crate::builder::guard_tests::Host::default());
        let exec = Exec::new(dir.path(), host.clone());
        for by in ["agent:banna", "agent:mudaqqiq", "", "user:"] {
            let d = Decide {
                brick: "1.1.1.1",
                gate: GateKind::Review,
                decision: "approve",
                comment: "",
                by,
                run: Some("RUN-0001"),
                req: None,
                minutes: None,
            };
            let e = exec.decide_gate(&d).await.unwrap_err();
            assert_eq!(e.code(), "not_allowed", "{by}: {e}");
        }
        let logs = host.logs.lock().unwrap();
        assert_eq!(logs.len(), 4);
        assert!(logs.iter().all(|e| e.kind == "gate.refused" && e.payload["decision"] == "approve"));
        assert_eq!(logs[0].payload["by"], "agent:banna");
    }
}
