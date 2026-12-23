//! The coordinator's loop (ADR 0025): one host process advances a waves run. Each turn it applies
//! the commands in the run's inbox, takes the attempts that ended and applies the failure policy,
//! meters the budget, merges verified bricks one at a time, dispatches what can start, and settles
//! the run's status. It leaves when nothing is in flight and nothing can move without a person
//! (the next command hosts the run again), or when the run ends.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use nasaq_banna::meter::Meter;
use nasaq_banna::run::{
    self, BrickKindRun, BrickRun, Escalated, Gate, GateKind, GateSource, GateStatus, HostInfo, Integrates, Integration,
    Pause, Rebase, RunSendBack, SentBack,
};
use nasaq_banna::{
    Approval, ApprovalRequest, BrickState, BuilderModel, Decide, Exec, ExecError, ExecHost, Merged, ReviewAnswer, Run,
    RunStatus, RunStore, Shared, by_person,
};
use nasaq_domain::NewEvent;
use nasaq_intake::state::ProjectState;
use nasaq_mimar::Node;
use nasaq_policy::{Mode, Policy};
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::budget::{self, Threshold};
use crate::live::{self, Claim, LiveLog};
use crate::policy::{self, Action, OnConflict};
use crate::queue::{self, Queue};
use crate::{CoordHost, MunassiqError, settings};

/// How often the loop looks around when nothing happens.
const TICK: Duration = Duration::from_millis(200);

/// How a run is hosted.
#[derive(Debug, Clone)]
pub struct HostOptions {
    /// `service`, `engine` or `terminal`.
    pub kind: String,
}

/// The pulse's host for a waves run: the application's, with every live message going to the
/// run's live log (engines attached to the run read it from there).
struct LiveHost {
    inner: Arc<dyn CoordHost>,
    log: Arc<LiveLog>,
}

impl ExecHost for LiveHost {
    fn snapshot<'a>(&'a self, root: &'a Path) -> BoxFuture<'a, Result<ProjectState, String>> {
        self.inner.snapshot(root)
    }
    fn connect<'a>(&'a self, binding: &'a str) -> BoxFuture<'a, Result<BuilderModel, String>> {
        self.inner.connect(binding)
    }
    fn review<'a>(
        &'a self,
        root: &'a Path,
        binding: &'a str,
        input: String,
    ) -> BoxFuture<'a, Result<ReviewAnswer, String>> {
        self.inner.review(root, binding, input)
    }
    fn models(&self, root: &Path) -> Vec<String> {
        self.inner.models(root)
    }
    fn policy(&self, root: &Path, mode: Mode) -> Result<Policy, String> {
        self.inner.policy(root, mode)
    }
    fn emit(&self, msg: Value) {
        self.log.emit(msg);
    }
    fn log(&self, root: &Path, ev: NewEvent) {
        self.inner.log(root, ev);
    }
    fn approve<'a>(
        &'a self,
        run: &'a str,
        brick: &'a str,
        id: &'a str,
        req: &'a ApprovalRequest,
    ) -> BoxFuture<'a, Approval> {
        self.inner.approve(run, brick, id, req)
    }
    fn broker(&self, root: &Path) -> Option<Arc<dyn nasaq_tools::Broker>> {
        self.inner.broker(root)
    }
    fn container_runtime<'a>(&'a self) -> BoxFuture<'a, Option<(String, Arc<dyn nasaq_tools::sandbox::Runtime>)>> {
        self.inner.container_runtime()
    }
    fn notify(&self, root: &Path, notice: &nasaq_banna::notice::Notice) -> String {
        self.inner.notify(root, notice)
    }
    fn sound(&self, root: &Path, name: &str) -> String {
        self.inner.sound(root, name)
    }
    fn connection(&self, id: &str) -> Option<std::collections::BTreeMap<String, String>> {
        self.inner.connection(id)
    }
}

/// Makes `log` send a `run_notice` (and an OS notification through `host`) after each message
/// that needs a person, recorded as `run.notice`, and play the sound each message calls for.
fn listen_for_notices(log: &LiveLog, host: Arc<dyn CoordHost>, root: PathBuf) {
    log.listen(Box::new(move |msg: &Value| nasaq_banna::notice::handle(host.as_ref(), &root, msg)));
}

/// Hosts waves run `id` of the project at `root` in this process until it waits for a person,
/// pauses with nothing in flight, or ends; returns the run then. `busy` when another live process
/// hosts it.
pub async fn host_run(
    root: &Path,
    host: Arc<dyn CoordHost>,
    id: &str,
    opts: &HostOptions,
) -> Result<Run, MunassiqError> {
    let store = RunStore::new(root);
    loop {
        let claim = live::claim(&store, id, &opts.kind)?;
        let run = store.load(id)?;
        if !run.waves_mode() {
            return Err(ExecError::Failed(format!(
                "{id} is a single run: `nasaq run {}` advances it",
                run.bricks.first().map_or("", |b| b.brick.as_str())
            ))
            .into());
        }
        let log = Arc::new(LiveLog::open(&store, id)?);
        listen_for_notices(&log, host.clone(), root.to_path_buf());
        let mut c = Coord::new(root, host.clone(), run, log)?;
        let out = c.run(claim).await?;
        // A command that came in as the host let go is applied by a new host.
        if live::pending(&store, id) && live::live_host(&store, id).is_none() {
            continue;
        }
        return Ok(out);
    }
}

struct Coord {
    root: PathBuf,
    id: String,
    host: Arc<dyn CoordHost>,
    exec: Exec,
    shared: Shared,
    meter: Arc<Meter>,
    log: Arc<LiveLog>,
    store: RunStore,
    queue: Queue,
    nodes: HashMap<String, Node>,
    plus: Option<nasaq_assign::MimarPlus>,
    /// Attempts handed to a lane, by brick.
    running: Vec<String>,
    stopping: bool,
    /// Provider outages in a row, across bricks.
    outages: u32,
    /// Messages already sent for the waves' status, the lanes and review capacity.
    last_waves: Vec<String>,
}

impl Coord {
    fn new(root: &Path, host: Arc<dyn CoordHost>, run: Run, log: Arc<LiveLog>) -> Result<Self, MunassiqError> {
        let id = run.id.clone();
        let shared = Shared::new(run);
        let meter = Arc::new(Meter::new());
        let live: Arc<dyn ExecHost> = Arc::new(LiveHost { inner: host.clone(), log: log.clone() });
        let exec = Exec::new(root, live).with_shared(shared.clone(), meter.clone());
        let plan = nasaq_mimar::PlanStore::new(root).live()?;
        let nodes: HashMap<String, Node> =
            plan.map(|p| p.bricks().into_iter().map(|n| (n.id.clone(), n.clone())).collect()).unwrap_or_default();
        let plus = nasaq_assign::AssignStore::new(root).current().ok().flatten();
        let queue = Queue::build(&shared.get(), &nodes);
        Ok(Self {
            root: root.to_path_buf(),
            id,
            host,
            exec,
            shared,
            meter,
            log,
            store: RunStore::new(root),
            queue,
            nodes,
            plus,
            running: Vec::new(),
            stopping: false,
            outages: 0,
            last_waves: Vec::new(),
        })
    }

    // ---- small helpers -------------------------------------------------------------------------

    fn run_now(&self) -> Run {
        self.shared.get()
    }

    /// Changes the run with `f` and saves it.
    fn change<R>(&self, f: impl FnOnce(&mut Run) -> R) -> Result<R, MunassiqError> {
        let out = self.shared.update(f);
        self.exec.save_shared()?;
        Ok(out)
    }

