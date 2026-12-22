// Execution (Al-Banna, Al-Mudaqqiq; execution.md §3–§4): a run of one brick, its live build
// steps and budget, the verifier's check results and review, the B-gates a person decides, the
// review queue and the evidence pack (engine-protocol.md, "Execution"). Parsing is tolerant like
// the rest of the protocol: unknown fields are ignored and missing ones fall back to empty values.

part of 'protocol.dart';

/// A brick run's states, in the order a brick moves through them.
const brickRunStates = ['ready', 'dispatched', 'building', 'verifying', 'in_review', 'done'];

/// The states a brick is in while the engine works on it.
const brickRunningStates = {'dispatched', 'building', 'verifying'};

/// The kinds of check layer 1 runs, in the order the evidence lists them.
const checkKinds = ['acceptance', 'project', 'touch_set', 'forbidden_paths', 'secret_scan', 'false_fix', 'diff_size'];

/// The decisions a person can take on a B-gate.
const brickGateDecisions = ['approve', 'send_back', 'cancel'];

/// A fractional money value that may be missing or null.
double? _money(Map<String, dynamic> j, String k) => _optDouble(j, k);

/// The layer of a `check_result`: `self` (the builder's self-check) or `1` (verification); the
/// engine sends `1` as a number, so both forms are read.
String _layer(Object? v) => v == null ? '1' : (v is num ? '${v.toInt()}' : '$v');

// ---- The run ----

/// What a run started from: the request, the plan, MIMAR+ and environment revisions, the branch
/// it targets and the run branch it builds on.
final class RunSnapshot {
  const RunSnapshot({
    this.request,
    this.planRev,
    this.assignRev,
    this.envPlan,
    this.envLock,
    this.target,
    this.base,
    this.branch = '',
  });
  factory RunSnapshot.fromJson(Map<String, dynamic>? j) {
    if (j == null) return const RunSnapshot();
    return RunSnapshot(
      request: _optText(j, 'request'),
      planRev: _optInt(j, 'plan_rev'),
      assignRev: _optInt(j, 'assign_rev'),
      envPlan: _optInt(j, 'env_plan'),
      envLock: _optText(j, 'env_lock'),
      target: _optText(j, 'target'),
      base: _optText(j, 'base'),
      branch: _str(j, 'branch'),
    );
  }
  final String? request;
  final int? planRev, assignRev, envPlan;
  final String? envLock, target, base;

  /// The run branch, `nasaq/run-0001`.
  final String branch;
}

/// The model that builds a brick, its route, the brick's autonomy and the permission mode it
/// gives (`ask` at autonomy 2, `auto` above).
final class BrickBuilder {
  const BrickBuilder({this.model = '', this.route, this.autonomy, this.mode = ''});
  factory BrickBuilder.fromJson(Map<String, dynamic>? j) => j == null
      ? const BrickBuilder()
      : BrickBuilder(
          model: _str(j, 'model'),
          route: _optText(j, 'route'),
          autonomy: _optInt(j, 'autonomy'),
          mode: _str(j, 'mode'),
        );
  final String model;
  final String? route;
  final int? autonomy;
  final String mode;
}

/// The model that reviews a brick; [sameModel] when only the builder's model was there ([reason]
/// says so), which raises the brick's gate to a person's review.
final class BrickVerifier {
  const BrickVerifier({this.model = '', this.sameModel = false, this.reason});
  factory BrickVerifier.fromJson(Map<String, dynamic>? j) => j == null
      ? const BrickVerifier()
      : BrickVerifier(model: _str(j, 'model'), sameModel: _bool(j, 'same_model'), reason: _optText(j, 'reason'));
  final String model;
  final bool sameModel;
  final String? reason;
}

/// A person's decision on a B-gate, with the review minutes it took (M10).
final class BrickGateDecision {
  const BrickGateDecision({this.decision = '', this.by = '', this.comment = '', this.unix = 0, this.minutes});
  factory BrickGateDecision.fromJson(Map<String, dynamic> j) => BrickGateDecision(
    decision: _str(j, 'decision'),
    by: _str(j, 'by'),
    comment: _str(j, 'comment'),
    unix: _int(j, 'unix'),
    minutes: _optInt(j, 'minutes'),
  );
  final String decision, by, comment;
  final int unix;
  final int? minutes;
}

/// The order B-gates come in a brick's life: before the build, after verification, after the merge.
const brickGateOrder = ['approve_before', 'review', 'approve_after'];

/// A B-gate of a brick (mimar.md §4): [gate] `approve_before`, `review` or `approve_after` (M10:
/// after the merge into the run branch), its [status] (`pending`, `awaiting`, `approved`,
/// `sent_back`, `cancelled`), where it came from: the plan, the brick's risk, or `same_model` when
/// the review ran on the builder's own model; and when it began to wait.
final class BrickGate {
  const BrickGate({
    required this.gate,
    this.status = 'pending',
    this.source = 'plan',
    this.reason,
    this.decisions = const [],
    this.openedUnix,
  });
  factory BrickGate.fromJson(Map<String, dynamic> j) => BrickGate(
    gate: _str(j, 'gate', 'review'),
    status: _str(j, 'status', 'pending'),
    source: _str(j, 'source', 'plan'),
    reason: _optText(j, 'reason'),
    decisions: [for (final d in _objects(j, 'decisions')) BrickGateDecision.fromJson(d)],
    openedUnix: _optInt(j, 'opened_unix'),
  );
  final String gate, status, source;
  final String? reason;
  final List<BrickGateDecision> decisions;
  final int? openedUnix;

  bool get awaiting => status == 'awaiting';

  /// The gate after the merge: approving it ends the brick without another merge.
  bool get afterMerge => gate == 'approve_after';

  /// The gate was raised because the review ran on the builder's model.
  bool get raisedForSameModel => source == 'same_model';
}

/// The limits of one attempt: turns, dollars and minutes.
final class BrickLimits {
  const BrickLimits({this.turns, this.costUsd, this.minutes});
  factory BrickLimits.fromJson(Map<String, dynamic>? j) => j == null
      ? const BrickLimits()
      : BrickLimits(turns: _optInt(j, 'turns'), costUsd: _money(j, 'cost_usd'), minutes: _optInt(j, 'minutes'));
  final int? turns;
  final double? costUsd;
  final int? minutes;
}

/// What an attempt used so far: turns, tokens, the builder's and verifier's dollars, seconds, and
/// the builder's prompt-cache use.
final class BrickUsed {
  const BrickUsed({
    this.turns = 0,
    this.inputTokens = 0,
    this.outputTokens = 0,
    this.builderUsd,
    this.verifierUsd,
    this.costUsd,
    this.secs = 0,
    this.cache,
  });
  factory BrickUsed.fromJson(Map<String, dynamic>? j) => j == null
      ? const BrickUsed()
      : BrickUsed(
          turns: _int(j, 'turns'),
          inputTokens: _int(j, 'input_tokens'),
          outputTokens: _int(j, 'output_tokens'),
          builderUsd: _money(j, 'builder_usd'),
          verifierUsd: _money(j, 'verifier_usd'),
          costUsd: _money(j, 'cost_usd'),
          secs: _int(j, 'secs'),
          cache: CacheUse.parse(j['cache']),
        );
  final int turns, inputTokens, outputTokens;
  final double? builderUsd, verifierUsd, costUsd;
  final int secs;

  /// The builder's prompt-cache use (M11); null when no provider reported it.
  final CacheUse? cache;
}

/// One move of a brick: the [state] it entered, in which [attempt], when, and a [note].
final class BrickRunMove {
  const BrickRunMove({required this.state, this.attempt = 0, this.unix = 0, this.note = ''});
  factory BrickRunMove.fromJson(Map<String, dynamic> j) =>
      BrickRunMove(state: _str(j, 'state'), attempt: _int(j, 'attempt'), unix: _int(j, 'unix'), note: _str(j, 'note'));
  final String state;
  final int attempt, unix;
  final String note;
}

