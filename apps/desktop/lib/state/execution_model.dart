import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// Al-Banna's stage id in `list_stages`.
const buildStageId = 'build';

/// Who decides a B-gate from this app: the person at the keyboard (never an agent).
const localPerson = 'user:local';

/// What became of an execution command: the engine's [error] and its [code] (`busy`,
/// `not_allowed`, `conflict`, `failed`).
final class ExecutionResult {
  const ExecutionResult({this.error, this.code});
  final String? error, code;

  bool get ok => error == null;
  bool get busy => code == 'busy';
  bool get notAllowed => code == 'not_allowed';
  bool get conflict => code == 'conflict';
}

/// What this app saw of one brick's current attempt as it went: the builder's steps, the latest
/// budget, the self-check's and verification's check results, and the verdict.
class BrickLive {
  BrickLive(this.attempt);

  /// The attempt these belong to.
  final int attempt;
  final steps = <BuildStep>[];
  BudgetMessage? budget;

  /// Check results by layer (`self`, `1`), then by check id, in the order they ended.
  final checks = <String, Map<String, CheckResult>>{};
  VerdictMessage? verdict;

  /// Approval steps answered from here, by id.
  final answered = <String>{};

  /// The tier this attempt runs in, as its `brick_isolation` said (M11).
  BrickIsolation? isolation;

  /// The approval steps still waiting for an answer.
  Iterable<BuildStep> get pendingApprovals =>
      steps.where((s) => s.kind == 'approval' && !answered.contains(s.id) && !_ended(s.id));

  /// A tool with the approval's id ended, or the approval was decided (here, elsewhere, or dropped).
  bool _ended(String id) => steps.any(
    (s) => (s.kind == 'tool' && s.phase == 'end' && s.id == id) || (s.kind == 'approval_decided' && s.id == id),
  );

  /// The guard's records of this attempt, in the order they came (M11).
  Iterable<BuildStep> get guardSteps => steps.where((s) => s.kind == 'guard');

  /// The checks of [layer] in the order they ended.
  List<CheckResult> layer(String layer) => [...?checks[layer]?.values];
}

/// The selection in the Run view that stands for a run of the whole plan (not a brick).
const planRunKey = '*plan';

/// The selection in the Run view that stands for the review queue (M10).
const reviewQueueKey = '*reviews';

/// The selection in the Run view that stands for the run's report, metrics and G4 Delivery (M10).
const runReportKey = '*report';

/// The key under which a run's G4 decision is busy or refused, in [ExecutionModel.results].
String deliveryKey(String run) => 'g4:$run';

/// Today in UTC as the engine counts review minutes (A29), `2026-12-22`.
String utcDay([DateTime? now]) {
  final d = (now ?? DateTime.now()).toUtc();
  String two(int v) => v.toString().padLeft(2, '0');
  return '${d.year}-${two(d.month)}-${two(d.day)}';
}

/// What this app saw of a waves run live (M9): the newest `live_seq` folded in, whether it is
/// attached, and the integration steps, failures, judgement calls, send-backs, recovery, budget
/// thresholds and Git graph, in the order they came.
class WavesLive {
  WavesLive(this.run);

  /// The run these belong to.
  final String run;

  /// The newest `live_seq` folded in: a message at or below it was seen already.
  int lastSeq = 0;
  bool attached = false;
  final integration = <RunIntegrationMessage>[];
  final failures = <RunFailureMessage>[];
  final decisions = <RunDecisionMessage>[];
  final sendBacks = <RunSendBackMessage>[];

  /// The host resumed the run after a crash, a kill or a reboot.
  RunRecoveredMessage? recovered;

  /// The last threshold crossed or budget decision.
  RunBudgetMessage? budget;
  RunGraphMessage? graph;
  RunJournalMessage? journal;

  /// The integration steps of [brick].
  Iterable<RunIntegrationMessage> integrationOf(String brick) => integration.where((m) => m.brick == brick);

  /// The failures of [brick].
  Iterable<RunFailureMessage> failuresOf(String brick) => failures.where((m) => m.brick == brick);

  /// The judgement calls on [brick].
  Iterable<RunDecisionMessage> decisionsOf(String brick) => decisions.where((m) => m.brick == brick);
}

/// One brick at a time (M8): the newest run with its bricks, the live build of each brick's
/// current attempt, the review queue, brick details and evidence packs, and the commands that
/// start, stop, decide, send back, retry and skip. The engine does all of it; this keeps its last
/// answers and folds `run`, `brick_state`, `build_step`, `budget`, `check_result`, `verdict` and
/// `brick_gate` in as they come.
class ExecutionModel extends ChangeNotifier {
  ExecutionModel(this._request, {this.onGate, this.onBrickMoved, this.onSendBack, this.onDelivery, this.onNotice});

