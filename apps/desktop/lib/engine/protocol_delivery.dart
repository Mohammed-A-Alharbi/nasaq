// Delivery, review at scale and Reflection (M10; execution.md §10, §14): the `approve_after`
// gate's review minutes, the review queue with today's capacity, the review records, the run
// report and its metrics, and G4 Delivery (merge locally or open a pull request) with its steps
// (engine-protocol.md, "Delivery, review at scale and Reflection"). Parsing is tolerant like the
// rest of the protocol: unknown fields are ignored and missing ones fall back to empty values.

part of 'protocol.dart';

/// The steps of a delivery, in the order the engine runs them, by method.
const deliverySteps = {
  'merge': ['sync', 'checks', 'records', 'merge', 'prune'],
  'pr': ['sync', 'checks', 'records', 'push', 'pr', 'prune'],
};

/// A commit named by [v]: a sha, or an object with one (`sha`, `commit`, `merge`); null when none.
String? _commitOf(Object? v) {
  if (v is String) return v.isEmpty ? null : v;
  if (v is Map) {
    final m = v.cast<String, dynamic>();
    return _optText(m, 'sha') ?? _optText(m, 'commit') ?? _optText(m, 'merge');
  }
  return null;
}

// ---- Review minutes and capacity ----

/// Today's review capacity (UTC [day]): the minutes a person reviews a day, those used today, the
/// estimates of bricks waiting for a person or heading to one, what is left, and whether what
/// waits is more than what is left ([over]).
final class ReviewCapacity {
  const ReviewCapacity({
    this.day = '',
    this.minutesPerDay = defaultMinutesPerDay,
    this.reviewedTodayMin = 0,
    this.waitingMin = 0,
    this.leftMin = defaultMinutesPerDay,
    this.over = false,
  });
  factory ReviewCapacity.fromJson(Map<String, dynamic> j) {
    final perDay = (_optInt(j, 'minutes_per_day') ?? defaultMinutesPerDay).clamp(0, 1 << 30);
    final used = _int(j, 'reviewed_today_min');
    return ReviewCapacity(
      day: _str(j, 'day'),
      minutesPerDay: perDay,
      reviewedTodayMin: used,
      waitingMin: _int(j, 'waiting_min'),
      leftMin: _optInt(j, 'left_min') ?? (perDay - used).clamp(0, perDay),
      over: _bool(j, 'over'),
    );
  }

  /// `[review] minutes_per_day` when it is unset.
  static const defaultMinutesPerDay = 90;

  /// A capacity from [v], or null when it isn't an object.
  static ReviewCapacity? parse(Object? v) => v is Map ? ReviewCapacity.fromJson(v.cast<String, dynamic>()) : null;

  /// `2026-12-22` (UTC): the whole project's day, every run.
  final String day;

  /// The daily allowance; 0: no review time today.
  final int minutesPerDay;
  final int reviewedTodayMin, waitingMin, leftMin;
  final bool over;

  /// No review time today (`minutes_per_day = 0`).
  bool get none => minutesPerDay == 0;
}

/// The minutes a decided B-gate took, and where the figure came from: [source] `reported` (the
/// person said), `measured` (from the first `get_review` to the decision) or `estimate`.
final class GateReview {
  const GateReview({this.minutes, this.source = '', this.estimateMin});
  factory GateReview.fromJson(Map<String, dynamic> j) =>
      GateReview(minutes: _optInt(j, 'minutes'), source: _str(j, 'source'), estimateMin: _optInt(j, 'estimate_min'));

  /// A review from [v], or null when it isn't an object.
  static GateReview? parse(Object? v) => v is Map ? GateReview.fromJson(v.cast<String, dynamic>()) : null;

  final int? minutes;
  final String source;
  final int? estimateMin;
}