/// One brick in a run: its state, attempts, branch and commits, the builder and verifier models,
/// its B-gates, limits and what it used, how the last attempt ended and why it is in rework or
/// blocked. In a waves run (M9) also its wave and lane, whether the coordinator added it to
/// resolve a conflict, its integration, the models tried, its failures, and a send-back.
final class BrickRun {
  const BrickRun({
    required this.brick,
    this.title = '',
    this.state = 'ready',
    this.attempt = 0,
    this.maxAttempts,
    this.branch = '',
    this.base,
    this.head,
    this.merge,
    this.builder = const BrickBuilder(),
    this.verifier = const BrickVerifier(),
    this.gates = const [],
    this.limits = const BrickLimits(),
    this.used = const BrickUsed(),
    this.outcome,
    this.reason,
    this.history = const [],
    this.evidence,
    this.wave,
    this.lane,
    this.kind = 'plan',
    this.integrates,
    this.integration,
    this.rebase,
    this.modelsTried = const [],
    this.failures = const [],
    this.escalated,
    this.sentBack,
    this.verified = false,
    this.isolation,
  });
  factory BrickRun.fromJson(Map<String, dynamic> j) => BrickRun(
    brick: _str(j, 'brick'),
    title: _str(j, 'title'),
    state: _str(j, 'state', 'ready'),
    attempt: _int(j, 'attempt'),
    maxAttempts: _optInt(j, 'max_attempts'),
    branch: _str(j, 'branch'),
    base: _optText(j, 'base'),
    head: _optText(j, 'head'),
    merge: _optText(j, 'merge'),
    builder: BrickBuilder.fromJson(_objectOrNull(j, 'builder')),
    verifier: BrickVerifier.fromJson(_objectOrNull(j, 'verifier')),
    gates: [for (final g in _objects(j, 'gates')) BrickGate.fromJson(g)],
    limits: BrickLimits.fromJson(_objectOrNull(j, 'limits')),
    used: BrickUsed.fromJson(_objectOrNull(j, 'used')),
    outcome: _optText(j, 'outcome'),
    reason: _optText(j, 'reason'),
    history: [for (final h in _objects(j, 'history')) BrickRunMove.fromJson(h)],
    evidence: _optText(j, 'evidence'),
    wave: _optText(j, 'wave'),
    lane: _optInt(j, 'lane'),
    kind: _str(j, 'kind', 'plan'),
    integrates: _objOrNull(j, 'integrates', BrickIntegrates.fromJson),
    integration: _objOrNull(j, 'integration', BrickIntegration.fromJson),
    rebase: _objOrNull(j, 'rebase', BrickRebase.fromJson),
    modelsTried: _textList(j['models_tried']),
    failures: [for (final f in _objects(j, 'failures')) BrickFailure.fromJson(f)],
    escalated: _objOrNull(j, 'escalated', BrickEscalation.fromJson),
    sentBack: _objOrNull(j, 'sent_back', BrickSentBack.fromJson),
    verified: _bool(j, 'verified'),
    isolation: BrickIsolation.parse(j['isolation']),
  );

  /// The brick's code, `1.1.1.1`.
  final String brick;
  final String title;

  /// `ready`, `dispatched`, `building`, `verifying`, `in_review`, `integrating` (waves only),
  /// `done`, `rework`, `blocked` or `skipped`.
  final String state;
  final int attempt;
  final int? maxAttempts;

  /// The brick's branch, `nasaq/run-0001-1.1.1.1`.
  final String branch;
  final String? base, head, merge;
  final BrickBuilder builder;
  final BrickVerifier verifier;
  final List<BrickGate> gates;
  final BrickLimits limits;
  final BrickUsed used;

  /// How the last attempt ended: `handed_over`, `max_turns`, `cost_cap`, `time_limit`,
  /// `repeated_failure`, `self_check_failed`, `no_changes`, `stopped` or `failed`.
  final String? outcome;
  final String? reason;
  final List<BrickRunMove> history;

  /// The evidence folder, `.nasaq/evidence/1.1.1.1/`.
  final String? evidence;

  /// Waves runs: the brick's wave (`W2`) and its lane while in flight.
  final String? wave;
  final int? lane;

  /// `plan`, or `integration` for a brick the coordinator added to resolve a conflict.
  final String kind;
  final BrickIntegrates? integrates;
  final BrickIntegration? integration;
  final BrickRebase? rebase;
  final List<String> modelsTried;
  final List<BrickFailure> failures;
  final BrickEscalation? escalated;
  final BrickSentBack? sentBack;

  /// Verification passed for the current head.
  final bool verified;

  /// Where the current attempt runs (M11): its tier and egress; null before the first attempt or
  /// from an engine before M11.
  final BrickIsolation? isolation;

  /// The engine is working on it.
  bool get running => brickRunningStates.contains(state) || state == 'integrating';

  /// An integration brick the coordinator added.
  bool get integrationBrick => kind == 'integration';

  /// The gate waiting for a person, if any.
  BrickGate? get awaitingGate => gates.where((g) => g.awaiting).firstOrNull;

  /// The brick's gate of kind [gate], if it has one.
  BrickGate? gate(String gate) => gates.where((g) => g.gate == gate).firstOrNull;

  /// This brick with [state] (and [attempt]) changed, as a `brick_state` says.
  BrickRun moved(String state, {int? attempt, String? reason, int unix = 0}) => _copy(
    state: state,
    attempt: attempt ?? this.attempt,
    reason: reason ?? (state == 'rework' || state == 'blocked' ? this.reason : null),
    clearReason: reason == null && state != 'rework' && state != 'blocked',
    history: [
      ...history,
      BrickRunMove(state: state, attempt: attempt ?? this.attempt, unix: unix, note: reason ?? ''),
    ],
  );

  /// This brick with [gate] in place of the gate of its kind.
  BrickRun withGate(BrickGate gate) => _copy(
    gates: [
      for (final g in gates)
        if (g.gate != gate.gate) g,
      gate,
    ]..sort((a, b) => _gateRank(a.gate) - _gateRank(b.gate)),
  );

  /// This brick with the tier its current attempt runs in, as `brick_isolation` says.
  BrickRun withIsolation(BrickIsolation isolation) => _copy(isolation: isolation);

  /// This brick with what a waves message says of it.
  BrickRun withWaves({
    int? lane,
    bool clearLane = false,
    BrickIntegration? integration,
    String? merge,
    List<BrickFailure>? failures,
    List<String>? modelsTried,
    BrickSentBack? sentBack,
  }) => _copy(
    lane: lane,
    clearLane: clearLane,
    integration: integration,
    merge: merge,
    failures: failures,
    modelsTried: modelsTried,
    sentBack: sentBack,
  );

  BrickRun _copy({
    String? state,
    int? attempt,
    String? reason,
    bool clearReason = false,
    List<BrickRunMove>? history,
    List<BrickGate>? gates,
    int? lane,
    bool clearLane = false,
    BrickIntegration? integration,
    String? merge,
    List<BrickFailure>? failures,
    List<String>? modelsTried,
    BrickSentBack? sentBack,
    BrickIsolation? isolation,
  }) => BrickRun(
    brick: brick,
    title: title,
    state: state ?? this.state,
    attempt: attempt ?? this.attempt,
    maxAttempts: maxAttempts,
    branch: branch,
    base: base,
    head: head,
    merge: merge ?? this.merge,
    builder: builder,
    verifier: verifier,
    gates: gates ?? this.gates,
    limits: limits,
    used: used,
    outcome: outcome,
    reason: clearReason ? null : (reason ?? this.reason),
    history: history ?? this.history,
    evidence: evidence,
    wave: wave,
    lane: clearLane ? null : (lane ?? this.lane),
    kind: kind,
    integrates: integrates,
    integration: integration ?? this.integration,
    rebase: rebase,
    modelsTried: modelsTried ?? this.modelsTried,
    failures: failures ?? this.failures,
    escalated: escalated,
    sentBack: sentBack ?? this.sentBack,
    verified: verified,
    isolation: isolation ?? this.isolation,
  );
}