  final EngineRequest _request;

  /// Called each time a B-gate starts waiting for a person.
  final void Function(String brick, BrickGate gate)? onGate;

  /// Called when a brick moves, so the plan reads its statuses again.
  final void Function(String brick, String to)? onBrickMoved;

  /// Called when a blocked brick was sent back to the planner, so the plan reads its proposals.
  final void Function(String brick, String? proposal)? onSendBack;

  /// Called when a run's G4 opens and waits for a person.
  final void Function(String run, RunDelivery delivery)? onDelivery;

  /// Called with each new `run_notice` (M11): a run needs a person. A waves run's notice replayed on
  /// a reattach isn't new.
  final void Function(RunNotice notice)? onNotice;

  static const _timeout = Duration(seconds: 30);

  /// The run on screen (the newest by default), and why it couldn't be read.
  ExecutionRun? run;
  String? loadError;
  bool loaded = false;

  /// False once the engine answered `get_run` with `unknown_command`: an engine before M8.
  bool supported = true;

  /// The runs (`list_runs`), newest first; null until read.
  List<RunListItem>? runs;

  /// The bricks waiting for a person; null until read.
  List<ReviewQueueItem>? queue;

  /// A stop was asked for and the run hasn't stopped yet.
  bool stopping = false;

  /// The brick shown in the Run view.
  String? selected;

  /// Each brick's current attempt as it went, by brick.
  final live = <String, BrickLive>{};

  /// Each brick's details (`get_brick_run`), its evidence (`get_evidence`), and its dry run.
  final details = <String, BrickRunMessage>{};
  final evidence = <String, EvidenceMessage>{};
  final preflights = <String, RunPreflightMessage>{};

  /// Bricks with a command on its way, and the last refusal of a command on each.
  final _busy = <String>{};
  final results = <String, ExecutionResult>{};

  /// The waves run on screen as it went (null for a single run).
  WavesLive? waves;

  /// The dry run of a run of the whole plan, and the builders at once asked for.
  RunPreflightMessage? planPreflight;
  int? maxParallel;

  /// Commands for a waves run queued in its host's inbox, by `req`: the brick (or run) each is for.
  final _queued = <String, String>{};
  bool _attaching = false;

  // ---- M10: review at scale, the run report and G4 ----

  /// Today's review capacity, from the last `review_queue`, `reviews` or `review`; null until read
  /// (or from an engine before M10).
  ReviewCapacity? capacity;

  /// The B-gate decisions of today (`list_reviews`), newest first; null until read.
  List<ReviewRecord>? reviewsToday;

  /// The brick open in the review queue, and each opened review (`get_review`), by brick.
  String? reviewing;
  final reviews = <String, ReviewMessage>{};

  /// Each run's report and metrics (`get_run_report`), by run.
  final reports = <String, RunReportMessage>{};

  /// Each run's G4 as the last `delivery` message or run said it, by run.
  final deliveries = <String, RunDelivery>{};

  /// The delivery step each run is in now (`step_started`), until it ends.
  final deliveryRunning = <String, String>{};

  /// The review minutes of each decided gate, by `brick/gate`.
  final gateReviews = <String, GateReview>{};

  bool _disposed = false;

  /// A command on [brick] is on its way.
  bool busyWith(String brick) => _busy.contains(brick);

  /// A brick of the run is being built or verified now.
  bool get working => run?.bricks.any((b) => b.running) ?? false;

  /// The brick run of [brick]: in the run on screen, else from its details.
  BrickRun? brick(String brick) => run?.brick(brick) ?? details[brick]?.brick;

  /// What this app saw of [brick]'s current attempt.
  BrickLive? liveOf(String brick) => live[brick];

  /// The gates waiting for a person in the run on screen.
  int get waitingCount => queue?.length ?? run?.waiting.length ?? 0;

  /// Selects [brick] and reads its details and evidence; [planRunKey] selects a run of the whole
  /// plan and reads its dry run.
  void select(String? brick) {
    if (selected == brick) return;
    selected = brick;
    _notify();
    if (brick == null) return;
    if (brick == planRunKey) {
      previewPlan();
      return;
    }
    if (brick == reviewQueueKey) {
      loadQueue();
      loadReviews();
      final open = reviewing;
      if (open != null && (queue?.any((i) => i.brick == open) ?? false)) openReview(open);
      return;
    }
    if (brick == runReportKey) {
      loadReport();
      loadDelivery();
      return;
    }
    loadBrick(brick);
    if (run?.brick(brick) == null) {
      // Not in the run on screen: whether it can start, and what it would do.
      preflight(brick);
    } else {
      loadEvidence(brick);
    }
  }