/// One decision a person made on a B-gate (`reviews.yaml`), with the minutes it took and how long
/// the brick waited for it.
final class ReviewRecord {
  const ReviewRecord({
    this.run = '',
    required this.brick,
    this.gate = '',
    this.decision = '',
    this.by = '',
    this.minutes,
    this.source = '',
    this.estimateMin,
    this.openedUnix,
    this.decidedUnix = 0,
    this.waitedSecs,
  });
  factory ReviewRecord.fromJson(Map<String, dynamic> j) => ReviewRecord(
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    gate: _str(j, 'gate'),
    decision: _str(j, 'decision'),
    by: _str(j, 'by'),
    minutes: _optInt(j, 'minutes'),
    source: _str(j, 'source'),
    estimateMin: _optInt(j, 'estimate_min'),
    openedUnix: _optInt(j, 'opened_unix'),
    decidedUnix: _int(j, 'decided_unix'),
    waitedSecs: _optInt(j, 'waited_secs'),
  );
  final String run, brick, gate, decision, by;
  final int? minutes;

  /// `reported`, `measured` or `estimate`.
  final String source;
  final int? estimateMin, openedUnix;
  final int decidedUnix;
  final int? waitedSecs;
}

// ---- Metrics and the run report ----

/// One brick's result in a run (`metrics.yaml`): whether it passed first time, its attempts and
/// reworks, the route it started on and ended on, what it cost and took against its estimate,
/// review minutes, touch-set violations, and whether a defect escaped it.
final class BrickMetrics {
  const BrickMetrics({
    required this.brick,
    this.title = '',
    this.kind = '',
    this.risk = '',
    this.state = '',
    this.firstPass = false,
    this.attempts = 0,
    this.rework = 0,
    this.startRoute,
    this.route,
    this.model,
    this.failedOn = const [],
    this.escalated = false,
    this.costUsd,
    this.estimateUsd,
    this.turns,
    this.estimateTurns,
    this.reviewMin,
    this.estimateReviewMin,
    this.gateWaitSecs,
    this.touchSetViolations = 0,
    this.escaped = false,
    this.sameModelReview = false,
    this.unpriced = false,
  });
  factory BrickMetrics.fromJson(Map<String, dynamic> j) => BrickMetrics(
    brick: _str(j, 'brick'),
    title: _str(j, 'title'),
    kind: _str(j, 'kind'),
    risk: _str(j, 'risk'),
    state: _str(j, 'state'),
    firstPass: _bool(j, 'first_pass'),
    attempts: _int(j, 'attempts'),
    rework: _int(j, 'rework'),
    startRoute: _optText(j, 'start_route'),
    route: _optText(j, 'route'),
    model: _optText(j, 'model'),
    failedOn: _textList(j['failed_on']),
    escalated: _bool(j, 'escalated'),
    costUsd: _optDouble(j, 'cost_usd'),
    estimateUsd: _optDouble(j, 'estimate_usd'),
    turns: _optInt(j, 'turns'),
    estimateTurns: _optInt(j, 'estimate_turns'),
    reviewMin: _optInt(j, 'review_min'),
    estimateReviewMin: _optInt(j, 'estimate_review_min'),
    gateWaitSecs: _optInt(j, 'gate_wait_secs'),
    touchSetViolations: _int(j, 'touch_set_violations'),
    escaped: _bool(j, 'escaped'),
    sameModelReview: _bool(j, 'same_model_review'),
    unpriced: _bool(j, 'unpriced'),
  );
  final String brick, title, kind, risk, state;

  /// Done on its first attempt, never sent back or reworked.
  final bool firstPass;
  final int attempts, rework;
  final String? startRoute, route, model;

  /// Routes an attempt failed verification or a limit on.
  final List<String> failedOn;
  final bool escalated;
  final double? costUsd, estimateUsd;
  final int? turns, estimateTurns, reviewMin, estimateReviewMin, gateWaitSecs;
  final int touchSetViolations;

  /// A later plan brick follows it, or it was sent back at `approve_after`.
  final bool escaped;
  final bool sameModelReview, unpriced;

  /// It moved to another route on the way.
  bool get changedRoute => startRoute != null && route != null && startRoute != route;
}