int _gateRank(String gate) {
  final i = brickGateOrder.indexOf(gate);
  return i < 0 ? brickGateOrder.length : i;
}

/// A gate waiting for a person now.
final class RunWaiting {
  const RunWaiting({required this.brick, this.gate = 'review'});
  factory RunWaiting.fromJson(Map<String, dynamic> j) => RunWaiting(brick: _str(j, 'brick'), gate: _str(j, 'gate'));
  final String brick, gate;
}

/// A run (`run.yaml`): its snapshot, status, every brick's state, the gates waiting, its cost
/// against the cap, and warnings such as uncommitted changes left out of it. A waves run (M9) also
/// has its waves and lanes, why it is paused, its budget and review capacity, the coordinator, the
/// host that advances it, its integration, the bricks left out, send-backs and its journal; in a
/// single run those are empty.
final class ExecutionRun {
  const ExecutionRun({
    this.schema = 1,
    required this.id,
    this.mode = 'single',
    this.status = 'running',
    this.snapshot = const RunSnapshot(),
    this.bricks = const [],
    this.waiting = const [],
    this.costUsd,
    this.capUsd,
    this.unpriced = false,
    this.warnings = const [],
    this.by = '',
    this.startedUnix = 0,
    this.updatedUnix = 0,
    this.finishedUnix,
    this.error,
    this.pause,
    this.maxParallel = 0,
    this.waves = const [],
    this.lanes = const [],
    this.budget,
    this.review = const RunReviewCapacity(),
    this.coordinator = const RunCoordinator(),
    this.host,
    this.integration = const RunIntegrationState(),
    this.excluded = const [],
    this.sendBacks = const [],
    this.journal = const RunJournalInfo(),
    this.delivery,
    this.planner = const RunPlanner(),
    this.cycle,
    this.costs,
    this.wait,
  });
  factory ExecutionRun.fromJson(Map<String, dynamic> j) => ExecutionRun(
    schema: _optInt(j, 'run_state') ?? 1,
    id: _str(j, 'id'),
    mode: _str(j, 'mode', 'single'),
    status: _str(j, 'status', 'running'),
    snapshot: RunSnapshot.fromJson(_objectOrNull(j, 'snapshot')),
    bricks: [for (final b in _objects(j, 'bricks')) BrickRun.fromJson(b)],
    waiting: [for (final w in _objects(j, 'waiting')) RunWaiting.fromJson(w)],
    costUsd: _money(j, 'cost_usd'),
    capUsd: _money(j, 'cap_usd'),
    unpriced: _bool(j, 'unpriced'),
    warnings: _textList(j['warnings']),
    by: _str(j, 'by'),
    startedUnix: _int(j, 'started_unix'),
    updatedUnix: _int(j, 'updated_unix'),
    finishedUnix: _optInt(j, 'finished_unix'),
    error: _optText(j, 'error'),
    pause: RunPause.parse(j['pause']),
    maxParallel: _int(j, 'max_parallel'),
    waves: [for (final w in _objects(j, 'waves')) RunWave.fromJson(w)],
    lanes: [for (final l in _objects(j, 'lanes')) RunLane.fromJson(l)],
    budget: RunBudget.parse(j['budget']),
    review: RunReviewCapacity.fromJson(_objectOrNull(j, 'review')),
    coordinator: RunCoordinator.fromJson(_objectOrNull(j, 'coordinator')),
    host: RunHost.parse(j['host']),
    integration: RunIntegrationState.fromJson(_objectOrNull(j, 'integration')),
    excluded: [for (final e in _objects(j, 'excluded')) ExcludedBrick.fromJson(e)],
    sendBacks: [for (final b in _objects(j, 'send_backs')) RunSendBackRef.fromJson(b)],
    journal: RunJournalInfo.fromJson(_objectOrNull(j, 'journal')),
    delivery: RunDelivery.parse(j['delivery']),
    planner: RunPlanner.fromJson(_objectOrNull(j, 'planner')),
    cycle: RunCycle.parse(j['cycle']),
    costs: RunCosts.parse(j['costs']),
    wait: _optStr(j, 'wait'),
  );
  final int schema;

  /// `RUN-0001`.
  final String id;

  /// `single` (M8) or `waves` (M9).
  final String mode;

  /// `running`, `waiting` (a gate waits), `paused` (waves only), `stopped`, `done`, `blocked` or
  /// `failed`.
  final String status;
  final RunSnapshot snapshot;
  final List<BrickRun> bricks;
  final List<RunWaiting> waiting;
  final double? costUsd, capUsd;
  final bool unpriced;
  final List<String> warnings;
  final String by;
  final int startedUnix, updatedUnix;
  final int? finishedUnix;
  final String? error;

  /// Waves runs: why no new brick starts (null while it may).
  final RunPause? pause;
  final int maxParallel;
  final List<RunWave> waves;
  final List<RunLane> lanes;
  final RunBudget? budget;
  final RunReviewCapacity review;
  final RunCoordinator coordinator;

  /// The process advancing it (null: none).
  final RunHost? host;
  final RunIntegrationState integration;
  final List<ExcludedBrick> excluded;
  final List<RunSendBackRef> sendBacks;
  final RunJournalInfo journal;

  /// G4 (M10): set once the run ended `done`; null before, and for a run that ended blocked or
  /// stopped.
  final RunDelivery? delivery;

  /// The planner's metered calls (a send-back).
  final RunPlanner planner;

  /// A waves run's cycle across UTC days (M11); null in a single run.
  final RunCycle? cycle;

  /// What the run's work cost (M11): per done brick and the cache; null from an engine before M11.
  final RunCosts? costs;

  /// What a `waiting` run waits for (M11): `person` (a gate in [waiting]) or `next_day` (the next
  /// UTC day's review minutes); null when it isn't waiting or the engine is older.
  final String? wait;

  /// The run waits for the next UTC day's review minutes.
  bool get waitingForDay => wait == 'next_day';

  /// A run of many bricks by Al-Munassiq.
  bool get waved => mode == 'waves';

  /// The run branch, `nasaq/run-0001`.
  String get branch => snapshot.branch;

  /// The engine is still working on it (not waiting, paused, stopped or ended).
  bool get running => status == 'running';

  /// No new brick starts until a person resumes it or decides the budget.
  bool get paused => status == 'paused';

  /// The run has ended one way or another.
  bool get finished => status == 'done' || status == 'failed' || status == 'stopped' || status == 'blocked';

  /// The brick run of [brick], if it is in this run.
  BrickRun? brick(String brick) => bricks.where((b) => b.brick == brick).firstOrNull;

  /// The wave in progress (the first that isn't done), if any.
  RunWave? get currentWave => waves.where((w) => !w.done).firstOrNull;

  /// The bricks that are done.
  int get doneCount => bricks.where((b) => b.state == 'done').length;

  /// The budget: the run's own in a waves run, else built from its cost and cap.
  RunBudget get budgetOrCost => budget ?? RunBudget(capUsd: capUsd, spentUsd: costUsd ?? 0);

  /// This run with [b] in place of its brick of the same code (added when it isn't there).
  ExecutionRun withBrick(BrickRun b) => _copy(
    bricks: bricks.any((x) => x.brick == b.brick)
        ? [for (final x in bricks) x.brick == b.brick ? b : x]
        : [...bricks, b],
  );