    fn emit(&self, mut msg: Value) {
        if msg.get("run").is_none_or(Value::is_null) {
            msg["run"] = json!(self.id);
        }
        self.log.emit(msg);
    }

    fn emit_run(&self, change: &str) {
        let r = self.run_now();
        self.log.emit(json!({ "type": "run", "run": r.view(), "change": change }));
    }

    fn event(&self, kind: &str, brick: Option<&str>, payload: Value) {
        let r = self.run_now();
        let mut p = payload;
        if let Some(o) = p.as_object_mut() {
            o.insert("run".into(), json!(self.id));
            if let Some(b) = brick {
                o.insert("brick".into(), json!(b));
            }
        }
        let mut ev = NewEvent::new(kind).request(r.snapshot.request.clone()).payload(p);
        if let Some(b) = brick {
            ev = ev.node(b.to_string());
        }
        self.host.log(&self.root, ev);
    }

    fn journal(&self, activity: &str, phase: &str, brick: Option<&str>, key: Option<&str>, detail: Value) {
        let _ = self.store.journal_keyed(&self.id, activity, phase, brick, key, detail);
        self.shared.update(|r| r.journal.records += 1);
    }

    fn node(&self, code: &str) -> Option<Node> {
        let r = self.run_now();
        r.brick(code).and_then(|b| b.contract.clone()).or_else(|| self.nodes.get(code).cloned())
    }

    fn set_host(&self, info: Option<HostInfo>) -> Result<(), MunassiqError> {
        self.change(|r| r.host = info)
    }

    // ---- the loop ------------------------------------------------------------------------------

    async fn run(&mut self, mut claim: Claim) -> Result<Run, MunassiqError> {
        let recovered = self.run_now().host.is_some();
        let fresh = self.store.read_journal(&self.id).iter().all(|r| r["activity"] != "host");
        let info = claim.info();
        self.set_host(Some(info.clone()))?;
        self.journal("host", "start", None, None, json!({ "kind": info.kind, "pid": info.pid }));
        self.meter.set_committed(self.run_now().cost_usd);
        if self.run_now().budget.as_ref().is_some_and(|b| b.state == "exhausted") {
            self.meter.exhaust(true);
        }
        if recovered {
            self.recover().await?;
        }
        if fresh {
            self.emit_run("started");
        } else if !recovered {
            self.emit_run("resumed");
        }
        self.turn_day()?;
        let mut tasks: JoinSet<(String, Result<(), ExecError>)> = JoinSet::new();
        let mut beat = Instant::now();
        loop {
            if beat.elapsed() >= Duration::from_secs(live::BEAT_SECS) {
                claim.beat();
                beat = Instant::now();
            }
            for (file, cmd) in live::waiting(&self.store, &self.id) {
                self.command(cmd).await;
                live::done(&file);
            }
            self.turn_day()?;
            while let Some(done) = tasks.try_join_next() {
                self.ended(done).await?;
            }
            self.meter_budget()?;
            self.integrate().await?;
            self.dispatch(&mut tasks)?;
            self.progress()?;
            if tasks.is_empty()
                && self.running.is_empty()
                && let Some(out) = self.settle()?
            {
                // A last look at the inbox while still the host.
                if live::pending(&self.store, &self.id) {
                    continue;
                }
                self.set_host(None)?;
                self.journal("host", "end", None, None, json!({ "status": out.status.name() }));
                let mut r = self.run_now();
                if r.status == RunStatus::Done && r.delivery.is_none() {
                    // G4, on the run as saved: the coordinator's shared copy is let go of here.
                    let live: Arc<dyn ExecHost> =
                        Arc::new(LiveHost { inner: self.host.clone(), log: self.log.clone() });
                    r = Exec::new(&self.root, live).open_delivery(r).await?;
                }
                drop(claim);
                return Ok(r);
            }
            if tasks.is_empty() {
                tokio::time::sleep(TICK).await;
            } else {
                tokio::select! {
                    Some(done) = tasks.join_next() => self.ended(done).await?,
                    _ = tokio::time::sleep(TICK) => {}
                }
            }
        }
    }

    // ---- recovery ------------------------------------------------------------------------------

    /// After a host died: attempts cut off start again (not counted), merges are checked in Git.
    async fn recover(&mut self) -> Result<(), MunassiqError> {
        let records = self.store.read_journal(&self.id);
        let open = crate::journal::open_steps(&records);
        let r = self.run_now();
        let git = nasaq_banna::git::Git::new(&self.root);
        let tip = git.rev(&r.snapshot.branch).await.unwrap_or_default();
        let mut interrupted = Vec::new();
        let mut confirmed = Vec::new();
        // An attempt that ended with a failure the host died before deciding (its move to a
        // fallback model, say): decided below, so the move and its `run_failure` aren't lost.
        let undecided: Vec<String> = r
            .bricks
            .iter()
            .filter(|b| {
                b.state == BrickState::Rework && b.failures.iter().any(|f| f.attempt == b.attempt && f.action.is_none())
            })
            .map(|b| b.brick.clone())
            .collect();
        for b in &r.bricks {
            match b.state {
                BrickState::Dispatched | BrickState::Building | BrickState::Verifying => {
                    let from = b.state.name();
                    self.exec.update_brick(&b.brick, |x| {
                        x.failures.push(run::Failure {
                            attempt: x.attempt,
                            kind: "interrupted".into(),
                            model: x.builder.model.clone(),
                            error: "the host stopped during the attempt".into(),
                            action: Some("again".into()),
                            unix: run::now(),
                        });
                        x.max_attempts += 1;
                        x.lane = None;
                    })?;
                    self.exec.move_brick(
                        &b.brick,
                        BrickState::Rework,
                        Some("the attempt was interrupted: it starts again from its last checkpoint".into()),
                    )?;
                    interrupted
                        .push(json!({ "brick": b.brick, "state": from, "attempt": b.attempt, "action": "again" }));
                }
                BrickState::Integrating if b.integration.as_ref().is_none_or(|i| i.by.is_none()) => {
                    let merged = match &b.head {
                        Some(h) => git.is_ancestor(h, &tip).await,
                        None => false,
                    };
                    if merged {
                        confirmed.push(b.brick.clone());
                    }
                    interrupted.push(json!({ "brick": b.brick, "state": "integrating", "attempt": b.attempt,
                                             "action": if merged { "merged" } else { "integrate" } }));
                }
                _ => {}
            }
        }
        for o in open.iter().filter(|o| o.activity == "merge") {
            if let Some(b) = &o.brick
                && !confirmed.contains(b)
                && r.brick(b).is_some_and(|x| x.state == BrickState::Done)
            {
                confirmed.push(b.clone());
            }
        }
        let records_n = records.len() as u64;
        self.change(|r| {
            for l in &mut r.lanes {
                l.brick = None;
                l.since_unix = None;
            }
            r.journal.records = records_n;
            r.journal.recoveries += 1;
            if r.status == RunStatus::Waiting {
                r.status = RunStatus::Running;
            }
        })?;
        let host = self.run_now().host;
        self.journal(
            "recover",
            "end",
            None,
            None,
            json!({ "ok": true, "interrupted": interrupted, "merges_confirmed": confirmed }),
        );
        self.emit(json!({ "type": "run_recovered", "host": host, "interrupted": interrupted,
                          "merges_confirmed": confirmed, "journal_records": records_n }));
        self.event("run.recovered", None, json!({ "host": host, "interrupted": interrupted }));
        self.emit_run("recovered");
        for code in undecided {
            self.after_failure(&code).await?;
        }
        Ok(())
    }