/// A run's totals (`metrics.yaml` `totals`): how many bricks ended how, first-pass yield, attempts,
/// cost and review minutes against their estimates, escapes, touch-set violations, who spent what,
/// and how long it took.
final class RunTotals {
  const RunTotals({
    this.bricks = 0,
    this.done = 0,
    this.blocked = 0,
    this.skipped = 0,
    this.firstPassYield,
    this.attempts = 0,
    this.costUsd,
    this.estimateUsd,
    this.costRatio,
    this.reviewMin,
    this.estimateReviewMin,
    this.reviewRatio,
    this.escaped = 0,
    this.escapeRate,
    this.touchSetViolations = 0,
    this.gateWaitSecs,
    this.builderUsd,
    this.verifierUsd,
    this.coordinatorUsd,
    this.plannerUsd,
    this.secs,
    this.unpriced = false,
  });
  factory RunTotals.fromJson(Map<String, dynamic>? j) => j == null
      ? const RunTotals()
      : RunTotals(
          bricks: _int(j, 'bricks'),
          done: _int(j, 'done'),
          blocked: _int(j, 'blocked'),
          skipped: _int(j, 'skipped'),
          firstPassYield: _optDouble(j, 'first_pass_yield'),
          attempts: _int(j, 'attempts'),
          costUsd: _optDouble(j, 'cost_usd'),
          estimateUsd: _optDouble(j, 'estimate_usd'),
          costRatio: _optDouble(j, 'cost_ratio'),
          reviewMin: _optInt(j, 'review_min'),
          estimateReviewMin: _optInt(j, 'estimate_review_min'),
          reviewRatio: _optDouble(j, 'review_ratio'),
          escaped: _int(j, 'escaped'),
          escapeRate: _optDouble(j, 'escape_rate'),
          touchSetViolations: _int(j, 'touch_set_violations'),
          gateWaitSecs: _optInt(j, 'gate_wait_secs'),
          builderUsd: _optDouble(j, 'builder_usd'),
          verifierUsd: _optDouble(j, 'verifier_usd'),
          coordinatorUsd: _optDouble(j, 'coordinator_usd'),
          plannerUsd: _optDouble(j, 'planner_usd'),
          secs: _optInt(j, 'secs'),
          unpriced: _bool(j, 'unpriced'),
        );
  final int bricks, done, blocked, skipped;

  /// First-pass bricks over done bricks, 0 to 1; null with none done.
  final double? firstPassYield;
  final int attempts;
  final double? costUsd, estimateUsd, costRatio;
  final int? reviewMin, estimateReviewMin;
  final double? reviewRatio;
  final int escaped;
  final double? escapeRate;
  final int touchSetViolations;
  final int? gateWaitSecs;
  final double? builderUsd, verifierUsd, coordinatorUsd, plannerUsd;
  final int? secs;
  final bool unpriced;

  /// Cost over estimate, as sent or worked out.
  double? get costVsEstimate =>
      costRatio ?? (costUsd != null && (estimateUsd ?? 0) > 0 ? costUsd! / estimateUsd! : null);

  /// Review minutes over their estimate, as sent or worked out.
  double? get reviewVsEstimate =>
      reviewRatio ?? (reviewMin != null && (estimateReviewMin ?? 0) > 0 ? reviewMin! / estimateReviewMin! : null);
}

/// A run's metrics (`metrics.yaml`, `run_metrics: 1`): per brick and for the run.
final class RunMetrics {
  const RunMetrics({
    this.schema = 1,
    this.run = '',
    this.status = '',
    this.planRev,
    this.assignRev,
    this.bricks = const [],
    this.totals = const RunTotals(),
    this.createdUnix = 0,
  });
  factory RunMetrics.fromJson(Map<String, dynamic> j) => RunMetrics(
    schema: _optInt(j, 'run_metrics') ?? 1,
    run: _str(j, 'run'),
    status: _str(j, 'status'),
    planRev: _optInt(j, 'plan_rev'),
    assignRev: _optInt(j, 'assign_rev'),
    bricks: [for (final b in _objects(j, 'bricks')) BrickMetrics.fromJson(b)],
    totals: RunTotals.fromJson(_objectOrNull(j, 'totals')),
    createdUnix: _int(j, 'created_unix'),
  );

  /// Metrics from [v], or null when it isn't an object.
  static RunMetrics? parse(Object? v) => v is Map ? RunMetrics.fromJson(v.cast<String, dynamic>()) : null;

  final int schema;
  final String run, status;
  final int? planRev, assignRev;
  final List<BrickMetrics> bricks;
  final RunTotals totals;
  final int createdUnix;

  /// The metrics of [brick], if it is in the run.
  BrickMetrics? brick(String brick) => bricks.where((b) => b.brick == brick).firstOrNull;
}