  /// This run with [waves], [lanes], [maxParallel], [budget] or [host] changed, as a waves
  /// message says.
  ExecutionRun withWaves({
    List<RunWave>? waves,
    List<RunLane>? lanes,
    int? maxParallel,
    RunBudget? budget,
    RunHost? host,
    List<RunSendBackRef>? sendBacks,
  }) => _copy(waves: waves, lanes: lanes, maxParallel: maxParallel, budget: budget, host: host, sendBacks: sendBacks);

  /// This run with its G4 as a `delivery` message says (null: the run has none).
  ExecutionRun withDelivery(RunDelivery? delivery) => _copy(delivery: delivery, clearDelivery: delivery == null);

  /// This run with what a later message of the same run says, keeping what it leaves out (the
  /// engine's pushed runs carry every field, but a shortened one must not wipe the bricks).
  ExecutionRun mergedWith(Map<String, dynamic> j) {
    final next = ExecutionRun.fromJson(j);
    if (next.id != id) return next;
    final budget = j['budget'] is Map
        ? RunBudget.fromJson(_object(j, 'budget'), this.budget ?? const RunBudget())
        : null;
    return next._copy(
      mode: j.containsKey('mode') ? null : mode,
      snapshot: j['snapshot'] is Map ? null : snapshot,
      bricks: j['bricks'] is List ? _mergeBricks(next.bricks) : bricks,
      waiting: j.containsKey('waiting') ? null : waiting,
      costUsd: j.containsKey('cost_usd') ? null : costUsd,
      capUsd: j.containsKey('cap_usd') ? null : capUsd,
      warnings: j.containsKey('warnings') ? null : warnings,
      by: j.containsKey('by') ? null : by,
      startedUnix: j.containsKey('started_unix') ? null : startedUnix,
      maxParallel: j.containsKey('max_parallel') ? null : maxParallel,
      waves: j.containsKey('waves') ? null : waves,
      lanes: j.containsKey('lanes') ? null : lanes,
      budget: budget ?? this.budget,
      review: j.containsKey('review') ? null : review,
      coordinator: j.containsKey('coordinator') ? null : coordinator,
      host: j.containsKey('host') ? null : host,
      integration: j.containsKey('integration') ? null : integration,
      excluded: j.containsKey('excluded') ? null : excluded,
      sendBacks: j.containsKey('send_backs') ? null : sendBacks,
      journal: j.containsKey('journal') ? null : journal,
      delivery: j.containsKey('delivery') ? null : delivery,
      planner: j.containsKey('planner') ? null : planner,
      cycle: j.containsKey('cycle') ? null : cycle,
      costs: j.containsKey('costs') ? null : costs,
    );
  }

  /// Bricks of a later message, each keeping what this run knew of it when the message left out
  /// its details (a brick with only `brick`, `state` and `attempt`).
  List<BrickRun> _mergeBricks(List<BrickRun> later) => [
    for (final b in later)
      if (brick(b.brick) case final old? when b.builder.model.isEmpty && b.branch.isEmpty)
        old.moved(b.state, attempt: b.attempt)
      else
        b,
  ];

  ExecutionRun _copy({
    String? mode,
    RunSnapshot? snapshot,
    List<BrickRun>? bricks,
    List<RunWaiting>? waiting,
    double? costUsd,
    double? capUsd,
    List<String>? warnings,
    String? by,
    int? startedUnix,
    int? maxParallel,
    List<RunWave>? waves,
    List<RunLane>? lanes,
    RunBudget? budget,
    RunReviewCapacity? review,
    RunCoordinator? coordinator,
    RunHost? host,
    RunIntegrationState? integration,
    List<ExcludedBrick>? excluded,
    List<RunSendBackRef>? sendBacks,
    RunJournalInfo? journal,
    RunDelivery? delivery,
    bool clearDelivery = false,
    RunPlanner? planner,
    RunCycle? cycle,
    RunCosts? costs,
  }) => ExecutionRun(
    schema: schema,
    id: id,
    mode: mode ?? this.mode,
    status: status,
    snapshot: snapshot ?? this.snapshot,
    bricks: bricks ?? this.bricks,
    waiting: waiting ?? this.waiting,
    costUsd: costUsd ?? this.costUsd,
    capUsd: capUsd ?? this.capUsd,
    unpriced: unpriced,
    warnings: warnings ?? this.warnings,
    by: by ?? this.by,
    startedUnix: startedUnix ?? this.startedUnix,
    updatedUnix: updatedUnix,
    finishedUnix: finishedUnix,
    error: error,
    pause: pause,
    maxParallel: maxParallel ?? this.maxParallel,
    waves: waves ?? this.waves,
    lanes: lanes ?? this.lanes,
    budget: budget ?? this.budget,
    review: review ?? this.review,
    coordinator: coordinator ?? this.coordinator,
    host: host ?? this.host,
    integration: integration ?? this.integration,
    excluded: excluded ?? this.excluded,
    sendBacks: sendBacks ?? this.sendBacks,
    journal: journal ?? this.journal,
    delivery: clearDelivery ? null : (delivery ?? this.delivery),
    planner: planner ?? this.planner,
    cycle: cycle ?? this.cycle,
    costs: costs ?? this.costs,
    wait: wait,
  );
}

// ---- Verification ----

/// A finding of a check that reads the diff: where, which rule, and what.
final class CheckFinding {
  const CheckFinding({this.path = '', this.line, this.rule = '', this.message = ''});
  factory CheckFinding.fromJson(Map<String, dynamic> j) =>
      CheckFinding(path: _str(j, 'path'), line: _optInt(j, 'line'), rule: _str(j, 'rule'), message: _str(j, 'message'));
  final String path;
  final int? line;
  final String rule, message;

  /// `src/a.rs:14`, or the path alone.
  String get where => line == null ? path : '$path:$line';
}

/// One check of the self-check or of verification layer 1: [id] `acceptance:<n>`, `project:<n>`,
/// `touch_set`, `forbidden_paths`, `secret_scan`, `false_fix` or `diff_size`; [ok], how bad a
/// failure is ([severity] `error` fails the brick, `warning` doesn't), and its output's tail.
final class CheckResult {
  const CheckResult({
    required this.id,
    this.kind = '',
    this.text = '',
    this.command,
    this.ok = false,
    this.severity = 'error',
    this.exitCode,
    this.timedOut = false,
    this.ms = 0,
    this.outputTail = '',
    this.findings = const [],
  });
  factory CheckResult.fromJson(Map<String, dynamic> j) {
    final id = _str(j, 'id');
    return CheckResult(
      id: id,
      kind: _str(j, 'kind', id.contains(':') ? id.substring(0, id.indexOf(':')) : id),
      text: _str(j, 'text'),
      command: _optText(j, 'command'),
      ok: _bool(j, 'ok'),
      severity: _str(j, 'severity', 'error'),
      exitCode: _optInt(j, 'exit_code'),
      timedOut: _bool(j, 'timed_out'),
      ms: _int(j, 'ms'),
      outputTail: _str(j, 'output_tail'),
      findings: [for (final f in _objects(j, 'findings')) CheckFinding.fromJson(f)],
    );
  }
  final String id, kind, text;
  final String? command;
  final bool ok;
  final String severity;
  final int? exitCode;
  final bool timedOut;
  final int ms;
  final String outputTail;
  final List<CheckFinding> findings;

  /// A failure that fails the brick.
  bool get failed => !ok && severity != 'warning';

  /// A failure that is only a warning.
  bool get warned => !ok && severity == 'warning';
}

/// The reviewer's verdict on one acceptance item: `met`, `not_met` or `unclear`, and its evidence.
final class ReviewAcceptance {
  const ReviewAcceptance({this.item = 0, this.verdict = 'unclear', this.evidence = ''});
  factory ReviewAcceptance.fromJson(Map<String, dynamic> j) =>
      ReviewAcceptance(item: _int(j, 'item'), verdict: _str(j, 'verdict', 'unclear'), evidence: _str(j, 'evidence'));
  final int item;
  final String verdict, evidence;
}