    // ---- attempts --------------------------------------------------------------------------------

    fn dispatch(&mut self, tasks: &mut JoinSet<(String, Result<(), ExecError>)>) -> Result<(), MunassiqError> {
        let r = self.run_now();
        if self.stopping || r.pause.is_some() || !matches!(r.status, RunStatus::Running | RunStatus::Waiting) {
            self.set_held(&r, Vec::new())?;
            return Ok(());
        }
        // A brick that needs a person's go-ahead asks for it as soon as it could start.
        let ask = queue::start_gates(&r, &self.queue);
        for code in &ask {
            self.exec.open_brick_gate(code, GateKind::ApproveBefore)?;
        }
        let r = if ask.is_empty() { r } else { self.run_now() };
        let free: Vec<u32> = r.lanes.iter().filter(|l| l.brick.is_none()).map(|l| l.lane).collect();
        let budget = r.budget.clone().unwrap_or_default();
        let lim = queue::Limits {
            free_lanes: free.len() as u32,
            minutes_per_day: r.review.as_ref().map_or(settings::MINUTES_PER_DAY, |v| v.minutes_per_day),
            reviewed_today: nasaq_banna::reviews::reviewed_today(&self.root),
            only: budget.cheap_only.then(|| budget.cheap_bricks.clone()),
            merging: None,
            running: self.running.clone(),
        };
        let (go, held) = queue::next(&r, &self.queue, &lim);
        self.set_held(&r, held)?;
        if go.is_empty() {
            return Ok(());
        }
        let now = run::now();
        if r.cycle.as_ref().is_some_and(|c| c.state == "next_day") {
            // A person's decision freed review time today: the run works again.
            self.change(|r| {
                if let Some(c) = r.cycle.as_mut() {
                    c.state = "active".into();
                    c.resume_unix = None;
                    c.held.clear();
                    c.since_unix = now;
                }
            })?;
        }
        let pairs: Vec<(String, u32)> = go.into_iter().zip(free).collect();
        self.change(|r| {
            for (code, lane) in &pairs {
                if let Some(l) = r.lanes.iter_mut().find(|l| l.lane == *lane) {
                    l.brick = Some(code.clone());
                    l.since_unix = Some(now);
                }
                if let Some(b) = r.brick_mut(code) {
                    b.lane = Some(*lane);
                }
                if r.status == RunStatus::Waiting {
                    r.status = RunStatus::Running;
                }
            }
        })?;
        for (code, lane) in pairs {
            let key = format!("dispatch:{code}:{}", r.brick(&code).map_or(0, |b| b.attempt) + 1);
            self.journal("dispatch", "end", Some(&code), Some(&key), json!({ "ok": true, "lane": lane }));
            self.running.push(code.clone());
            let exec = self.exec.clone();
            tasks.spawn(async move {
                let res = exec.attempt_brick(&code).await;
                (code, res)
            });
        }
        self.emit_lanes();
        Ok(())
    }

    fn emit_lanes(&self) {
        let r = self.run_now();
        self.emit(json!({ "type": "run_lanes", "max_parallel": r.max_parallel, "lanes": r.lanes }));
    }

    fn set_held(&self, r: &Run, held: Vec<String>) -> Result<(), MunassiqError> {
        let reviewed = nasaq_banna::reviews::reviewed_today(&self.root);
        let waiting = queue::pending_review(r, &self.queue);
        let same = r
            .review
            .as_ref()
            .is_some_and(|v| v.held == held && v.reviewed_today_min == reviewed && v.waiting_min == waiting);
        if !same {
            self.change(|r| {
                let v = r.review.get_or_insert_with(Default::default);
                v.held = held;
                v.reviewed_today_min = reviewed;
                v.waiting_min = waiting;
            })?;
        }
        Ok(())
    }

    /// An attempt ended: its lane is freed and the failure policy applies.
    async fn ended(
        &mut self,
        done: Result<(String, Result<(), ExecError>), tokio::task::JoinError>,
    ) -> Result<(), MunassiqError> {
        let (code, res) = match done {
            Ok(x) => x,
            Err(e) => {
                // A panicked attempt: its brick is found by elimination.
                let r = self.run_now();
                let code = self.running.iter().find(|c| r.brick(c).is_some_and(|b| queue::in_flight(b.state))).cloned();
                let Some(code) = code else { return Ok(()) };
                (code, Err(ExecError::Failed(format!("the attempt failed: {e}"))))
            }
        };
        self.running.retain(|c| c != &code);
        self.change(|r| {
            for l in r.lanes.iter_mut().filter(|l| l.brick.as_deref() == Some(code.as_str())) {
                l.brick = None;
                l.since_unix = None;
            }
            if let Some(b) = r.brick_mut(&code) {
                b.lane = None;
            }
        })?;
        self.emit_lanes();
        self.meter.set_committed(self.run_now().cost_usd);
        if let Err(e) = res {
            let r = self.run_now();
            if r.brick(&code).is_some_and(|b| !b.state.terminal()) {
                self.exec.move_brick(&code, BrickState::Blocked, Some(format!("the attempt failed: {e}")))?;
            }
            return Ok(());
        }
        let r = self.run_now();
        let Some(b) = r.brick(&code).cloned() else { return Ok(()) };
        let last_provider =
            b.failures.last().is_some_and(|f| f.attempt == b.attempt && f.kind == "provider" && f.action.is_none());
        if last_provider {
            self.outages += 1;
        } else if b.verified {
            self.outages = 0;
        }
        match b.state {
            BrickState::Integrating => {
                self.change(|r| {
                    if let Some(x) = r.brick_mut(&code) {
                        x.integration = Some(Integration {
                            status: "queued".into(),
                            unix: run::now(),
                            ..x.integration.clone().unwrap_or_default()
                        });
                    }
                })?;
                self.emit(json!({ "type": "run_integration", "brick": code, "step": "queued", "into": r.snapshot.branch, "by": "code" }));
                self.event("brick.integrating", Some(&code), json!({}));
            }
            BrickState::Rework | BrickState::Blocked => self.after_failure(&code).await?,
            _ => {}
        }
        if self.outages >= policy::OUTAGES_TO_PAUSE && self.run_now().pause.is_none() {
            self.outages = 0;
            self.pause(
                "provider",
                "code",
                "three provider outages in a row: check the providers, then resume",
                vec!["resume".into(), "stop".into()],
            )?;
        }
        Ok(())
    }

    /// The models a brick may move to.
    fn models_for(&self, code: &str) -> policy::Models {
        let Some(a) = self.plus.as_ref().and_then(|m| m.assignments.get(code.trim_end_matches("-int"))) else {
            return policy::Models::default();
        };
        let resolve = |s: &str| -> Option<String> {
            match s.strip_prefix("route:") {
                Some(r) => self.host.route_model(&self.root, r),
                None if s.contains(':') => Some(s.to_string()),
                None => self.host.route_model(&self.root, s),
            }
        };
        let fallback = a.model.fallback.iter().filter_map(|f| resolve(f)).collect();
        let to = a.model.escalate.to.trim();
        let escalate_to = if to.is_empty() {
            None
        } else {
            let route = to.strip_prefix("route:").unwrap_or(to).to_string();
            resolve(to).map(|m| (route, m))
        };
        policy::Models {
            fallback,
            escalate_after: Some(a.model.escalate.after_failures).filter(|n| *n > 0),
            escalate_to,
        }
    }