  // ---- Messages ----

  /// Folds an execution message into the state. A waves run's live message that was seen already
  /// (its `live_seq` at or below the newest folded in) is dropped, so a reattach replays nothing twice.
  void apply(EngineMessage m) {
    if (!_fresh(m)) return;
    switch (m) {
      case RunMessage():
        _applyRun(m);
      case RunsMessage(:final items):
        runs = items;
      case ReviewQueueMessage(:final items):
        queue = items;
        capacity = m.capacity ?? capacity;
      case RunPreflightMessage():
        preflights[m.brick] = m;
      case BrickStateMessage():
        _applyState(m);
      case BuildStepMessage():
        _liveFor(m.brick, m.attempt).steps.add(m.step);
      case BudgetMessage():
        _liveFor(m.brick, m.attempt).budget = m;
      case CheckResultMessage():
        _liveFor(m.brick, m.attempt).checks.putIfAbsent(m.layer, () => {})[m.check.id] = m.check;
      case VerdictMessage():
        _liveFor(m.brick, m.attempt).verdict = m;
        loadEvidence(m.brick);
      case BrickGateMessage():
        _applyGate(m);
      case BrickRunMessage():
        details[m.brick.brick] = m;
      case EvidenceMessage():
        _keepEvidence(m);
      case RunAttachedMessage():
        _applyAttached(m);
      case RunWaveMessage():
        _applyWave(m);
      case RunLanesMessage():
        _applyLanes(m);
      case RunBudgetMessage():
        _applyBudget(m);
      case RunIntegrationMessage():
        _applyIntegration(m);
      case RunFailureMessage():
        _applyFailure(m);
      case RunDecisionMessage():
        _wavesFor(m.run)?.decisions.add(m);
      case RunRecoveredMessage():
        _applyRecovered(m);
      case RunSendBackMessage():
        _applySendBack(m);
      case RunGraphMessage():
        _wavesFor(m.run)?.graph = m;
      case RunJournalMessage():
        _wavesFor(m.run)?.journal = m;
      case DeliveryMessage():
        _applyDelivery(m);
      case BrickIsolationMessage():
        _applyIsolation(m);
      case RunNoticeMessage(:final notice):
        onNotice?.call(notice);
      case RunReportMessage():
        reports[m.run.isEmpty ? (run?.id ?? '') : m.run] = m;
      case ReviewMessage():
        reviews[m.brick.brick] = m;
        capacity = m.capacity ?? capacity;
      case ReviewsMessage():
        reviewsToday = m.items;
        capacity = m.capacity ?? capacity;
      case ErrorMessage(:final req?) when _queued.containsKey(req):
        // The host refused a queued command: say so on its brick and read the run again.
        results[_queued.remove(req)!] = ExecutionResult(error: m.message, code: m.code);
        load();
      default:
        return;
    }
    _notify();
  }

  /// The run and `live_seq` of a waves live message.
  static (String, int?) _seqOf(EngineMessage m) => switch (m) {
    RunMessage(:final run, :final liveSeq) => (run?.id ?? '', liveSeq),
    BrickStateMessage(:final run, :final liveSeq) ||
    BuildStepMessage(:final run, :final liveSeq) ||
    BudgetMessage(:final run, :final liveSeq) ||
    CheckResultMessage(:final run, :final liveSeq) ||
    VerdictMessage(:final run, :final liveSeq) ||
    BrickGateMessage(:final run, :final liveSeq) ||
    RunWaveMessage(:final run, :final liveSeq) ||
    RunLanesMessage(:final run, :final liveSeq) ||
    RunBudgetMessage(:final run, :final liveSeq) ||
    RunIntegrationMessage(:final run, :final liveSeq) ||
    RunFailureMessage(:final run, :final liveSeq) ||
    RunDecisionMessage(:final run, :final liveSeq) ||
    RunRecoveredMessage(:final run, :final liveSeq) ||
    RunSendBackMessage(:final run, :final liveSeq) ||
    BrickIsolationMessage(:final run, :final liveSeq) ||
    RunNoticeMessage(:final run, :final liveSeq) ||
    DeliveryMessage(:final run, :final liveSeq) => (run, liveSeq),
    _ => ('', null),
  };

  /// Whether [m] is new: not a live message of the run on screen already folded in.
  bool _fresh(EngineMessage m) {
    final (id, seq) = _seqOf(m);
    if (seq == null) return true;
    if (m is BrickGateMessage && m.req != null) _queued.remove(m.req);
    final w = _wavesFor(id);
    if (w == null) return true;
    if (seq <= w.lastSeq) return false;
    w.lastSeq = seq;
    return true;
  }