/// The planner's metered calls in a run (a send-back, A30).
final class RunPlanner {
  const RunPlanner({this.calls = 0, this.costUsd, this.unpriced = false});
  factory RunPlanner.fromJson(Map<String, dynamic>? j) => j == null
      ? const RunPlanner()
      : RunPlanner(calls: _int(j, 'calls'), costUsd: _optDouble(j, 'cost_usd'), unpriced: _bool(j, 'unpriced'));
  final int calls;
  final double? costUsd;
  final bool unpriced;
}

// ---- G4 Delivery ----

/// A way to deliver the run: [method] `pr` or `merge`, whether it can be used now, whether the
/// engine recommends it, and why (or why not).
final class DeliveryOption {
  const DeliveryOption({required this.method, this.available = false, this.recommended = false, this.reason = ''});
  factory DeliveryOption.fromJson(Map<String, dynamic> j) => DeliveryOption(
    method: _str(j, 'method'),
    available: _bool(j, 'available'),
    recommended: _bool(j, 'recommended'),
    reason: _str(j, 'reason'),
  );
  final String method;
  final bool available, recommended;
  final String reason;
}

/// Where the run would be pushed: the remote, its URL, whether it is on GitHub, and [gh]
/// (`missing`, `signed_out`, `signed_in`).
final class DeliveryHosting {
  const DeliveryHosting({this.remote = '', this.url = '', this.github = false, this.gh = ''});
  factory DeliveryHosting.fromJson(Map<String, dynamic> j) =>
      DeliveryHosting(remote: _str(j, 'remote'), url: _str(j, 'url'), github: _bool(j, 'github'), gh: _str(j, 'gh'));
  final String remote, url;
  final bool github;
  final String gh;
}

/// Auto-delivery: whether it is on, whether this run qualifies, and why (not).
final class DeliveryAuto {
  const DeliveryAuto({this.enabled = false, this.eligible = false, this.reasons = const []});
  factory DeliveryAuto.fromJson(Map<String, dynamic>? j) => j == null
      ? const DeliveryAuto()
      : DeliveryAuto(enabled: _bool(j, 'enabled'), eligible: _bool(j, 'eligible'), reasons: _textList(j['reasons']));
  final bool enabled, eligible;
  final List<String> reasons;
}

/// One step of a delivery as it ended: [step] `sync`, `checks`, `records`, `merge`, `push`, `pr`
/// or `prune`, whether it went well, and what it did.
final class DeliveryStep {
  const DeliveryStep({required this.step, this.ok = false, this.note = '', this.unix = 0});
  factory DeliveryStep.fromJson(Map<String, dynamic> j) =>
      DeliveryStep(step: _str(j, 'step'), ok: _bool(j, 'ok'), note: _str(j, 'note'), unix: _int(j, 'unix'));

  /// A step from [v], or null when it isn't an object.
  static DeliveryStep? parse(Object? v) => v is Map ? DeliveryStep.fromJson(v.cast<String, dynamic>()) : null;

  final String step;
  final bool ok;
  final String note;
  final int unix;
}

/// Bringing the run branch up to date with its target: whether the target moved, its head now,
/// the merge into the run branch, and the files that conflicted.
final class DeliverySync {
  const DeliverySync({this.moved = false, this.targetHead, this.merge, this.conflicts = const []});
  factory DeliverySync.fromJson(Map<String, dynamic> j) => DeliverySync(
    moved: _bool(j, 'moved'),
    targetHead: _optText(j, 'target_head'),
    merge: _commitOf(j['merge']),
    conflicts: _textList(j['conflicts']),
  );
  final bool moved;
  final String? targetHead, merge;
  final List<String> conflicts;
}

/// The run branch pushed to a remote.
final class DeliveryPush {
  const DeliveryPush({this.remote = '', this.branch = ''});
  factory DeliveryPush.fromJson(Map<String, dynamic> j) =>
      DeliveryPush(remote: _str(j, 'remote'), branch: _str(j, 'branch'));
  final String remote, branch;
}

/// The pull request opened for the run.
final class DeliveryPr {
  const DeliveryPr({this.number, this.url = '', this.title = '', this.draft = false});
  factory DeliveryPr.fromJson(Map<String, dynamic> j) =>
      DeliveryPr(number: _optInt(j, 'number'), url: _str(j, 'url'), title: _str(j, 'title'), draft: _bool(j, 'draft'));
  final int? number;
  final String url, title;
  final bool draft;
}