/// Layer 2, the review on a different model: [verdict] `pass` or `rework`, a verdict per acceptance
/// item, risks, missing tests, a suspected false fix, reasons, the reviewer's model (with
/// [sameModel] when it was the builder's) and its cost; [skipped] says why it didn't run.
final class BrickReview {
  const BrickReview({
    this.verdict = '',
    this.acceptance = const [],
    this.risks = const [],
    this.missingTests = const [],
    this.falseFix = false,
    this.falseFixWhy = '',
    this.reasons = const [],
    this.model = '',
    this.sameModel = false,
    this.costUsd,
    this.skipped,
  });
  factory BrickReview.fromJson(Map<String, dynamic> j) {
    final ff = _objectOrNull(j, 'false_fix');
    return BrickReview(
      verdict: _str(j, 'verdict'),
      acceptance: [for (final a in _objects(j, 'acceptance')) ReviewAcceptance.fromJson(a)],
      risks: _textList(j['risks']),
      missingTests: _textList(j['missing_tests']),
      falseFix: ff != null && _bool(ff, 'suspected'),
      falseFixWhy: ff == null ? '' : _str(ff, 'why'),
      reasons: _textList(j['reasons']),
      model: _str(j, 'model'),
      sameModel: _bool(j, 'same_model'),
      costUsd: _money(j, 'cost_usd'),
      skipped: _optText(j, 'skipped'),
    );
  }

  /// A review from [v], or null when there is none.
  static BrickReview? parse(Object? v) => v is Map ? BrickReview.fromJson(v.cast<String, dynamic>()) : null;

  final String verdict;
  final List<ReviewAcceptance> acceptance;
  final List<String> risks, missingTests;
  final bool falseFix;
  final String falseFixWhy;
  final List<String> reasons;
  final String model;
  final bool sameModel;
  final double? costUsd;
  final String? skipped;

  bool get passed => verdict == 'pass';
}

/// A file the builder changed, and why.
final class ReportChange {
  const ReportChange({this.path = '', this.why = ''});
  factory ReportChange.fromJson(Map<String, dynamic> j) => ReportChange(path: _str(j, 'path'), why: _str(j, 'why'));
  final String path, why;
}

/// How the builder met an acceptance item.
final class ReportAcceptance {
  const ReportAcceptance({this.item = 0, this.how = ''});
  factory ReportAcceptance.fromJson(Map<String, dynamic> j) =>
      ReportAcceptance(item: _int(j, 'item'), how: _str(j, 'how'));
  final int item;
  final String how;
}

/// The builder's completion report (`brick_report`): what it did, the files and why, how it met
/// each acceptance item, the checks it ran, risks, follow-ups and Asas notes.
final class CompletionReport {
  const CompletionReport({
    this.summary = '',
    this.changes = const [],
    this.acceptance = const [],
    this.checksRun = const [],
    this.risks = const [],
    this.followUps = const [],
    this.asas = const [],
  });
  factory CompletionReport.fromJson(Map<String, dynamic> j) => CompletionReport(
    summary: _str(j, 'summary'),
    changes: [for (final c in _objects(j, 'changes')) ReportChange.fromJson(c)],
    acceptance: [for (final a in _objects(j, 'acceptance')) ReportAcceptance.fromJson(a)],
    checksRun: _textList(j['checks_run']),
    risks: _textList(j['risks']),
    followUps: _textList(j['follow_ups']),
    asas: _textList(j['asas']),
  );

  /// A report from [v], or null when there is none.
  static CompletionReport? parse(Object? v) => v is Map ? CompletionReport.fromJson(v.cast<String, dynamic>()) : null;

  final String summary;
  final List<ReportChange> changes;
  final List<ReportAcceptance> acceptance;
  final List<String> checksRun, risks, followUps, asas;
}

// ---- Build steps ----

/// One step of the builder as it goes ([kind] `tool`, `text`, `commit`, `approval`,
/// `approval_decided`, `retry`, `report`, `limit`, `refused`, and in M11 `guard` and `compacted`);
/// only the fields of its kind are set.
final class BuildStep {
  const BuildStep({
    required this.kind,
    this.id = '',
    this.tool = '',
    this.subject = '',
    this.phase = '',
    this.ok,
    this.output = '',
    this.text = '',
    this.sha = '',
    this.message = '',
    this.files = const [],
    this.reason = '',
    this.attempt = 0,
    this.waitSecs = 0,
    this.error = '',
    this.report,
    this.limit = '',
    this.used,
    this.max,
    this.guard = '',
    this.detail = '',
    this.decision = '',
  });
  factory BuildStep.fromJson(Map<String, dynamic> j) => BuildStep(
    kind: _str(j, 'kind'),
    id: _str(j, 'id'),
    tool: _str(j, 'tool'),
    subject: _str(j, 'subject'),
    phase: _str(j, 'phase'),
    ok: j['ok'] is bool ? j['ok'] as bool : null,
    output: _str(j, 'output'),
    text: _str(j, 'text'),
    sha: _str(j, 'sha'),
    message: _str(j, 'message'),
    files: _textList(j['files']),
    reason: _str(j, 'reason'),
    attempt: _int(j, 'attempt'),
    waitSecs: _int(j, 'wait_secs'),
    error: _str(j, 'error'),
    report: CompletionReport.parse(j['report']),
    limit: _str(j, 'limit'),
    used: _optDouble(j, 'used'),
    max: _optDouble(j, 'max'),
    guard: _str(j, 'guard'),
    detail: _str(j, 'detail'),
    decision: _str(j, 'decision'),
  );
  final String kind;

  // tool, approval, refused
  final String id, tool, subject;

  /// `start` or `end` (tool); [ok] and [output] only at the end.
  final String phase;
  final bool? ok;
  final String output;

  // text
  final String text;

  // commit
  final String sha, message;
  final List<String> files;

  // approval, refused
  final String reason;

  // retry
  final int attempt, waitSecs;
  final String error;

  // report
  final CompletionReport? report;

  // limit: `turns`, `cost_usd` or `minutes`, with what was used and the most allowed
  final String limit;
  final double? used, max;

  /// guard: what the guard did (`denied`, `approved`, `declined`, `injection`, `redacted`).
  final String guard;

  /// guard, compacted: what happened, in plain words.
  final String detail;

  /// approval_decided: `once`, `always` or `deny`.
  final String decision;

  /// A tool step that hasn't ended yet.
  bool get open => kind == 'tool' && phase == 'start';

  /// The first 7 characters of a commit's sha.
  String get shortSha => sha.length > 7 ? sha.substring(0, 7) : sha;
}

// ---- Evidence ----

/// A commit on the brick's branch.
final class EvidenceCommit {
  const EvidenceCommit({this.sha = '', this.message = '', this.unix = 0});
  factory EvidenceCommit.fromJson(Map<String, dynamic> j) =>
      EvidenceCommit(sha: _str(j, 'sha'), message: _str(j, 'message'), unix: _int(j, 'unix'));
  final String sha, message;
  final int unix;
  String get shortSha => sha.length > 7 ? sha.substring(0, 7) : sha;
}

/// The brick branch's commits from [base] to [head].
final class EvidenceCommits {
  const EvidenceCommits({this.base, this.head, this.list = const []});
  factory EvidenceCommits.fromJson(Map<String, dynamic>? j) => j == null
      ? const EvidenceCommits()
      : EvidenceCommits(
          base: _optText(j, 'base'),
          head: _optText(j, 'head'),
          list: [for (final c in _objects(j, 'list')) EvidenceCommit.fromJson(c)],
        );
  final String? base, head;
  final List<EvidenceCommit> list;
}