  /// The live state of waves run [id] when it is the run on screen (or none is), else null.
  WavesLive? _wavesFor(String id) {
    final cur = run;
    if (cur != null && id.isNotEmpty && cur.id != id) return null;
    if (cur != null && !cur.waved) return null;
    final key = id.isEmpty ? (cur?.id ?? '') : id;
    if (key.isEmpty) return null;
    if (waves?.run != key) waves = WavesLive(key);
    return waves;
  }

  void _applyAttached(RunAttachedMessage m) {
    final next = m.run;
    if (next != null) {
      final cur = run;
      run = cur != null && cur.id == next.id && m.raw != null ? cur.mergedWith(m.raw!) : next;
      if (m.host != null) run = run!.withWaves(host: m.host);
      loaded = true;
      supported = true;
    }
    final w = _wavesFor(next?.id ?? '');
    if (w == null) return;
    w.attached = true;
    // With nothing replayed, every message up to `live_seq` is already in the run.
    if (m.replayed == 0 && m.liveSeq > w.lastSeq) w.lastSeq = m.liveSeq;
    loadGraph();
  }

  void _applyWave(RunWaveMessage m) {
    final cur = run;
    if (cur == null || cur.id != m.run) return;
    final list = [...cur.waves];
    final at = list.indexWhere((w) => w.id == m.wave.id);
    final wave = m.wave.bricks.isEmpty && at >= 0
        ? RunWave(id: m.wave.id, kind: list[at].kind, bricks: list[at].bricks, status: m.wave.status)
        : m.wave;
    at >= 0 ? list[at] = wave : list.add(wave);
    run = cur.withWaves(waves: list);
  }

  void _applyLanes(RunLanesMessage m) {
    final cur = run;
    if (cur == null || cur.id != m.run) return;
    var next = cur.withWaves(lanes: m.lanes, maxParallel: m.maxParallel);
    final laneOf = {for (final l in m.lanes) ?l.brick: l.lane};
    for (final b in cur.bricks) {
      final lane = laneOf[b.brick];
      if (lane != b.lane) next = next.withBrick(b.withWaves(lane: lane, clearLane: lane == null));
    }
    run = next;
  }

  void _applyBudget(RunBudgetMessage m) {
    final cur = run;
    _wavesFor(m.run)?.budget = m;
    if (cur == null || cur.id != m.run || m.rawBudget == null) return;
    run = cur.withWaves(budget: RunBudget.fromJson(m.rawBudget!, cur.budget ?? const RunBudget()));
  }

  void _applyIntegration(RunIntegrationMessage m) {
    _wavesFor(m.run)?.integration.add(m);
    final cur = run;
    if (cur == null || cur.id != m.run) return;
    final b = cur.brick(m.brick);
    if (b != null) {
      final status = switch (m.step) {
        'merged' || 'already_merged' => 'merged',
        'conflict' || 'rebase' || 'integration_brick' => 'conflict',
        final s => s,
      };
      final old = b.integration;
      run = cur.withBrick(
        b.withWaves(
          merge: m.merge,
          integration: BrickIntegration(
            status: status,
            files: m.files.isEmpty ? (old?.files ?? const []) : m.files,
            conflicts: (old?.conflicts ?? 0) + (m.step == 'conflict' ? 1 : 0),
          ),
        ),
      );
    }
    // A brick the coordinator added is read with the run.
    if (m.integrationBrick != null && cur.brick(m.integrationBrick!) == null) load();
    if (m.step == 'merged' || m.step == 'already_merged') loadGraph();
  }

  void _applyFailure(RunFailureMessage m) {
    _wavesFor(m.run)?.failures.add(m);
    final cur = run;
    final b = cur?.brick(m.brick);
    if (cur == null || cur.id != m.run || b == null) return;
    run = cur.withBrick(
      b.withWaves(
        failures: [
          ...b.failures,
          BrickFailure(attempt: m.attempt, kind: m.kind, model: m.fromModel, error: m.error, action: m.action),
        ],
        modelsTried: [...b.modelsTried, if (m.toModel != null && !b.modelsTried.contains(m.toModel)) m.toModel!],
      ),
    );
  }

  void _applyRecovered(RunRecoveredMessage m) {
    _wavesFor(m.run)?.recovered = m;
    final cur = run;
    if (cur != null && cur.id == m.run && m.host != null) run = cur.withWaves(host: m.host);
    // The host rebuilt the run from its journal and Git: read it whole.
    load();
  }

  void _applySendBack(RunSendBackMessage m) {
    _wavesFor(m.run)?.sendBacks.add(m);
    final cur = run;
    if (cur == null || cur.id != m.run) return;
    var next = cur.withWaves(
      sendBacks: [
        for (final r in cur.sendBacks)
          if (r.brick != m.brick) r,
        RunSendBackRef(brick: m.brick, proposal: m.proposal),
      ],
    );
    final b = cur.brick(m.brick);
    if (b != null) next = next.withBrick(b.withWaves(sentBack: BrickSentBack(proposal: m.proposal)));
    run = next;
    onSendBack?.call(m.brick, m.proposal);
  }