    async fn after_failure(&mut self, code: &str) -> Result<(), MunassiqError> {
        let r = self.run_now();
        let Some(mut b) = r.brick(code).cloned() else { return Ok(()) };
        if b.state == BrickState::Blocked {
            // Blocked by the pulse itself (a stop, a finding a person must see): nothing to decide.
            return Ok(());
        }
        // A rework with no failure recorded (no changes, say) counts as a verification failure.
        if !b.failures.iter().any(|f| f.attempt == b.attempt && f.action.is_none()) {
            let why = b.reason.clone().unwrap_or_default();
            b = self
                .exec
                .update_brick(code, |x| {
                    x.failures.push(run::Failure {
                        attempt: x.attempt,
                        kind: "verification".into(),
                        model: x.builder.model.clone(),
                        error: why.chars().take(600).collect(),
                        action: None,
                        unix: run::now(),
                    });
                })?
                .brick(code)
                .cloned()
                .unwrap_or(b);
        }
        let kind = b.failures.last().map(|f| f.kind.clone()).unwrap_or_default();
        let models = self.models_for(code);
        let mut action = policy::after_failure(&b, &models);
        // Judgement calls (a coordinator model on larger plans; else code's default stands).
        match &action {
            Action::Escalate(..) if kind != "provider" => {
                let c = self.judge(Some(code), "escalate", &["escalate", "again"], "escalate", &b).await;
                if c == "again" {
                    action = Action::Again;
                }
            }
            Action::SendBack(_) => {
                let c = self.judge(Some(code), "send_back", &["send_back", "again"], "send_back", &b).await;
                if c == "again" {
                    self.exec.update_brick(code, |x| x.max_attempts += 1)?;
                    action = Action::Again;
                }
            }
            _ => {}
        }
        let from = b.builder.model.clone();
        let to = match &action {
            Action::Fallback(m) | Action::Escalate(_, m) => m.clone(),
            _ => from.clone(),
        };
        // Told before it is saved: a host that dies in between finds the failure undecided and
        // decides it again on recovery, so a front end may see it twice but never misses it.
        let error = b.failures.last().map(|f| f.error.clone()).unwrap_or_default();
        self.emit(
            json!({ "type": "run_failure", "brick": code, "attempt": b.attempt, "unix": run::now(), "kind": kind, "action": action.name(),
                          "from_model": from, "to_model": to, "error": error }),
        );
        self.journal(
            "failure",
            "end",
            Some(code),
            None,
            json!({ "ok": true, "kind": kind, "action": action.name(), "to_model": to }),
        );
        let name = action.name().to_string();
        let escalated = match &action {
            Action::Escalate(route, m) => Some(Escalated {
                from_route: b.builder.route.clone(),
                to_route: route.clone(),
                model: m.clone(),
                after_failures: b
                    .failures
                    .iter()
                    .filter(|f| f.model == from && matches!(f.kind.as_str(), "verification" | "limit" | "provider"))
                    .count() as u32,
            }),
            _ => None,
        };
        // The decision and the model it moves to, in one save.
        self.exec.update_brick(code, |x| {
            if let Some(f) = x.failures.iter_mut().rev().find(|f| f.action.is_none()) {
                f.action = Some(name.clone());
            }
            if matches!(action, Action::Fallback(_) | Action::Escalate(..)) {
                x.builder.model = to.clone();
            }
            if let Some(e) = &escalated {
                x.builder.route = Some(e.to_route.clone());
                x.escalated = Some(e.clone());
            }
        })?;
        match &action {
            Action::Retry | Action::Again | Action::Wait => {}
            Action::Fallback(_) => {
                self.event("brick.fallback", Some(code), json!({ "from": from, "to": to }));
            }
            Action::Escalate(route, _) => {
                self.event("brick.escalated", Some(code), json!({ "from_route": b.builder.route, "to_route": route }));
            }
            Action::Blocked(why) | Action::SendBack(why) => {
                self.exec.move_brick(code, BrickState::Blocked, Some(why.clone()))?;
            }
        }
        if let Action::SendBack(why) = action {
            self.send_back(code, &why).await?;
        }
        Ok(())
    }

    /// Sends blocked brick `code` back to the planner: a plan revision as an open proposal.
    async fn send_back(&mut self, code: &str, why: &str) -> Result<(), MunassiqError> {
        let r = self.run_now();
        let Some(b) = r.brick(code).cloned() else { return Ok(()) };
        let reasons: Vec<String> = b
            .failures
            .iter()
            .filter(|f| f.kind == "verification")
            .map(|f| format!("- attempt {}: {}", f.attempt, f.error.lines().take(6).collect::<Vec<_>>().join(" ")))
            .collect();
        let instruction = format!(
            "Brick {code} ({}) failed verification in every attempt of run {} ({why}). The reasons:\n{}\n\
             Revise the plan so the work can pass: fix the brick's contract (acceptance, touches, depends_on), \
             split it, or add a brick before it. Follow the delta rules: done and frozen bricks are not changed.",
            b.title,
            self.id,
            reasons.join("\n")
        );
        let key = format!("send_back:{code}:{}", b.attempt);
        self.journal("send_back", "start", Some(code), Some(&key), json!({}));
        let res = self.host.propose_plan(&self.root, instruction.clone(), vec![code.to_string()]).await;
        let (proposal, error, cost) = match res {
            Ok(p) => (Some(p.id), None, p.cost_usd),
            Err(e) => (None, Some(e), None),
        };
        // A30: the planner's call is the run's spend too.
        self.change(|r| {
            r.planner.calls += 1;
            match cost {
                Some(c) => r.planner.cost_usd += c,
                None => r.planner.unpriced = true,
            }
            r.total_cost();
        })?;
        self.meter.set_committed(self.run_now().cost_usd);
        let now = run::now();
        let p2 = proposal.clone();
        self.exec.update_brick(code, |x| x.sent_back = Some(SentBack { proposal: p2, unix: now }))?;
        let p3 = proposal.clone();
        let code_s = code.to_string();
        self.change(|r| r.send_backs.push(RunSendBack { brick: code_s, proposal: p3, unix: now }))?;
        self.journal(
            "send_back",
            "end",
            Some(code),
            Some(&key),
            json!({ "ok": proposal.is_some(), "proposal": proposal }),
        );
        let plan_rev = nasaq_mimar::PlanStore::new(&self.root).live().ok().flatten().map(|p| p.meta.rev);
        let mut m = json!({ "type": "run_send_back", "brick": code, "proposal": proposal, "instruction": instruction,
                            "plan_rev": plan_rev, "gate": "G1", "cost_usd": cost });
        if let Some(e) = &error {
            m["error"] = json!(nasaq_mudaqqiq::secrets::redact(e));
        }
        self.emit(m);
        self.event("brick.sent_back", Some(code), json!({ "proposal": proposal }));
        Ok(())
    }