/// A changed file: [status] `added`, `modified`, `deleted` or `renamed`, and its lines.
final class DiffFile {
  const DiffFile({this.path = '', this.status = 'modified', this.added = 0, this.removed = 0});
  factory DiffFile.fromJson(Map<String, dynamic> j) => DiffFile(
    path: _str(j, 'path'),
    status: _str(j, 'status', 'modified'),
    added: _int(j, 'added'),
    removed: _int(j, 'removed'),
  );
  final String path, status;
  final int added, removed;
}

/// The brick's diff: its files and lines, the patch's file name, and whether it was cut.
final class EvidenceDiff {
  const EvidenceDiff({this.files = const [], this.added = 0, this.removed = 0, this.patch, this.truncated = false});
  factory EvidenceDiff.fromJson(Map<String, dynamic>? j) => j == null
      ? const EvidenceDiff()
      : EvidenceDiff(
          files: [for (final f in _objects(j, 'files')) DiffFile.fromJson(f)],
          added: _int(j, 'added'),
          removed: _int(j, 'removed'),
          patch: _optText(j, 'patch'),
          truncated: _bool(j, 'truncated'),
        );
  final List<DiffFile> files;
  final int added, removed;
  final String? patch;
  final bool truncated;
}

/// What the builder's context pack held, and what was cut to fit.
final class EvidenceContext {
  const EvidenceContext({this.files = const [], this.sources = const [], this.chars = 0, this.cut = const []});
  factory EvidenceContext.fromJson(Map<String, dynamic>? j) => j == null
      ? const EvidenceContext()
      : EvidenceContext(
          files: _textList(j['files']),
          sources: _textList(j['sources']),
          chars: _int(j, 'chars'),
          cut: _textList(j['cut']),
        );
  final List<String> files, sources;
  final int chars;
  final List<String> cut;
}

/// The builder's and verifier's models; [sameModel] when they were one.
final class EvidenceModels {
  const EvidenceModels({this.builder = '', this.verifier = '', this.sameModel = false});
  factory EvidenceModels.fromJson(Map<String, dynamic>? j) => j == null
      ? const EvidenceModels()
      : EvidenceModels(builder: _str(j, 'builder'), verifier: _str(j, 'verifier'), sameModel: _bool(j, 'same_model'));
  final String builder, verifier;
  final bool sameModel;
}

/// What the brick cost: the builder's and verifier's dollars, the total, the tokens.
final class EvidenceCost {
  const EvidenceCost({
    this.builderUsd,
    this.verifierUsd,
    this.totalUsd,
    this.inputTokens = 0,
    this.outputTokens = 0,
    this.unpriced = false,
    this.cache,
  });
  factory EvidenceCost.fromJson(Map<String, dynamic>? j) => j == null
      ? const EvidenceCost()
      : EvidenceCost(
          builderUsd: _money(j, 'builder_usd'),
          verifierUsd: _money(j, 'verifier_usd'),
          totalUsd: _money(j, 'total_usd'),
          inputTokens: _int(j, 'input_tokens'),
          outputTokens: _int(j, 'output_tokens'),
          unpriced: _bool(j, 'unpriced'),
          cache: CacheUse.parse(j['cache']),
        );
  final double? builderUsd, verifierUsd, totalUsd;
  final int inputTokens, outputTokens;
  final bool unpriced;

  /// The builder's prompt-cache use (M11); null when no provider reported it.
  final CacheUse? cache;
}

/// How long building, verifying and reviewing took, and when it started and ended.
final class EvidenceTimings {
  const EvidenceTimings({
    this.buildSecs = 0,
    this.verifySecs = 0,
    this.reviewSecs = 0,
    this.startedUnix = 0,
    this.finishedUnix = 0,
  });
  factory EvidenceTimings.fromJson(Map<String, dynamic>? j) => j == null
      ? const EvidenceTimings()
      : EvidenceTimings(
          buildSecs: _int(j, 'build_secs'),
          verifySecs: _int(j, 'verify_secs'),
          reviewSecs: _int(j, 'review_secs'),
          startedUnix: _int(j, 'started_unix'),
          finishedUnix: _int(j, 'finished_unix'),
        );
  final int buildSecs, verifySecs, reviewSecs, startedUnix, finishedUnix;
}

/// One attempt's end, in the evidence.
final class EvidenceAttempt {
  const EvidenceAttempt({this.attempt = 0, this.outcome = '', this.reason, this.unix = 0});
  factory EvidenceAttempt.fromJson(Map<String, dynamic> j) => EvidenceAttempt(
    attempt: _int(j, 'attempt'),
    outcome: _str(j, 'outcome'),
    reason: _optText(j, 'reason'),
    unix: _int(j, 'unix'),
  );
  final int attempt;
  final String outcome;
  final String? reason;
  final int unix;
}

/// The evidence pack of a brick's latest attempt (`.nasaq/evidence/<brick>/evidence.yaml`):
/// [outcome] `passed`, `failed` or `blocked`, its commits and diff, check results, review, report,
/// context, models, cost and timings; in M11 also the guard's records and the tier it ran in.
final class EvidencePack {
  const EvidencePack({
    this.schema = 1,
    required this.brick,
    this.run = '',
    this.attempt = 0,
    this.outcome = '',
    this.commits = const EvidenceCommits(),
    this.diff = const EvidenceDiff(),
    this.checks = const [],
    this.review,
    this.report,
    this.context = const EvidenceContext(),
    this.models = const EvidenceModels(),
    this.cost = const EvidenceCost(),
    this.timings = const EvidenceTimings(),
    this.attempts = const [],
    this.createdUnix = 0,
    this.guard = const [],
    this.isolation,
  });
  factory EvidencePack.fromJson(Map<String, dynamic> j) => EvidencePack(
    schema: _optInt(j, 'evidence') ?? 1,
    brick: _str(j, 'brick'),
    run: _str(j, 'run'),
    attempt: _int(j, 'attempt'),
    outcome: _str(j, 'outcome'),
    commits: EvidenceCommits.fromJson(_objectOrNull(j, 'commits')),
    diff: EvidenceDiff.fromJson(_objectOrNull(j, 'diff')),
    checks: [for (final c in _objects(j, 'checks')) CheckResult.fromJson(c)],
    review: BrickReview.parse(j['review']),
    report: CompletionReport.parse(j['report']),
    context: EvidenceContext.fromJson(_objectOrNull(j, 'context')),
    models: EvidenceModels.fromJson(_objectOrNull(j, 'models')),
    cost: EvidenceCost.fromJson(_objectOrNull(j, 'cost')),
    timings: EvidenceTimings.fromJson(_objectOrNull(j, 'timings')),
    attempts: [for (final a in _objects(j, 'attempts')) EvidenceAttempt.fromJson(a)],
    createdUnix: _int(j, 'created_unix'),
    guard: [for (final g in _objects(j, 'guard')) GuardRecord.fromJson(g)],
    isolation: BrickIsolation.parse(j['isolation']),
  );
  final int schema;
  final String brick, run;
  final int attempt;
  final String outcome;
  final EvidenceCommits commits;
  final EvidenceDiff diff;
  final List<CheckResult> checks;
  final BrickReview? review;
  final CompletionReport? report;
  final EvidenceContext context;
  final EvidenceModels models;
  final EvidenceCost cost;
  final EvidenceTimings timings;
  final List<EvidenceAttempt> attempts;
  final int createdUnix;

  /// What the guard did in every attempt of this run (M11).
  final List<GuardRecord> guard;

  /// The tier the attempt ran in (M11).
  final BrickIsolation? isolation;
}

// ---- Lists ----