  /// Keeps the tier [m]'s attempt runs in, on its brick and its live build.
  void _applyIsolation(BrickIsolationMessage m) {
    final iso = m.isolation;
    final attempt = m.attempt == 0 ? iso.attempt : m.attempt;
    _liveFor(m.brick, attempt).isolation = iso;
    final cur = run;
    if (cur == null || (m.run.isNotEmpty && cur.id != m.run)) return;
    final b = cur.brick(m.brick);
    if (b != null) run = cur.withBrick(b.withIsolation(iso));
  }

  void _applyRun(RunMessage m) {
    final next = m.run;
    if (next == null) {
      // `get_run` with no run yet.
      if (m.req != null) run = null;
      loaded = true;
      return;
    }
    final cur = run;
    run = cur != null && cur.id == next.id && m.raw != null ? cur.mergedWith(m.raw!) : next;
    if (!run!.running) stopping = false;
    loaded = true;
    loadError = null;
    supported = true;
    // A run that waits for the next day, or starts one, has a new review capacity.
    if (const {'waiting', 'finished', 'stopped', 'next_day', 'new_day'}.contains(m.change)) loadQueue();
    if (m.change == 'finished' || m.change == 'stopped') loadGraph();
    // A run that ended has its metrics and report written.
    if (m.change == 'finished' || m.change == 'stopped') loadReport(run: run!.id);
    _keepDelivery(run!);
    _attachIfLive();
  }

  /// Keeps what [r] says of its G4.
  void _keepDelivery(ExecutionRun r) {
    final d = r.delivery;
    if (d != null) deliveries[r.id] = d;
  }

  void _applyDelivery(DeliveryMessage m) {
    final cur = run;
    final id = m.run.isEmpty ? (cur?.id ?? '') : m.run;
    if (id.isEmpty) return;
    // `step_started` names the step beginning; any other change ends it.
    if (m.change == 'step_started' && m.step != null) {
      deliveryRunning[id] = m.step!.step;
    } else {
      deliveryRunning.remove(id);
    }
    // A pushed change without the object keeps the one known.
    final d = m.delivery ?? (m.change != null && m.change != 'opened' ? deliveries[id] : null);
    d == null ? deliveries.remove(id) : deliveries[id] = d;
    if (cur != null && cur.id == id) run = cur.withDelivery(d);
    if (d != null && m.change == 'opened' && d.decidable) onDelivery?.call(id, d);
    // The report is written again with how the run was delivered; prune changed the branches.
    if (m.change == 'delivered') {
      loadReport(run: id);
      loadGraph();
    }
  }

  /// Attaches to the run on screen when it is a waves run still going and this app isn't attached:
  /// the engine (or its service) hosts it, this app only watches.
  void _attachIfLive() {
    final cur = run;
    if (cur == null || !cur.waved || cur.finished || _attaching) return;
    final w = _wavesFor(cur.id);
    if (w == null || w.attached) return;
    _attaching = true;
    _request(EngineCommand.attachRun(run: cur.id, after: w.lastSeq > 0 ? w.lastSeq : null), _timeout).then((r) {
      _attaching = false;
      if (r is RunAttachedMessage) apply(r);
    });
  }

  void _applyState(BrickStateMessage m) {
    final cur = run;
    if (cur == null || (m.run.isNotEmpty && cur.id != m.run)) {
      // A run this app hasn't read yet: read it.
      load();
    } else {
      final b = cur.brick(m.brick) ?? BrickRun(brick: m.brick);
      run = cur.withBrick(b.moved(m.to, attempt: m.attempt, reason: m.reason, unix: m.unix));
    }
    if (m.to == 'dispatched') {
      // `brick_isolation` may come before or after `dispatched`: keep it for the same attempt.
      final iso = live[m.brick]?.isolation;
      live[m.brick] = BrickLive(m.attempt)..isolation = iso != null && iso.attempt == m.attempt ? iso : null;
    }
    if (m.to == 'done' || m.to == 'skipped' || m.to == 'blocked' || m.to == 'rework' || m.to == 'in_review') {
      loadQueue();
    }
    onBrickMoved?.call(m.brick, m.to);
  }