    /// A judgement call: the coordinator model picks among `options`, or code's `default` stands.
    async fn judge(
        &mut self,
        brick: Option<&str>,
        question: &str,
        options: &[&str],
        default: &str,
        b: &BrickRun,
    ) -> String {
        let r = self.run_now();
        let model = r.coordinator.model.clone();
        let (mut choice, mut by, mut used, mut reason, mut cost) = (
            default.to_string(),
            "code",
            None::<String>,
            "code's rule (no coordinator model for this plan)".to_string(),
            0.0,
        );
        if let Some(m) = model {
            let failures: Vec<Value> = b.failures.iter().rev().take(4).map(|f| json!({ "attempt": f.attempt, "kind": f.kind, "model": f.model, "error": f.error.chars().take(300).collect::<String>() })).collect();
            let input = json!({
                "question": question, "options": options, "default": default,
                "brick": { "code": b.brick, "title": b.title, "attempt": b.attempt, "max_attempts": b.max_attempts,
                           "model": b.builder.model, "route": b.builder.route, "failures": failures,
                           "conflict_files": b.integration.as_ref().map(|i| i.files.clone()).unwrap_or_default() },
                "run": { "bricks": r.bricks.len(), "done": r.bricks.iter().filter(|x| x.state == BrickState::Done).count(),
                         "budget": r.budget.as_ref().map(|x| json!({ "cap_usd": x.cap_usd, "spent_usd": x.spent_usd })) },
            });
            match self.host.judge(&self.root, &m, input.to_string()).await {
                Ok(a) => {
                    cost = a.cost_usd.unwrap_or(0.0);
                    used = Some(a.model.clone());
                    match a.output["choice"].as_str().filter(|c| options.contains(c)) {
                        Some(c) => {
                            choice = c.to_string();
                            by = "coordinator";
                            reason = a.output["reason"].as_str().unwrap_or("").chars().take(400).collect();
                        }
                        None => reason = "the coordinator's answer wasn't one of the options: code's rule".into(),
                    }
                }
                Err(e) => {
                    reason =
                        format!("the coordinator model failed ({}): code's rule", nasaq_mudaqqiq::secrets::redact(&e))
                }
            }
            let _ = self.change(|r| {
                r.coordinator.calls += 1;
                r.coordinator.cost_usd += cost;
            });
        }
        self.emit(
            json!({ "type": "run_decision", "brick": brick, "question": question, "options": options, "choice": choice,
                          "by": by, "model": used, "reason": reason, "cost_usd": cost }),
        );
        self.event("coordinator.decision", brick, json!({ "question": question, "choice": choice, "model": used }));
        self.journal(
            "decision",
            "end",
            brick,
            None,
            json!({ "ok": true, "question": question, "choice": choice, "by": by }),
        );
        choice
    }

    // ---- integration -----------------------------------------------------------------------------

    async fn integrate(&mut self) -> Result<(), MunassiqError> {
        loop {
            let r = self.run_now();
            let next = self.queue.items.iter().map(|i| i.code.clone()).find(|c| {
                r.brick(c).is_some_and(|b| {
                    b.state == BrickState::Integrating && b.integration.as_ref().is_none_or(|i| i.by.is_none())
                })
            });
            let Some(code) = next else { return Ok(()) };
            let into = r.snapshot.branch.clone();
            self.change(|r| {
                r.integration.merging = Some(code.clone());
                if let Some(b) = r.brick_mut(&code) {
                    b.integration = Some(Integration {
                        status: "merging".into(),
                        unix: run::now(),
                        ..b.integration.clone().unwrap_or_default()
                    });
                }
            })?;
            self.emit(
                json!({ "type": "run_integration", "brick": code, "step": "merging", "into": into, "by": "code" }),
            );
            let res = self.exec.merge_brick(&code).await;
            self.change(|r| r.integration.merging = None)?;
            let already = matches!(res, Ok(Merged::Already(_)));
            match res {
                Ok(Merged::Now(sha)) | Ok(Merged::Already(sha)) => {
                    self.change(|r| r.integration.merged += 1)?;
                    self.emit(json!({ "type": "run_integration", "brick": code, "step": if already { "already_merged" } else { "merged" },
                                      "into": into, "merge": sha, "by": "code" }));
                    self.outages = 0;
                    // An integration brick merged: the brick it integrates is done with it.
                    let orig = self.run_now().brick(&code).and_then(|b| b.integrates.clone());
                    if let Some(i) = orig {
                        let sha2 = sha.clone();
                        self.exec.update_brick(&i.brick, |x| {
                            x.merge = Some(sha2);
                            if let Some(g) = x.integration.as_mut() {
                                g.status = "merged".into();
                            }
                        })?;
                        self.exec.settle_merged(&i.brick)?;
                        self.emit(json!({ "type": "run_integration", "brick": i.brick, "step": "merged", "into": into, "merge": sha,
                                          "integration_brick": code, "by": "code" }));
                    }
                }
                Ok(Merged::Conflict(files)) => self.conflict(&code, files).await?,
                Err(e) => {
                    self.exec.move_brick(
                        &code,
                        BrickState::Blocked,
                        Some(format!("the merge into {into} failed: {e}")),
                    )?;
                }
            }
        }
    }