/// A run in `list_runs`.
final class RunListItem {
  const RunListItem({
    required this.id,
    this.mode = 'single',
    this.status = '',
    this.bricks = const [],
    this.costUsd,
    this.startedUnix = 0,
    this.finishedUnix,
  });
  factory RunListItem.fromJson(Map<String, dynamic> j) => RunListItem(
    id: _str(j, 'id'),
    mode: _str(j, 'mode', 'single'),
    status: _str(j, 'status'),
    bricks: _textList(j['bricks']),
    costUsd: _money(j, 'cost_usd'),
    startedUnix: _int(j, 'started_unix'),
    finishedUnix: _optInt(j, 'finished_unix'),
  );
  final String id, mode, status;
  final List<String> bricks;
  final double? costUsd;
  final int startedUnix;
  final int? finishedUnix;
}

/// A brick waiting for a person, in the review queue: its gate (`approve_before`, `review` or
/// `approve_after`), how long it has waited, its review estimate and whether that fits what is
/// left of today's review minutes, the run-branch merge (for `approve_after`), and its models,
/// attempt and cost.
final class ReviewQueueItem {
  const ReviewQueueItem({
    required this.run,
    required this.brick,
    this.title = '',
    this.gate = 'review',
    this.sinceUnix = 0,
    this.sameModel = false,
    this.risk = '',
    this.reviewMin,
    this.evidence,
    this.openedUnix,
    this.waitingSecs,
    this.fitsToday,
    this.merge,
    this.estimateMin,
    this.builder = const BrickBuilder(),
    this.verifier = const BrickVerifier(),
    this.attempt = 0,
    this.costUsd,
  });
  factory ReviewQueueItem.fromJson(Map<String, dynamic> j) => ReviewQueueItem(
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    title: _str(j, 'title'),
    gate: _str(j, 'gate', 'review'),
    sinceUnix: _int(j, 'since_unix'),
    sameModel: _bool(j, 'same_model'),
    risk: _str(j, 'risk'),
    reviewMin: _optInt(j, 'review_min'),
    evidence: _optText(j, 'evidence'),
    openedUnix: _optInt(j, 'opened_unix'),
    waitingSecs: _optInt(j, 'waiting_secs'),
    fitsToday: j['fits_today'] is bool ? j['fits_today'] as bool : null,
    merge: _optText(j, 'merge'),
    estimateMin: _optInt(j, 'estimate_min'),
    builder: BrickBuilder.fromJson(_objectOrNull(j, 'builder')),
    verifier: BrickVerifier.fromJson(_objectOrNull(j, 'verifier')),
    attempt: _int(j, 'attempt'),
    costUsd: _money(j, 'cost_usd'),
  );
  final String run, brick, title, gate;
  final int sinceUnix;
  final bool sameModel;
  final String risk;
  final int? reviewMin;
  final String? evidence;

  /// When the gate began to wait, and for how long it has.
  final int? openedUnix, waitingSecs;

  /// Its review fits what is left of today after the items before it (null: the engine didn't say).
  final bool? fitsToday;

  /// The run-branch merge, for `approve_after`.
  final String? merge;
  final int? estimateMin;
  final BrickBuilder builder;
  final BrickVerifier verifier;
  final int attempt;
  final double? costUsd;

  /// The review minutes this item is expected to take.
  int? get minutes => estimateMin ?? reviewMin;

  /// When it began to wait: the gate's opening, else M8's `since_unix`.
  int get waitingFrom => openedUnix ?? sinceUnix;
}

/// A check layer 1 will run, in a dry run.
final class PlannedCheck {
  const PlannedCheck({required this.id, this.kind = '', this.command});
  factory PlannedCheck.fromJson(Map<String, dynamic> j) {
    final id = _str(j, 'id');
    return PlannedCheck(
      id: id,
      kind: _str(j, 'kind', id.contains(':') ? id.substring(0, id.indexOf(':')) : id),
      command: _optText(j, 'command'),
    );
  }
  final String id, kind;
  final String? command;
}

// ---- Messages ----

/// A run: the reply to `get_run` / `run_status` ([run] null when there is none), or pushed when it
/// changes ([change] `started`, `waiting`, `finished`, `stopped` or `updated`). [raw] is the run's
/// JSON, for folding a shortened push into what is known.
final class RunMessage extends EngineMessage {
  const RunMessage({this.req, this.run, this.change, this.raw, this.liveSeq});
  @override
  final String? req;
  final ExecutionRun? run;

  /// Also `paused`, `resumed`, `recovered` and `budget` in a waves run.
  final String? change;
  final Map<String, dynamic>? raw;

  /// Its number in a waves run's live log.
  final int? liveSeq;
}

/// Reply to `list_runs`, newest first.
final class RunsMessage extends EngineMessage {
  const RunsMessage({this.req, this.items = const []});
  @override
  final String? req;
  final List<RunListItem> items;
}

/// Reply to `run_start` with `dry_run`: whether it can start, the rules not met, and what it would
/// do: the models, gates, limits, checks and run branch. For a waves run ([mode] `waves`, [brick]
/// empty) also the waves, each brick, the bricks left out, the coordinator, the budget and the
/// review capacity.
final class RunPreflightMessage extends EngineMessage {
  const RunPreflightMessage({
    this.mode = 'single',
    this.maxParallel,
    this.waves = const [],
    this.bricks = const [],
    this.excluded = const [],
    this.coordinator = const RunCoordinator(),
    this.budget = const PreflightBudget(),
    this.review = const RunReviewCapacity(),
    this.req,
    this.ok = false,
    this.problems = const [],
    this.warnings = const [],
    this.brick = '',
    this.builder = const BrickBuilder(),
    this.verifier = const BrickVerifier(),
    this.gates = const [],
    this.limits = const BrickLimits(),
    this.checks = const [],
    this.runBranch = '',
  });
  @override
  final String? req;
  final bool ok;
  final List<String> problems, warnings;
  final String brick;
  final BrickBuilder builder;
  final BrickVerifier verifier;
  final List<BrickGate> gates;
  final BrickLimits limits;
  final List<PlannedCheck> checks;
  final String runBranch;
  final String mode;
  final int? maxParallel;
  final List<RunWave> waves;
  final List<PreflightBrick> bricks;
  final List<ExcludedBrick> excluded;
  final RunCoordinator coordinator;
  final PreflightBudget budget;
  final RunReviewCapacity review;

  bool get waved => mode == 'waves';
}

/// A brick moved from [from] to [to].
final class BrickStateMessage extends EngineMessage {
  const BrickStateMessage({
    this.liveSeq,
    this.run = '',
    required this.brick,
    this.from = '',
    required this.to,
    this.attempt = 0,
    this.reason,
    this.unix = 0,
  });
  final String run, brick, from, to;
  final int attempt;
  final String? reason;
  final int unix;
  final int? liveSeq;
}

/// One live step of the builder.
final class BuildStepMessage extends EngineMessage {
  const BuildStepMessage({this.liveSeq, this.run = '', required this.brick, this.attempt = 0, required this.step});
  final String run, brick;
  final int attempt;
  final BuildStep step;
  final int? liveSeq;
}

/// What a brick's attempt and the run used, after each model call, against their limits.
final class BudgetMessage extends EngineMessage {
  const BudgetMessage({
    this.liveSeq,
    this.run = '',
    required this.brick,
    this.attempt = 0,
    this.turns = 0,
    this.maxTurns,
    this.brickUsd,
    this.brickCapUsd,
    this.runUsd,
    this.runCapUsd,
    this.secs = 0,
    this.maxSecs,
    this.unpriced = false,
  });
  final String run, brick;
  final int attempt, turns;
  final int? maxTurns;
  final double? brickUsd, brickCapUsd, runUsd, runCapUsd;
  final int secs;
  final int? maxSecs;
  final bool unpriced;
  final int? liveSeq;
}

/// A check ended: [layer] `self` (the builder's self-check) or `1` (verification).
final class CheckResultMessage extends EngineMessage {
  const CheckResultMessage({
    this.liveSeq,
    this.run = '',
    required this.brick,
    this.attempt = 0,
    this.layer = '1',
    required this.check,
  });
  final String run, brick;
  final int attempt;
  final String layer;
  final CheckResult check;
  final int? liveSeq;