  void _applyGate(BrickGateMessage m) {
    if (m.review case final r?) gateReviews['${m.brick}/${m.gate.gate}'] = r;
    if (!m.gate.awaiting && reviewsToday != null) loadReviews();
    final cur = run;
    if (cur != null && (m.run.isEmpty || cur.id == m.run)) {
      final b = cur.brick(m.brick) ?? BrickRun(brick: m.brick);
      run = cur.withBrick(b.withGate(m.gate));
    }
    if (m.gate.awaiting) onGate?.call(m.brick, m.gate);
    loadQueue();
  }

  BrickLive _liveFor(String brick, int attempt) {
    final cur = live[brick];
    if (cur != null && (attempt == 0 || cur.attempt == attempt)) return cur;
    return live[brick] = BrickLive(attempt);
  }

  /// Reads the run again after an event about runs, bricks or B-gates from another front end.
  void onEvent(EventRecord e) {
    final k = e.kind;
    if (!loaded) return;
    // An attached waves run hears of its changes live.
    if ((waves?.attached ?? false) && e.payload['run'] == waves!.run) return;
    final runId = e.payload['run'] is String ? e.payload['run'] as String : null;
    if (k == 'run.reflected') loadReport(run: runId);
    if (k.startsWith('delivery.') || (k.startsWith('gate.') && e.payload['gate'] == 'G4')) {
      loadDelivery(run: runId);
      return;
    }
    if (k == 'review.recorded') {
      loadQueue();
      if (reviewsToday != null) loadReviews();
      return;
    }
    if (k.startsWith('run.') || k == 'brick.merged' || (k.startsWith('gate.') && e.payload['gate'] == 'B')) {
      load();
    }
  }

  // ---- Reading ----

  /// Reads the run on screen (the newest when [runId] is null) and the review queue.
  Future<void> load({String? runId}) async {
    final r = await _request(EngineCommand.getRun(run: runId ?? run?.id), _timeout);
    switch (r) {
      case RunMessage():
        final cur = run;
        run = cur != null && r.run != null && cur.id == r.run!.id && r.raw != null ? cur.mergedWith(r.raw!) : r.run;
        if (run case final got?) _keepDelivery(got);
        loaded = true;
        loadError = null;
        supported = true;
        _attachIfLive();
      case ErrorMessage(:final code) when code == 'unknown_command':
        supported = false;
        loaded = true;
      case ErrorMessage(:final message):
        loadError = message;
        loaded = true;
      default:
        // An engine before M8 answers with `ok`: nothing to show.
        supported = false;
        loaded = true;
    }
    _notify();
    if (supported) await loadQueue();
  }

  /// Reads the runs.
  Future<void> loadRuns() async {
    final r = await _request(EngineCommand.listRuns(), _timeout);
    if (r is RunsMessage) {
      runs = r.items;
      _notify();
    }
  }

  /// Reads the review queue.
  Future<void> loadQueue() async {
    final r = await _request(EngineCommand.listReviewQueue(), _timeout);
    if (r is ReviewQueueMessage) {
      queue = r.items;
      capacity = r.capacity ?? capacity;
      _notify();
    }
  }

  /// Reads the B-gate decisions of today (UTC), with today's capacity.
  Future<void> loadReviews() async {
    final r = await _request(
      EngineCommand.listReviews(day: capacity?.day.isNotEmpty ?? false ? capacity!.day : utcDay()),
      _timeout,
    );
    if (r is ReviewsMessage) {
      reviewsToday = r.items;
      capacity = r.capacity ?? capacity;
      _notify();
    }
  }

  /// Opens [brick]'s review in the review queue: its gate, contract, evidence, diff and today's
  /// capacity. The engine counts the review's minutes from the first time it is opened.
  Future<void> openReview(String brick) async {
    reviewing = brick;
    _notify();
    final item = queue?.where((i) => i.brick == brick).firstOrNull;
    final r = await _request(EngineCommand.getReview(brick, run: item?.run), _timeout);
    switch (r) {
      case ReviewMessage():
        reviews[brick] = r;
        capacity = r.capacity ?? capacity;
        results.remove(brick);
      case ErrorMessage(:final message, :final code):
        results[brick] = ExecutionResult(error: message, code: code);
      default:
        break;
    }
    _notify();
  }

  /// Reads [run]'s metrics and report (the run on screen when null).
  Future<void> loadReport({String? run}) async {
    final id = run ?? this.run?.id;
    final r = await _request(EngineCommand.getRunReport(run: id), _timeout);
    if (r is RunReportMessage) {
      reports[r.run.isEmpty ? (id ?? '') : r.run] = r;
      _notify();
    }
  }

  /// Reads [run]'s G4 (the run on screen when null).
  Future<void> loadDelivery({String? run}) async {
    final id = run ?? this.run?.id;
    final r = await _request(EngineCommand.getDelivery(run: id), _timeout);
    if (r is DeliveryMessage) apply(r);
  }