    async fn conflict(&mut self, code: &str, files: Vec<String>) -> Result<(), MunassiqError> {
        let r = self.run_now();
        let Some(b) = r.brick(code).cloned() else { return Ok(()) };
        let into = r.snapshot.branch.clone();
        let before = b.integration.as_ref().map_or(0, |i| i.conflicts);
        let touches = self.queue.get(code).map(|i| i.touches.clone()).unwrap_or_default();
        let mut choice = policy::on_conflict(before, &files, &touches);
        let is_int = b.kind == BrickKindRun::Integration;
        // The conflict is recorded together with what is done about it, so a crash in between
        // leaves the brick `integrating` as it was and the merge is simply tried again.
        let mark = Integration {
            status: "conflict".into(),
            files: files.clone(),
            conflicts: before + 1,
            by: None,
            unix: run::now(),
        };
        if is_int && before > 0 {
            // An integration brick that still conflicts: a person resolves it.
            let why = format!("the integration brick still conflicts in {}: a person resolves it", files.join(", "));
            self.emit(json!({ "type": "run_integration", "brick": code, "step": "conflict", "into": into, "files": files, "by": "code", "reason": why }));
            let m = mark.clone();
            self.exec.update_brick(code, |x| x.integration = Some(m))?;
            self.change(|r| r.integration.conflicts += 1)?;
            self.exec.move_brick(code, BrickState::Blocked, Some(why))?;
            return Ok(());
        }
        if is_int {
            choice = OnConflict::Rebase;
        } else if choice == OnConflict::Rebase {
            let b2 = self.run_now().brick(code).cloned().unwrap_or(b.clone());
            let c = self.judge(Some(code), "conflict", &["rebase", "integration_brick"], "rebase", &b2).await;
            if c == "integration_brick" {
                choice = OnConflict::IntegrationBrick;
            }
        }
        self.event("brick.conflict", Some(code), json!({ "files": files, "action": choice.name() }));
        let tip = nasaq_banna::git::Git::new(&self.root).rev(&into).await?;
        let rebase = Rebase {
            from_base: b.base.clone().unwrap_or_default(),
            from_head: b.head.clone().unwrap_or_default(),
            onto: tip,
            files: files.clone(),
        };
        let key = format!("conflict:{code}:{}", before + 1);
        if choice == OnConflict::Rebase {
            // Sent before the step is journaled as done: a host killed after this replays the
            // step and sends them again (a front end drops the repeat), never loses them.
            self.emit(
                json!({ "type": "run_integration", "brick": code, "step": "conflict", "into": into, "files": files,
                              "by": "code", "reason": "first conflict: rebase and resolve" }),
            );
            self.emit(json!({ "type": "run_integration", "brick": code, "step": "rebase", "into": into, "files": files, "by": "code" }));
        }
        self.journal(
            "conflict",
            "end",
            Some(code),
            Some(&key),
            json!({ "ok": true, "files": files, "action": choice.name() }),
        );
        match choice {
            OnConflict::Rebase => {
                let why = format!("merge conflict in {}: rebase onto the run branch and resolve", files.join(", "));
                let why2 = why.clone();
                let m = mark.clone();
                // The mark, the rebase and the move to rework are one save: a host killed in
                // between used to leave the conflict counted but the brick not reworked, so the
                // retried merge conflicted "again" and made an integration brick.
                self.exec.move_brick_with(code, BrickState::Rework, Some(why), |x| {
                    x.integration = Some(m);
                    x.rebase = Some(rebase);
                    x.verified = false;
                    x.max_attempts += 1;
                    x.rework_input = Some(format!(
                        "Your brick was verified, but it doesn't merge into the run branch: {why2}. Other bricks merged first."
                    ));
                    // Reviewed again after the rebase.
                    if let Some(g) = x.gate_mut(GateKind::Review)
                        && g.status == GateStatus::Approved
                    {
                        g.status = GateStatus::Pending;
                    }
                })?;
                self.change(|r| r.integration.conflicts += 1)?;
            }
            OnConflict::IntegrationBrick => {
                let Some(orig) = self.node(code) else {
                    self.exec.move_brick(
                        code,
                        BrickState::Blocked,
                        Some("its contract isn't in the plan any more".into()),
                    )?;
                    return Ok(());
                };
                let r = self.run_now();
                let merged: Vec<Node> = r
                    .bricks
                    .iter()
                    .filter(|x| x.state == BrickState::Done && x.brick != code)
                    .filter_map(|x| self.node(&x.brick))
                    .filter(|n| files.iter().any(|f| n.touches.iter().any(|t| nasaq_mimar::validate::overlaps(f, t))))
                    .collect();
                let refs: Vec<&Node> = merged.iter().collect();
                let node = policy::integration_node(&orig, &files, &refs);
                let int_code = node.id.clone();
                let s = nasaq_banna::settings::load(&self.root);
                let brick = BrickRun {
                    brick: int_code.clone(),
                    title: node.title.clone(),
                    state: BrickState::Ready,
                    max_attempts: s.max_attempts,
                    branch: format!("{into}-{int_code}"),
                    builder: b.builder.clone(),
                    verifier: b.verifier.clone(),
                    gates: vec![Gate {
                        gate: GateKind::Review,
                        status: GateStatus::Pending,
                        source: GateSource::Plan,
                        reason: Some("an integration brick is always reviewed by a person".into()),
                        opened_unix: None,
                        decisions: Vec::new(),
                    }],
                    limits: b.limits.clone(),
                    evidence: nasaq_mudaqqiq::evidence::rel(&int_code),
                    wave: b.wave.clone(),
                    kind: BrickKindRun::Integration,
                    integrates: Some(Integrates { brick: code.to_string(), files: files.clone() }),
                    rebase: Some(rebase),
                    contract: Some(node.clone()),
                    ..BrickRun::default()
                };
                let ic = int_code.clone();
                self.change(|r| {
                    if r.brick(&ic).is_none() {
                        r.bricks.push(brick);
                    }
                    r.integration.conflicts += 1;
                    if let Some(x) = r.brick_mut(code) {
                        x.integration = Some(Integration { by: Some(ic.clone()), ..mark });
                    }
                })?;
                self.nodes.insert(int_code.clone(), node);
                self.queue = Queue::build(&self.run_now(), &self.nodes);
                self.emit(json!({ "type": "run_integration", "brick": code, "step": "conflict", "into": into, "files": files,
                                  "by": "code", "reason": if before > 0 { "it conflicts again" } else { "the conflict is outside its touch set" } }));
                self.emit(json!({ "type": "run_integration", "brick": code, "step": "integration_brick", "into": into, "files": files,
                                  "integration_brick": int_code, "by": "code" }));
            }
        }
        Ok(())
    }

    // ---- budget, pause, status -----------------------------------------------------------------

    fn meter_budget(&mut self) -> Result<(), MunassiqError> {
        let committed = self.run_now().cost_usd;
        self.meter.set_committed(committed);
        let live = self.meter.live();
        let spent = committed + live;
        let mut b = self.run_now().budget.unwrap_or_default();
        let before = (b.spent_usd, b.live_usd);
        let crossed = budget::meter(&mut b, spent, live);
        let changed =
            crossed.is_some() || (before.0 - b.spent_usd).abs() > 1e-9 || (before.1 - b.live_usd).abs() > 0.0005;
        if !changed {
            return Ok(());
        }
        let b2 = b.clone();
        if crossed.is_some() {
            self.change(|r| r.budget = Some(b2))?;
        } else {
            self.shared.update(|r| r.budget = Some(b2));
        }
        let Some(t) = crossed else { return Ok(()) };
        if t == Threshold::Stop {
            self.meter.exhaust(true);
        }
        let cap = b.cap_usd.unwrap_or(0.0);
        let note = match t {
            Threshold::Pause => {
                format!("{:.0} % of the ${cap:.2} cap is spent (${spent:.2}): no new brick starts", b.pause_at * 100.0)
            }
            Threshold::Stop => {
                format!("the ${cap:.2} cap is spent (${spent:.2}): builders stop after their current step")
            }
        };
        self.emit(
            json!({ "type": "run_budget", "budget": b, "threshold": t.name(), "options": t.options(), "by": "code" }),
        );
        self.journal(
            "budget",
            "end",
            None,
            None,
            json!({ "ok": true, "threshold": t.name(), "spent_usd": spent, "cap_usd": cap }),
        );
        self.event("run.budget", None, json!({ "threshold": t.name(), "spent_usd": spent, "cap_usd": cap }));
        // A person's own pause stays; the budget's replaces an earlier budget pause.
        let keep = self.run_now().pause.as_ref().is_some_and(|p| p.reason == "person");
        if !keep {
            self.pause(t.reason(), "code", &note, t.options())?;
        }
        Ok(())
    }

    fn pause(&self, reason: &str, by: &str, note: &str, options: Vec<String>) -> Result<(), MunassiqError> {
        let p = Pause { reason: reason.into(), by: by.into(), note: note.into(), options, unix: run::now() };
        self.change(|r| {
            r.pause = Some(p);
            if !matches!(r.status, RunStatus::Stopped) {
                r.status = RunStatus::Paused;
            }
        })?;
        self.journal("pause", "end", None, None, json!({ "ok": true, "reason": reason, "by": by }));
        self.event("run.paused", None, json!({ "reason": reason, "by": by }));
        self.emit_run("paused");
        Ok(())
    }

    fn unpause(&self, by: &str) -> Result<(), MunassiqError> {
        self.change(|r| {
            r.pause = None;
            r.status = RunStatus::Running;
            r.finished_unix = None;
        })?;
        self.journal("resume", "end", None, None, json!({ "ok": true, "by": by }));
        self.event("run.resumed", None, json!({ "by": by }));
        self.emit_run("resumed");
        Ok(())
    }