/// A branch kept after delivery, and why.
final class KeptBranch {
  const KeptBranch({this.branch = '', this.reason = ''});
  factory KeptBranch.fromJson(Map<String, dynamic> j) =>
      KeptBranch(branch: _str(j, 'branch'), reason: _str(j, 'reason'));
  final String branch, reason;
}

/// What was cleaned up after delivery: worktrees removed, brick branches deleted, and those kept.
final class DeliveryPruned {
  const DeliveryPruned({this.worktrees = 0, this.branches = const [], this.kept = const []});
  factory DeliveryPruned.fromJson(Map<String, dynamic> j) => DeliveryPruned(
    worktrees: _int(j, 'worktrees'),
    branches: _textList(j['branches']),
    kept: [for (final k in _objects(j, 'kept')) KeptBranch.fromJson(k)],
  );
  final int worktrees;
  final List<String> branches;
  final List<KeptBranch> kept;
}

/// G4 for a run that ended `done` (`delivery` in the run object): [status] `awaiting`, `held`,
/// `delivering`, `delivered`, `conflict` or `failed`; the target and run branch; the options and
/// where it would be pushed; auto-delivery; what a person decided; each step as it ended; and the
/// result: the merge commit on the target, or the pushed branch and the pull request.
final class RunDelivery {
  const RunDelivery({
    this.status = 'awaiting',
    this.target = '',
    this.branch = '',
    this.options = const [],
    this.hosting,
    this.auto = const DeliveryAuto(),
    this.method,
    this.by,
    this.automatic = false,
    this.decidedUnix,
    this.comment = '',
    this.steps = const [],
    this.sync,
    this.checks = const [],
    this.records,
    this.merge,
    this.push,
    this.pr,
    this.pruned,
    this.error,
  });
  factory RunDelivery.fromJson(Map<String, dynamic> j) => RunDelivery(
    status: _str(j, 'status', 'awaiting'),
    target: _str(j, 'target'),
    branch: _str(j, 'branch'),
    options: [for (final o in _objects(j, 'options')) DeliveryOption.fromJson(o)],
    hosting: _objOrNull(j, 'hosting', DeliveryHosting.fromJson),
    auto: DeliveryAuto.fromJson(_objectOrNull(j, 'auto')),
    method: _optText(j, 'method'),
    by: _optText(j, 'by'),
    automatic: _bool(j, 'automatic'),
    decidedUnix: _optInt(j, 'decided_unix'),
    comment: _str(j, 'comment'),
    steps: [for (final s in _objects(j, 'steps')) DeliveryStep.fromJson(s)],
    sync: _objOrNull(j, 'sync', DeliverySync.fromJson),
    checks: [for (final c in _objects(j, 'checks')) CheckResult.fromJson(c)],
    records: _commitOf(j['records']),
    merge: _commitOf(j['merge']),
    push: _objOrNull(j, 'push', DeliveryPush.fromJson),
    pr: _objOrNull(j, 'pr', DeliveryPr.fromJson),
    pruned: _objOrNull(j, 'pruned', DeliveryPruned.fromJson),
    error: _optText(j, 'error'),
  );

  /// A delivery from [v], or null when there is none (`delivery: null`).
  static RunDelivery? parse(Object? v) => v is Map ? RunDelivery.fromJson(v.cast<String, dynamic>()) : null;

  final String status, target, branch;
  final List<DeliveryOption> options;
  final DeliveryHosting? hosting;
  final DeliveryAuto auto;

  /// `pr` or `merge`, once decided.
  final String? method, by;

  /// Auto-delivery decided it ([by] is `policy:auto-delivery`).
  final bool automatic;
  final int? decidedUnix;

  /// The note of the decision (`decide_delivery`'s `comment`).
  final String comment;
  final List<DeliveryStep> steps;
  final DeliverySync? sync;
  final List<CheckResult> checks;

  /// The commit on the run branch with the run's records.
  final String? records;

  /// The delivery's merge commit on the target (method `merge`).
  final String? merge;
  final DeliveryPush? push;
  final DeliveryPr? pr;
  final DeliveryPruned? pruned;
  final String? error;