  /// The report of the run on screen, if read.
  RunReportMessage? get report => run == null ? null : reports[run!.id];

  /// The G4 of the run on screen: the last `delivery` message, else the run's own.
  RunDelivery? get delivery => run == null ? null : (deliveries[run!.id] ?? run!.delivery);

  /// The delivery step of the run on screen that has begun and not ended, if any.
  String? get deliveryStep {
    final d = delivery;
    return d == null || !d.delivering ? null : deliveryRunning[run!.id];
  }

  /// The review minutes of [brick]'s decided [gate], when the engine said.
  GateReview? gateReviewOf(String brick, String gate) => gateReviews['$brick/$gate'];

  /// Reads [brick]'s run, contract, assignment, checks, review and report.
  Future<void> loadBrick(String brick) async {
    final r = await _request(EngineCommand.getBrickRun(brick), _timeout);
    if (r is BrickRunMessage) {
      details[brick] = r;
      _notify();
    }
  }

  /// Reads [brick]'s evidence pack ([diff]: with the patch).
  Future<void> loadEvidence(String brick, {bool diff = false}) async {
    final r = await _request(EngineCommand.getEvidence(brick, diff: diff), _timeout);
    if (r is EvidenceMessage) {
      _keepEvidence(r);
      _notify();
    }
  }

  /// Keeps [r]; a pack read without the patch keeps the patch read before, if it is the same
  /// attempt.
  void _keepEvidence(EvidenceMessage r) {
    final old = evidence[r.brick];
    evidence[r.brick] =
        r.diff == null &&
            old?.diff != null &&
            old?.evidence?.attempt == r.evidence?.attempt &&
            old?.evidence?.run == r.evidence?.run
        ? EvidenceMessage(
            req: r.req,
            brick: r.brick,
            path: r.path,
            evidence: r.evidence,
            files: r.files,
            diff: old!.diff,
          )
        : r;
  }

  /// Asks the engine whether [brick] can start, and what it would do (nothing is written).
  Future<RunPreflightMessage?> preflight(String brick) async {
    final r = await _request(EngineCommand.runStart(brick, dryRun: true), _timeout);
    if (r is RunPreflightMessage) {
      preflights[brick] = r;
      results.remove(brick);
      _notify();
      return r;
    }
    if (r is ErrorMessage) {
      results[brick] = ExecutionResult(error: r.message, code: r.code);
      _notify();
    }
    return null;
  }

  /// Reads the run's branches and merges, for its Git graph.
  Future<void> loadGraph() async {
    final cur = run;
    if (cur == null || !cur.waved) return;
    final r = await _request(EngineCommand.getRunGraph(run: cur.id), _timeout);
    if (r is RunGraphMessage) {
      _wavesFor(r.run.isEmpty ? cur.id : r.run)?.graph = r;
      _notify();
    }
  }

  /// Asks the engine what a run of the whole plan would do (nothing is written): its waves, the
  /// bricks left out, the budget and review capacity, with [maxParallel] builders when set.
  Future<RunPreflightMessage?> previewPlan({int? parallel}) async {
    if (parallel != null) maxParallel = parallel;
    final r = await _request(EngineCommand.runStartWaves(plan: true, maxParallel: maxParallel, dryRun: true), _timeout);
    if (r is RunPreflightMessage) {
      planPreflight = r;
      maxParallel ??= r.maxParallel;
      results.remove(planRunKey);
      _notify();
      return r;
    }
    if (r is ErrorMessage) {
      results[planRunKey] = ExecutionResult(error: r.message, code: r.code);
      _notify();
    }
    return null;
  }

  // ---- Commands ----

  /// The run on screen when [brick] is in it; otherwise the engine picks the newest run with it.
  String? _runOf(String brick) => run?.brick(brick) == null ? null : run?.id;

  Future<ExecutionResult> _act(
    String brick,
    EngineCommand c, {
    bool reload = false,
    bool reloadDelivery = false,
  }) async {
    if (!_busy.add(brick)) return const ExecutionResult(error: 'busy', code: 'busy');
    results.remove(brick);
    _notify();
    final r = await _request(c, _timeout);
    _busy.remove(brick);
    final ExecutionResult result = switch (r) {
      ErrorMessage(:final message, :final code) => ExecutionResult(error: message, code: code),
      _ => const ExecutionResult(),
    };
    // A waves run's host answers later, as a live message with the same `req`.
    if (r case OkMessage(queued: true, :final req?)) _queued[req] = brick;
    if (!result.ok) results[brick] = result;
    _notify();
    // A gate or brick that moved on elsewhere is read again; so is a G4 that moved on.
    if (reloadDelivery && result.conflict) {
      await loadDelivery();
    } else if (result.conflict || (result.ok && reload)) {
      await load();
    }
    return result;
  }