    /// Waves' status changes.
    fn progress(&mut self) -> Result<(), MunassiqError> {
        let r = self.run_now();
        let mut changed = Vec::new();
        let statuses: Vec<String> = r
            .waves
            .iter()
            .map(|w| {
                let bricks: Vec<&BrickRun> = w.bricks.iter().filter_map(|c| r.brick(c)).collect();
                if !bricks.is_empty() && bricks.iter().all(|b| b.state.terminal()) {
                    "done".to_string()
                } else if bricks.iter().any(|b| b.state != BrickState::Ready || b.attempt > 0) {
                    "active".to_string()
                } else {
                    "pending".to_string()
                }
            })
            .collect();
        for (i, s) in statuses.iter().enumerate() {
            if r.waves[i].status != *s {
                changed.push(i);
            }
        }
        if changed.is_empty() {
            return Ok(());
        }
        let st = statuses.clone();
        self.change(|r| {
            for (w, s) in r.waves.iter_mut().zip(st) {
                w.status = s;
            }
        })?;
        let r = self.run_now();
        for i in changed {
            self.emit(json!({ "type": "run_wave", "wave": r.waves[i] }));
        }
        self.last_waves = statuses;
        Ok(())
    }

    /// With nothing in flight: the run's status when nothing can move now (the host then leaves),
    /// or `None` when something can.
    fn settle(&mut self) -> Result<Option<Run>, MunassiqError> {
        let r = self.run_now();
        if self.stopping {
            return self.finish(RunStatus::Stopped).map(Some);
        }
        if r.bricks.iter().all(|b| b.state.terminal()) {
            let status = if r.bricks.iter().any(|b| b.state == BrickState::Blocked) {
                RunStatus::Blocked
            } else {
                RunStatus::Done
            };
            return self.finish(status).map(Some);
        }
        if r.bricks
            .iter()
            .any(|b| b.state == BrickState::Integrating && b.integration.as_ref().is_none_or(|i| i.by.is_none()))
        {
            return Ok(None);
        }
        if r.pause.is_some()
            || matches!(r.status, RunStatus::Stopped | RunStatus::Done | RunStatus::Failed | RunStatus::Blocked)
        {
            return Ok(Some(r));
        }
        // Can anything start?
        let lim = queue::Limits {
            free_lanes: r.max_parallel.max(1),
            minutes_per_day: r.review.as_ref().map_or(settings::MINUTES_PER_DAY, |v| v.minutes_per_day),
            reviewed_today: nasaq_banna::reviews::reviewed_today(&self.root),
            only: r.budget.as_ref().filter(|b| b.cheap_only).map(|b| b.cheap_bricks.clone()),
            merging: None,
            running: Vec::new(),
        };
        let (go, held) = queue::next(&r, &self.queue, &lim);
        if !go.is_empty() {
            return Ok(None);
        }
        let waits =
            r.bricks.iter().any(|b| b.awaiting().is_some() || b.state == BrickState::InReview) || !held.is_empty();
        if waits {
            if r.status != RunStatus::Waiting {
                self.change(|r| r.status = RunStatus::Waiting)?;
                self.emit_run("waiting");
            }
            if !held.is_empty() {
                self.wait_for_next_day(held)?;
            }
            return Ok(Some(self.run_now()));
        }
        // Nothing waits for a person and nothing can start: what is left is stuck behind a
        // blocked or skipped brick, or has no attempt left.
        let stuck: Vec<String> = r.bricks.iter().filter(|b| !b.state.terminal()).map(|b| b.brick.clone()).collect();
        for c in &stuck {
            let why = "it can't start: a brick it depends on is blocked or skipped".to_string();
            if r.brick(c).is_some_and(|b| matches!(b.state, BrickState::Ready | BrickState::Rework)) {
                self.exec.move_brick(c, BrickState::Blocked, Some(why))?;
            }
        }
        if self.run_now().bricks.iter().all(|b| b.state.terminal()) {
            return self.finish(RunStatus::Blocked).map(Some);
        }
        Ok(Some(self.run_now()))
    }

    // ---- days ----------------------------------------------------------------------------------

    /// Brings the run's cycle to today: a new UTC day, or the end of a wait for it, is sent as
    /// `run` with `change: "new_day"`.
    fn turn_day(&self) -> Result<(), MunassiqError> {
        let now = run::now();
        let r = self.run_now();
        let Some(mut c) = r.cycle.clone() else {
            return self.change(|r| r.cycle = Some(crate::cycle::fresh(now)));
        };
        let was_waiting = c.state == "next_day" && c.resume_unix.is_none_or(|t| t <= now);
        let new_day = crate::cycle::turn(&mut c, now);
        if !new_day && !was_waiting {
            return Ok(());
        }
        let (day, days) = (c.day.clone(), c.days);
        self.change(|r| {
            r.cycle = Some(c);
            if was_waiting && r.status == RunStatus::Waiting {
                r.status = RunStatus::Running;
            }
        })?;
        self.journal("cycle", "end", None, None, json!({ "ok": true, "state": "active", "day": day, "days": days }));
        self.event("run.new_day", None, json!({ "day": day, "days": days }));
        self.emit_run("new_day");
        Ok(())
    }

    /// Nothing can start today: `held` wait for review time, the run for the next UTC day.
    fn wait_for_next_day(&self, held: Vec<String>) -> Result<(), MunassiqError> {
        let now = run::now();
        let mut c = self.run_now().cycle.unwrap_or_else(|| crate::cycle::fresh(now));
        let resume = crate::cycle::next_day_start(now);
        if c.state == "next_day" && c.resume_unix == Some(resume) && c.held == held {
            return Ok(());
        }
        crate::cycle::wait_for_next_day(&mut c, now, held.clone());
        self.change(|r| r.cycle = Some(c))?;
        self.journal(
            "cycle",
            "end",
            None,
            None,
            json!({ "ok": true, "state": "next_day", "resume_unix": resume, "held": held }),
        );
        self.event("run.next_day", None, json!({ "resume_unix": resume, "held": held }));
        self.emit_run("next_day");
        Ok(())
    }

    fn finish(&mut self, status: RunStatus) -> Result<Run, MunassiqError> {
        let now = run::now();
        self.change(|r| {
            r.status = status;
            r.finished_unix = Some(now);
            r.pause = None;
            for l in &mut r.lanes {
                l.brick = None;
                l.since_unix = None;
            }
        })?;
        if status == RunStatus::Stopped {
            self.store.clear_stop(&self.id);
            self.stopping = false;
        }
        self.meter.exhaust(false);
        let r = self.run_now();
        self.journal("run", "end", None, None, json!({ "ok": true, "status": status.name() }));
        let kind = if status == RunStatus::Stopped { "run.stopped" } else { "run.finished" };
        self.event(kind, None, json!({ "status": status.name(), "cost_usd": r.cost_usd }));
        self.exec.reflect(&r);
        self.emit_run(if status == RunStatus::Stopped { "stopped" } else { "finished" });
        Ok(r)
    }

    // ---- commands ----------------------------------------------------------------------------------

    async fn command(&mut self, cmd: Value) {
        let req = cmd.get("req").cloned().unwrap_or(Value::Null);
        let name = cmd["cmd"].as_str().unwrap_or("").to_string();
        self.journal("command", "end", cmd["brick"].as_str(), None, json!({ "ok": true, "cmd": name }));
        if let Err(e) = self.apply(&name, &cmd, &req).await {
            let mut m = json!({ "type": "error", "code": e.code(), "message": e.to_string(), "run": self.id,
                                "cmd": name, "brick": cmd["brick"] });
            if !req.is_null() {
                m["req"] = req.clone();
            }
            self.log.emit(m);
        }
    }