  /// A person can decide now: `pr`, `merge` or `hold`.
  bool get decidable => status == 'awaiting' || status == 'held' || status == 'conflict' || status == 'failed';
  bool get delivering => status == 'delivering';
  bool get delivered => status == 'delivered';

  /// The option of [method], if the engine offers it.
  DeliveryOption? option(String method) => options.where((o) => o.method == method).firstOrNull;

  /// The option the engine recommends and that can be used, else the first that can.
  DeliveryOption? get recommended =>
      options.where((o) => o.available && o.recommended).firstOrNull ?? options.where((o) => o.available).firstOrNull;

  /// The step [step] as it ended, if it did.
  DeliveryStep? stepOf(String step) => steps.where((s) => s.step == step).lastOrNull;
}

// ---- Messages ----

/// G4 of [run]: the reply to `get_delivery`, or pushed as it moves ([change] `opened`, `decided`,
/// `step` with the [step] that just ended, `held`, `delivered`, `conflict`, `failed`). [delivery]
/// is the whole object, or null when the run has no G4.
final class DeliveryMessage extends EngineMessage {
  const DeliveryMessage({this.req, this.run = '', this.delivery, this.change, this.step, this.liveSeq});
  @override
  final String? req;
  final String run;
  final RunDelivery? delivery;
  final String? change;
  final DeliveryStep? step;

  /// Its number in a waves run's live log.
  final int? liveSeq;
}

/// Reply to `get_run_report`: the run's metrics (null before it ended), `report.md` and its path.
final class RunReportMessage extends EngineMessage {
  const RunReportMessage({this.req, this.run = '', this.metrics, this.markdown = '', this.path = ''});
  @override
  final String? req;
  final String run;
  final RunMetrics? metrics;
  final String markdown, path;
}

/// Reply to `get_review`: the brick run, the gate waiting (null when none), its contract, the
/// evidence pack, the diff, today's capacity, and when this gate's review was first opened.
final class ReviewMessage extends EngineMessage {
  const ReviewMessage({
    this.req,
    this.run = '',
    required this.brick,
    this.gate,
    this.contract,
    this.evidence,
    this.diff = '',
    this.capacity,
    this.openedUnix,
  });
  @override
  final String? req;
  final String run;
  final BrickRun brick;
  final BrickGate? gate;
  final PlanNode? contract;
  final EvidencePack? evidence;
  final String diff;
  final ReviewCapacity? capacity;
  final int? openedUnix;
}

/// Reply to `list_reviews`: the decisions people made on B-gates, newest first, and today's capacity.
final class ReviewsMessage extends EngineMessage {
  const ReviewsMessage({this.req, this.items = const [], this.capacity});
  @override
  final String? req;
  final List<ReviewRecord> items;
  final ReviewCapacity? capacity;
}

/// Parses the delivery message [type], or returns null when it isn't one.
EngineMessage? _deliveryMessage(String type, Map<String, dynamic> j) => switch (type) {
  'delivery' => DeliveryMessage(
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    delivery: RunDelivery.parse(j['delivery']),
    change: _optText(j, 'change'),
    step: DeliveryStep.parse(j['step']),
    liveSeq: _liveSeq(j),
  ),
  'run_report' => RunReportMessage(
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    metrics: RunMetrics.parse(j['metrics']),
    markdown: _str(j, 'markdown'),
    path: _str(j, 'path'),
  ),
  'review' => ReviewMessage(
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    brick: j['brick'] is Map ? BrickRun.fromJson(_object(j, 'brick')) : BrickRun(brick: _str(j, 'brick')),
    gate: _objOrNull(j, 'gate', BrickGate.fromJson),
    contract: j['contract'] is Map ? PlanNode.fromJson(_object(j, 'contract')) : null,
    evidence: j['evidence'] is Map ? EvidencePack.fromJson(_object(j, 'evidence')) : null,
    diff: _str(j, 'diff'),
    capacity: ReviewCapacity.parse(j['capacity']),
    openedUnix: _optInt(j, 'opened_unix'),
  ),
  'reviews' => ReviewsMessage(
    req: _optStr(j, 'req'),
    items: [for (final i in _objects(j, 'items')) ReviewRecord.fromJson(i)],
    capacity: ReviewCapacity.parse(j['capacity']),
  ),
  _ => null,
};