  /// Builds [brick] in a run; its messages arrive as it goes.
  Future<ExecutionResult> start(String brick) async {
    selected = brick;
    live.remove(brick);
    final r = await _act(brick, EngineCommand.runStart(brick, by: localPerson));
    if (r.ok) {
      preflights.remove(brick);
      if (run == null || run!.brick(brick) == null) await load();
    }
    return r;
  }

  /// Starts a waves run of the whole plan with [maxParallel] builders; the engine (or its service)
  /// hosts it and this app attaches to watch it.
  Future<ExecutionResult> startPlan() async {
    final r = await _act(
      planRunKey,
      EngineCommand.runStartWaves(plan: true, maxParallel: maxParallel, by: localPerson),
    );
    if (r.ok) {
      planPreflight = null;
      selected = null;
      live.clear();
      await load();
    }
    return r;
  }

  /// No new brick of the run starts; bricks in flight finish their pulse.
  Future<ExecutionResult> pause() {
    final cur = run;
    if (cur == null) return Future.value(const ExecutionResult(error: 'no run'));
    return _act(cur.id, EngineCommand.runPause(run: cur.id, by: localPerson));
  }

  /// A paused or stopped run continues (after an 80 % pause it doesn't pause there again).
  Future<ExecutionResult> resume() {
    final cur = run;
    if (cur == null) return Future.value(const ExecutionResult(error: 'no run'));
    return _act(cur.id, EngineCommand.runResume(run: cur.id, by: localPerson));
  }

  /// A person's decision at a budget pause: `raise_cap` to [capUsd], `cheap_only` or `stop`.
  Future<ExecutionResult> decideBudget(String option, {double? capUsd}) {
    final cur = run;
    if (cur == null) return Future.value(const ExecutionResult(error: 'no run'));
    return _act(cur.id, EngineCommand.decideRunBudget(option, run: cur.id, capUsd: capUsd, by: localPerson));
  }

  /// Stops the run after the builder's current step.
  Future<ExecutionResult> stop() async {
    final cur = run;
    if (cur == null) return const ExecutionResult(error: 'no run');
    final r = await _act(cur.id, EngineCommand.runStop(run: cur.id));
    if (r.ok && cur.running) {
      stopping = true;
      _notify();
    }
    return r;
  }

  /// Decides [brick]'s B-gate [gate]: `approve`, `send_back` (with [comment]) or `cancel`;
  /// [minutes] is what the person says the review took (else the engine measures it). [run] is the
  /// brick's run when it isn't the run on screen (a review queue item of another run).
  Future<ExecutionResult> decide(
    String brick,
    String gate,
    String decision, {
    String? comment,
    int? minutes,
    String? run,
  }) => _act(
    brick,
    EngineCommand.decideBrickGate(
      brick,
      gate: gate,
      decision: decision,
      comment: comment,
      by: localPerson,
      run: run ?? _runOf(brick),
      minutes: minutes,
    ),
  );

  /// A person's decision at the run's G4: `pr` (with an optional [title] and [draft]), `merge` or
  /// `hold`. The engine sends `delivery` messages as it delivers.
  Future<ExecutionResult> deliver(String decision, {String? title, bool? draft, String? comment}) {
    final cur = run;
    if (cur == null) return Future.value(const ExecutionResult(error: 'no run'));
    return _act(
      deliveryKey(cur.id),
      EngineCommand.decideDelivery(
        decision,
        run: cur.id,
        title: title,
        draft: draft,
        comment: comment,
        by: localPerson,
      ),
      reloadDelivery: true,
    );
  }

  /// Sends blocked [brick] back to the builder with [note].
  Future<ExecutionResult> sendBack(String brick, String note) =>
      _act(brick, EngineCommand.sendBackBrick(brick, note, run: _runOf(brick)));

  /// Starts a new attempt of [brick].
  Future<ExecutionResult> retry(String brick, {String? note}) =>
      _act(brick, EngineCommand.retryBrick(brick, note: note, run: _runOf(brick)));

  /// Takes [brick] out of the run.
  Future<ExecutionResult> skip(String brick, String reason) =>
      _act(brick, EngineCommand.skipBrick(brick, reason, run: _runOf(brick)));

  /// Answers the builder's approval step [id] on [brick].
  Future<ExecutionResult> answerStep(String brick, String id, ApprovalDecision decision) async {
    final cur = run;
    if (cur == null) return const ExecutionResult(error: 'no run');
    live[brick]?.answered.add(id);
    final r = await _act(brick, EngineCommand.approveBuildStep(run: cur.id, brick: brick, id: id, decision: decision));
    if (!r.ok) live[brick]?.answered.remove(id);
    _notify();
    return r;
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