    async fn apply(&mut self, name: &str, cmd: &Value, req: &Value) -> Result<(), MunassiqError> {
        let s = |k: &str| cmd[k].as_str().map(str::trim).filter(|v| !v.is_empty()).map(String::from);
        let by = s("by").unwrap_or_else(|| "user:local".into());
        let r = self.run_now();
        match name {
            "run_pause" => {
                if r.status.terminal_for_waves() {
                    return Err(
                        ExecError::Conflict(format!("{} is {}: nothing to pause", self.id, r.status.name())).into()
                    );
                }
                if r.pause.is_none() {
                    self.pause("person", &by, &s("note").unwrap_or_default(), vec!["resume".into(), "stop".into()])?;
                }
            }
            "run_resume" => match r.pause.as_ref().map(|p| p.reason.as_str()) {
                Some("budget_100") => {
                    return Err(ExecError::Conflict(
                        "the budget is spent: decide with `decide_run_budget` (raise_cap, cheap_only, stop)".into(),
                    )
                    .into());
                }
                Some(reason) => {
                    if reason == "budget_80" {
                        self.change(|r| {
                            if let Some(b) = r.budget.as_mut() {
                                budget::acknowledge(b);
                            }
                        })?;
                    }
                    self.unpause(&by)?;
                }
                None if r.status == RunStatus::Stopped => {
                    for b in r
                        .bricks
                        .iter()
                        .filter(|b| b.state == BrickState::Blocked && b.outcome.as_deref() == Some("stopped"))
                    {
                        self.exec.update_brick(&b.brick, |x| {
                            x.outcome = None;
                            x.max_attempts = x.max_attempts.max(x.attempt + 1);
                        })?;
                        self.exec.move_brick(&b.brick, BrickState::Rework, Some("the run was resumed".into()))?;
                    }
                    self.store.clear_stop(&self.id);
                    self.unpause(&by)?;
                }
                None => self.emit_run("resumed"),
            },
            "run_stop" => {
                self.stopping = true;
                self.store.request_stop(&self.id)?;
                self.journal("stop", "end", None, None, json!({ "ok": true, "by": by }));
            }
            "decide_run_budget" => {
                if !by_person(&by) {
                    return Err(ExecError::NotAllowed(format!(
                        "only a person decides the budget (`user:<name>`), not `{by}`"
                    ))
                    .into());
                }
                let at_pause = r.pause.as_ref().is_some_and(|p| p.reason.starts_with("budget_"));
                if !at_pause {
                    return Err(ExecError::Conflict("the run isn't at a budget pause".into()).into());
                }
                let option = s("option").unwrap_or_default();
                let mut b = r.budget.clone().unwrap_or_default();
                let threshold = match option.as_str() {
                    "raise_cap" => {
                        let to = cmd["cap_usd"]
                            .as_f64()
                            .ok_or_else(|| ExecError::Failed("`raise_cap` needs `cap_usd`".into()))?;
                        budget::raise(&mut b, to, &by).map_err(ExecError::Conflict)?;
                        "raised"
                    }
                    "cheap_only" => {
                        let left: Vec<budget::Left> = r
                            .bricks
                            .iter()
                            .filter(|x| matches!(x.state, BrickState::Ready | BrickState::Rework))
                            .map(|x| budget::Left {
                                code: x.brick.clone(),
                                rank: budget::route_rank(x.builder.route.as_deref()),
                                estimate_usd: self
                                    .plus
                                    .as_ref()
                                    .and_then(|m| m.assignments.get(&x.brick))
                                    .map_or(0.0, |a| a.estimate.ai_cost_usd.unwrap_or(0.0)),
                            })
                            .collect();
                        budget::cheap_only(&mut b, &left, &by).map_err(ExecError::Conflict)?;
                        "cheap_only"
                    }
                    "stop" => "stop",
                    other => {
                        return Err(ExecError::Failed(format!(
                            "unknown option `{other}` (raise_cap, cheap_only, stop)"
                        ))
                        .into());
                    }
                };
                if threshold != "stop" {
                    let b2 = b.clone();
                    self.change(|r| {
                        r.budget = Some(b2);
                        r.cap_usd = b.cap_usd;
                    })?;
                    self.meter.exhaust(false);
                }
                let b = self.run_now().budget.unwrap_or_default();
                self.emit(json!({ "type": "run_budget", "budget": b, "threshold": threshold, "options": [], "by": by, "req": req }));
                self.event(
                    "run.budget",
                    None,
                    json!({ "threshold": threshold, "spent_usd": b.spent_usd + b.live_usd, "cap_usd": b.cap_usd }),
                );
                if threshold == "stop" {
                    self.stopping = true;
                    self.store.request_stop(&self.id)?;
                } else {
                    self.unpause(&by)?;
                }
            }
            "decide_brick_gate" => {
                let (Some(brick), Some(gate), Some(decision)) = (s("brick"), s("gate"), s("decision")) else {
                    return Err(
                        ExecError::Failed("`decide_brick_gate` needs `brick`, `gate` and `decision`".into()).into()
                    );
                };
                let gate = run::GateKind::parse(&gate)
                    .ok_or_else(|| ExecError::Failed("`gate` is approve_before, review or approve_after".into()))?;
                let comment = cmd["comment"].as_str().unwrap_or("").to_string();
                let minutes = cmd["minutes"].as_u64().map(|m| m.min(600) as u32);
                let req_s = req.as_str().map(String::from);
                self.exec
                    .decide_gate(&Decide {
                        brick: &brick,
                        gate,
                        decision: &decision,
                        comment: &comment,
                        by: &by,
                        run: Some(&self.id),
                        req: req_s.as_deref(),
                        minutes,
                    })
                    .await?;
            }
            "send_back_brick" => {
                let brick = s("brick").ok_or_else(|| ExecError::Failed("`send_back_brick` needs `brick`".into()))?;
                self.exec.send_back(&brick, &s("note").unwrap_or_default(), &by, Some(&self.id)).await?;
            }
            "retry_brick" => {
                let brick = s("brick").ok_or_else(|| ExecError::Failed("`retry_brick` needs `brick`".into()))?;
                self.exec.retry(&brick, s("note").as_deref(), Some(&self.id)).await?;
            }
            "skip_brick" => {
                let brick = s("brick").ok_or_else(|| ExecError::Failed("`skip_brick` needs `brick`".into()))?;
                self.exec.skip(&brick, &s("reason").unwrap_or_default(), Some(&self.id)).await?;
            }
            "approve_build_step" => {
                let (Some(brick), Some(id)) = (s("brick"), s("id")) else {
                    return Err(ExecError::Failed("`approve_build_step` needs `brick` and `id`".into()).into());
                };
                let a = match cmd["decision"].as_str() {
                    Some("once") => Approval::Once,
                    Some("always") => Approval::Always,
                    Some("deny") => Approval::Deny { feedback: cmd["feedback"].as_str().map(String::from) },
                    _ => return Err(ExecError::Failed("`decision` is once, always or deny".into()).into()),
                };
                if !self.host.answer(&self.id, &brick, &id, a) {
                    return Err(
                        ExecError::Conflict(format!("no build step {id} of {brick} waits for an answer")).into()
                    );
                }
            }
            other => return Err(ExecError::Failed(format!("`{other}` isn't a command for a waves run's host")).into()),
        }
        Ok(())
    }
}

/// Run status helpers for waves runs.
trait WavesStatus {
    /// The run has ended and can't be paused.
    fn terminal_for_waves(&self) -> bool;
}

impl WavesStatus for RunStatus {
    fn terminal_for_waves(&self) -> bool {
        matches!(self, RunStatus::Done | RunStatus::Failed | RunStatus::Blocked | RunStatus::Stopped)
    }
}