  bool get selfCheck => layer == 'self';
}

/// Verification ended: [ok] when layer 1 and the review passed, the review, and where the brick
/// goes [next] (`in_review`, `done`, `rework`, `blocked`).
final class VerdictMessage extends EngineMessage {
  const VerdictMessage({
    this.liveSeq,
    this.run = '',
    required this.brick,
    this.attempt = 0,
    this.ok = false,
    this.review,
    this.next = '',
  });
  final String run, brick;
  final int attempt;
  final bool ok;
  final BrickReview? review;
  final String next;
  final int? liveSeq;
}

/// A B-gate opened or was decided; a decided gate also says how many review minutes it took.
final class BrickGateMessage extends EngineMessage {
  const BrickGateMessage({this.req, this.run = '', required this.brick, required this.gate, this.liveSeq, this.review});
  @override
  final String? req;
  final String run, brick;
  final BrickGate gate;
  final int? liveSeq;
  final GateReview? review;
}

/// Reply to `get_brick_run`: the brick run, the plan's brick, its MIMAR+ assignment, and the
/// latest checks, review, report, commits and context.
final class BrickRunMessage extends EngineMessage {
  const BrickRunMessage({
    this.req,
    this.run = '',
    required this.brick,
    this.contract,
    this.assignment,
    this.checks = const [],
    this.review,
    this.report,
    this.commits = const EvidenceCommits(),
    this.context = const EvidenceContext(),
  });
  @override
  final String? req;
  final String run;
  final BrickRun brick;
  final PlanNode? contract;
  final BrickAssignment? assignment;
  final List<CheckResult> checks;
  final BrickReview? review;
  final CompletionReport? report;
  final EvidenceCommits commits;
  final EvidenceContext context;
}

/// Reply to `get_evidence`: the pack (null when there is none), the files in its folder, and the
/// patch when it was asked for.
final class EvidenceMessage extends EngineMessage {
  const EvidenceMessage({
    this.req,
    required this.brick,
    this.path = '',
    this.evidence,
    this.files = const [],
    this.diff,
  });
  @override
  final String? req;
  final String brick, path;
  final EvidencePack? evidence;
  final List<String> files;
  final String? diff;
}

/// Reply to `list_review_queue`: the bricks waiting for a person, oldest first, and today's review
/// capacity (M10; null from an older engine).
final class ReviewQueueMessage extends EngineMessage {
  const ReviewQueueMessage({this.req, this.items = const [], this.capacity});
  @override
  final String? req;
  final List<ReviewQueueItem> items;
  final ReviewCapacity? capacity;
}

/// Parses the execution message [type], or returns null when it isn't one.
EngineMessage? _executionMessage(String type, Map<String, dynamic> j) => switch (type) {
  'run' => RunMessage(
    req: _optStr(j, 'req'),
    run: j['run'] is Map ? ExecutionRun.fromJson(_object(j, 'run')) : null,
    change: _optText(j, 'change'),
    raw: _objectOrNull(j, 'run'),
    liveSeq: _liveSeq(j),
  ),
  'runs' => RunsMessage(req: _optStr(j, 'req'), items: [for (final i in _objects(j, 'items')) RunListItem.fromJson(i)]),
  'run_preflight' => RunPreflightMessage(
    req: _optStr(j, 'req'),
    ok: _bool(j, 'ok'),
    problems: _textList(j['problems']),
    warnings: _textList(j['warnings']),
    brick: _str(j, 'brick'),
    builder: BrickBuilder.fromJson(_objectOrNull(j, 'builder')),
    verifier: BrickVerifier.fromJson(_objectOrNull(j, 'verifier')),
    gates: [for (final g in _objects(j, 'gates')) BrickGate.fromJson(g)],
    limits: BrickLimits.fromJson(_objectOrNull(j, 'limits')),
    checks: [for (final c in _objects(j, 'checks')) PlannedCheck.fromJson(c)],
    runBranch: _str(j, 'run_branch'),
    mode: _str(j, 'mode', 'single'),
    maxParallel: _optInt(j, 'max_parallel'),
    waves: [for (final w in _objects(j, 'waves')) RunWave.fromJson(w)],
    bricks: [for (final b in _objects(j, 'bricks')) PreflightBrick.fromJson(b)],
    excluded: [for (final e in _objects(j, 'excluded')) ExcludedBrick.fromJson(e)],
    coordinator: RunCoordinator.fromJson(_objectOrNull(j, 'coordinator')),
    budget: PreflightBudget.fromJson(_objectOrNull(j, 'budget')),
    review: RunReviewCapacity.fromJson(_objectOrNull(j, 'review')),
  ),
  'brick_state' => BrickStateMessage(
    liveSeq: _liveSeq(j),
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    from: _str(j, 'from'),
    to: _str(j, 'to'),
    attempt: _int(j, 'attempt'),
    reason: _optText(j, 'reason'),
    unix: _int(j, 'unix'),
  ),
  'build_step' => BuildStepMessage(
    liveSeq: _liveSeq(j),
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    attempt: _int(j, 'attempt'),
    step: BuildStep.fromJson(_object(j, 'step')),
  ),
  'budget' => BudgetMessage(
    liveSeq: _liveSeq(j),
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    attempt: _int(j, 'attempt'),
    turns: _int(j, 'turns'),
    maxTurns: _optInt(j, 'max_turns'),
    brickUsd: _money(j, 'brick_usd'),
    brickCapUsd: _money(j, 'brick_cap_usd'),
    runUsd: _money(j, 'run_usd'),
    runCapUsd: _money(j, 'run_cap_usd'),
    secs: _int(j, 'secs'),
    maxSecs: _optInt(j, 'max_secs'),
    unpriced: _bool(j, 'unpriced'),
  ),
  'check_result' => CheckResultMessage(
    liveSeq: _liveSeq(j),
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    attempt: _int(j, 'attempt'),
    layer: _layer(j['layer']),
    check: CheckResult.fromJson(_object(j, 'check')),
  ),
  'verdict' => VerdictMessage(
    liveSeq: _liveSeq(j),
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    attempt: _int(j, 'attempt'),
    ok: _bool(j, 'ok'),
    review: BrickReview.parse(j['review']),
    next: _str(j, 'next'),
  ),
  'brick_gate' => BrickGateMessage(
    liveSeq: _liveSeq(j),
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    gate: BrickGate.fromJson(_object(j, 'gate')),
    review: GateReview.parse(j['review']),
  ),
  'brick_run' => BrickRunMessage(
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    brick: BrickRun.fromJson(_object(j, 'brick')),
    contract: j['contract'] is Map ? PlanNode.fromJson(_object(j, 'contract')) : null,
    assignment: j['assignment'] is Map ? BrickAssignment.fromJson(_object(j, 'assignment')) : null,
    checks: [for (final c in _objects(j, 'checks')) CheckResult.fromJson(c)],
    review: BrickReview.parse(j['review']),
    report: CompletionReport.parse(j['report']),
    commits: EvidenceCommits.fromJson(_objectOrNull(j, 'commits')),
    context: EvidenceContext.fromJson(_objectOrNull(j, 'context')),
  ),
  'evidence' => EvidenceMessage(
    req: _optStr(j, 'req'),
    brick: _str(j, 'brick'),
    path: _str(j, 'path'),
    evidence: j['evidence'] is Map ? EvidencePack.fromJson(_object(j, 'evidence')) : null,
    files: _textList(j['files']),
    diff: j['diff'] is String ? j['diff'] as String : null,
  ),
  'review_queue' => ReviewQueueMessage(
    req: _optStr(j, 'req'),
    items: [for (final i in _objects(j, 'items')) ReviewQueueItem.fromJson(i)],
    capacity: ReviewCapacity.parse(j['capacity']),
  ),
  _ => null,
};
