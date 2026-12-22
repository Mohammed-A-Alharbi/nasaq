// Waves runs (Al-Munassiq, the coordinator; execution.md §3.1, M9): a whole plan or several bricks
// built in waves with parallel builders, integrated into the run branch in dependency order, with
// the budget metered and the run hosted by the engine service so a closed window never stops it
// (engine-protocol.md, "Waves and the coordinator"). Parsing is tolerant like the rest of the
// protocol: unknown fields are ignored and missing ones fall back to empty values; a shortened
// object keeps what was known before ([RunBudget.fromJson] with a base).

part of 'protocol.dart';

/// The `live_seq` of a run message, or null outside a waves run's live log.
int? _liveSeq(Map<String, dynamic> j) => _optInt(j, 'live_seq');

/// A value of [j] at [k] when present, else [base].
T _keep<T>(Map<String, dynamic> j, String k, T base, T Function() read) => j.containsKey(k) ? read() : base;

// ---- The run, in waves mode ----

/// A wave of the run: [kind] `parallel` or `serial`, its bricks, and its [status] (`pending`,
/// `active`, `done`).
final class RunWave {
  const RunWave({required this.id, this.kind = 'parallel', this.bricks = const [], this.status = 'pending'});
  factory RunWave.fromJson(Map<String, dynamic> j) => RunWave(
    id: _str(j, 'id'),
    kind: _str(j, 'kind', 'parallel'),
    bricks: _textList(j['bricks']),
    status: _str(j, 'status', 'pending'),
  );

  /// `W1`.
  final String id;
  final String kind;
  final List<String> bricks;
  final String status;

  bool get parallel => kind == 'parallel';
  bool get active => status == 'active';
  bool get done => status == 'done';
}

/// One parallel builder: the brick it builds now ([brick] null when free) and since when.
final class RunLane {
  const RunLane({required this.lane, this.brick, this.sinceUnix});
  factory RunLane.fromJson(Map<String, dynamic> j) =>
      RunLane(lane: _int(j, 'lane'), brick: _optText(j, 'brick'), sinceUnix: _optInt(j, 'since_unix'));
  final int lane;
  final String? brick;
  final int? sinceUnix;

  bool get free => brick == null;
}

/// A person raised the run's cap.
final class RunBudgetRaise {
  const RunBudgetRaise({this.from, this.to, this.by = '', this.unix = 0});
  factory RunBudgetRaise.fromJson(Map<String, dynamic> j) =>
      RunBudgetRaise(from: _optDouble(j, 'from'), to: _optDouble(j, 'to'), by: _str(j, 'by'), unix: _int(j, 'unix'));
  final double? from, to;
  final String by;
  final int unix;
}

/// The run's budget: the cap, what was spent (and what attempts still running have spent), the
/// thresholds where no new brick starts ([pauseAt], 80 %) and where running builders stop
/// ([stopAt], 100 %), and what a person decided.
final class RunBudget {
  const RunBudget({
    this.capUsd,
    this.spentUsd = 0,
    this.liveUsd = 0,
    this.ratio,
    this.pauseAt = 0.8,
    this.stopAt = 1.0,
    this.state = 'ok',
    this.acknowledged = false,
    this.cheapOnly = false,
    this.raised = const [],
  });

  /// The budget in [j]; fields it leaves out keep their value in [base] (a shortened message).
  factory RunBudget.fromJson(Map<String, dynamic> j, [RunBudget base = const RunBudget()]) => RunBudget(
    capUsd: _keep(j, 'cap_usd', base.capUsd, () => _optDouble(j, 'cap_usd')),
    spentUsd: _keep(j, 'spent_usd', base.spentUsd, () => _optDouble(j, 'spent_usd') ?? 0),
    liveUsd: _keep(j, 'live_usd', base.liveUsd, () => _optDouble(j, 'live_usd') ?? 0),
    ratio: _keep(j, 'ratio', base.ratio, () => _optDouble(j, 'ratio')),
    pauseAt: _keep(j, 'pause_at', base.pauseAt, () => _optDouble(j, 'pause_at') ?? 0.8),
    stopAt: _keep(j, 'stop_at', base.stopAt, () => _optDouble(j, 'stop_at') ?? 1.0),
    state: _keep(j, 'state', base.state, () => _str(j, 'state', 'ok')),
    acknowledged: _keep(j, 'acknowledged', base.acknowledged, () => _bool(j, 'acknowledged')),
    cheapOnly: _keep(j, 'cheap_only', base.cheapOnly, () => _bool(j, 'cheap_only')),
    raised: _keep(j, 'raised', base.raised, () => [for (final r in _objects(j, 'raised')) RunBudgetRaise.fromJson(r)]),
  );

  /// A budget from [v] over [base], or [base] when [v] isn't an object.
  static RunBudget? parse(Object? v, [RunBudget? base]) =>
      v is Map ? RunBudget.fromJson(v.cast<String, dynamic>(), base ?? const RunBudget()) : base;

  final double? capUsd;
  final double spentUsd, liveUsd;
  final double? ratio;
  final double pauseAt, stopAt;

  /// `ok`, `paused` (80 % reached) or `exhausted` (100 % reached).
  final String state;
  final bool acknowledged, cheapOnly;
  final List<RunBudgetRaise> raised;

  /// What was spent of the cap, 0 to 1 and beyond; null without a cap.
  double? get fraction {
    if (ratio != null) return ratio;
    final cap = capUsd;
    return cap == null || cap <= 0 ? null : (spentUsd + liveUsd) / cap;
  }

  /// The dollars at which no new brick starts.
  double? get pauseAtUsd => capUsd == null ? null : capUsd! * pauseAt;

  bool get paused => state == 'paused';
  bool get exhausted => state == 'exhausted';
}

/// Review capacity: the minutes a person reviews a day, those used today and those waiting, and
/// the bricks held back because their review wouldn't fit today.
final class RunReviewCapacity {
  const RunReviewCapacity({this.minutesPerDay, this.reviewedTodayMin = 0, this.waitingMin = 0, this.held = const []});
  factory RunReviewCapacity.fromJson(Map<String, dynamic>? j) => j == null
      ? const RunReviewCapacity()
      : RunReviewCapacity(
          minutesPerDay: _optInt(j, 'minutes_per_day'),
          reviewedTodayMin: _int(j, 'reviewed_today_min'),
          waitingMin: _int(j, 'waiting_min'),
          held: _textList(j['held']),
        );
  final int? minutesPerDay;
  final int reviewedTodayMin, waitingMin;
  final List<String> held;

  /// The minutes still free today; null without a daily figure.
  int? get freeMin => minutesPerDay == null ? null : (minutesPerDay! - reviewedTodayMin - waitingMin);
}

/// The coordinator model asked for judgement calls (none for XS–S plans): its route, model, how
/// many calls it made and their cost, and why there is none.
final class RunCoordinator {
  const RunCoordinator({this.route, this.model, this.calls = 0, this.costUsd, this.reason});
  factory RunCoordinator.fromJson(Map<String, dynamic>? j) => j == null
      ? const RunCoordinator()
      : RunCoordinator(
          route: _optText(j, 'route'),
          model: _optText(j, 'model'),
          calls: _int(j, 'calls'),
          costUsd: _optDouble(j, 'cost_usd'),
          reason: _optText(j, 'reason'),
        );
  final String? route, model;
  final int calls;
  final double? costUsd;
  final String? reason;

  bool get hasModel => model != null && model!.isNotEmpty;
}

/// The process that advances a waves run: [kind] `service` (the engine service), `engine` (a
/// `serve --stdio` engine) or `terminal`; [alive] false when it died and nobody has taken over.
final class RunHost {
  const RunHost({this.kind = '', this.pid, this.sinceUnix, this.alive = true});
  factory RunHost.fromJson(Map<String, dynamic> j) => RunHost(
    kind: _str(j, 'kind'),
    pid: _optInt(j, 'pid'),
    sinceUnix: _optInt(j, 'since_unix'),
    alive: j['alive'] is bool ? j['alive'] as bool : true,
  );

  /// A host from [v], or null when there is none.
  static RunHost? parse(Object? v) => v is Map ? RunHost.fromJson(v.cast<String, dynamic>()) : null;

  final String kind;
  final int? pid, sinceUnix;
  final bool alive;

  bool get service => kind == 'service';
}

/// Integration into the run branch: the brick merging now, the queue, how many merged and how
/// many conflicts there were.
final class RunIntegrationState {
  const RunIntegrationState({this.merging, this.queue = const [], this.merged = 0, this.conflicts = 0});
  factory RunIntegrationState.fromJson(Map<String, dynamic>? j) => j == null
      ? const RunIntegrationState()
      : RunIntegrationState(
          merging: _optText(j, 'merging'),
          queue: _textList(j['queue']),
          merged: _int(j, 'merged'),
          conflicts: _int(j, 'conflicts'),
        );
  final String? merging;
  final List<String> queue;
  final int merged, conflicts;
}

/// A brick left out of the run, and why (assigned to a person, below autonomy 2, or depending on
/// one of those).
final class ExcludedBrick {
  const ExcludedBrick({required this.brick, this.reason = ''});
  factory ExcludedBrick.fromJson(Map<String, dynamic> j) =>
      ExcludedBrick(brick: _str(j, 'brick'), reason: _str(j, 'reason'));
  final String brick, reason;
}

/// A blocked brick sent back to the planner, and the plan proposal it became.
final class RunSendBackRef {
  const RunSendBackRef({required this.brick, this.proposal, this.unix = 0});
  factory RunSendBackRef.fromJson(Map<String, dynamic> j) =>
      RunSendBackRef(brick: _str(j, 'brick'), proposal: _optText(j, 'proposal'), unix: _int(j, 'unix'));
  final String brick;
  final String? proposal;
  final int unix;
}

/// The run's durable journal: how many records it holds and how often the run was recovered.
final class RunJournalInfo {
  const RunJournalInfo({this.records = 0, this.recoveries = 0});
  factory RunJournalInfo.fromJson(Map<String, dynamic>? j) => j == null
      ? const RunJournalInfo()
      : RunJournalInfo(records: _int(j, 'records'), recoveries: _int(j, 'recoveries'));
  final int records, recoveries;
}

/// Why no new brick starts: [reason] `person`, `budget_80`, `budget_100` or `provider`, who paused
/// it (`code` or a person), a note, and the [options] a person has.
final class RunPause {
  const RunPause({this.reason = 'person', this.by = '', this.note = '', this.options = const [], this.unix = 0});
  factory RunPause.fromJson(Map<String, dynamic> j) => RunPause(
    reason: _str(j, 'reason', 'person'),
    by: _str(j, 'by'),
    note: _str(j, 'note'),
    options: _textList(j['options']),
    unix: _int(j, 'unix'),
  );

  /// A pause from [v], or null when there is none.
  static RunPause? parse(Object? v) => v is Map ? RunPause.fromJson(v.cast<String, dynamic>()) : null;

  final String reason, by, note;
  final List<String> options;
  final int unix;

  /// A budget threshold paused it: a person decides with `decide_run_budget` (or `run_resume` at 80 %).
  bool get budget => reason == 'budget_80' || reason == 'budget_100';

  /// The cap is spent: only `decide_run_budget` continues.
  bool get exhausted => reason == 'budget_100';
}

// ---- A brick run, in waves mode ----

/// The brick an integration brick resolves, and the conflicting files that are its touch set.
final class BrickIntegrates {
  const BrickIntegrates({required this.brick, this.files = const []});
  factory BrickIntegrates.fromJson(Map<String, dynamic> j) =>
      BrickIntegrates(brick: _str(j, 'brick'), files: _textList(j['files']));
  final String brick;
  final List<String> files;
}

/// A brick's way into the run branch: [status] `queued`, `merging`, `merged` or `conflict`, the
/// conflicting files and how many conflicts it had.
final class BrickIntegration {
  const BrickIntegration({this.status = 'queued', this.files = const [], this.conflicts = 0, this.unix = 0});
  factory BrickIntegration.fromJson(Map<String, dynamic> j) => BrickIntegration(
    status: _str(j, 'status', 'queued'),
    files: _textList(j['files']),
    conflicts: _int(j, 'conflicts'),
    unix: _int(j, 'unix'),
  );
  final String status;
  final List<String> files;
  final int conflicts, unix;
}

/// An attempt that rebases the brick onto the run branch and resolves the conflict.
final class BrickRebase {
  const BrickRebase({this.fromBase, this.fromHead, this.onto, this.files = const []});
  factory BrickRebase.fromJson(Map<String, dynamic> j) => BrickRebase(
    fromBase: _optText(j, 'from_base'),
    fromHead: _optText(j, 'from_head'),
    onto: _optText(j, 'onto'),
    files: _textList(j['files']),
  );
  final String? fromBase, fromHead, onto;
  final List<String> files;
}

/// A failed attempt and what the failure policy did: [kind] `transient`, `provider`,
/// `verification`, `limit`, `interrupted` or `budget`; [action] `retry`, `fallback`, `escalate`,
/// `blocked`, `send_back` or `again`.
final class BrickFailure {
  const BrickFailure({this.attempt = 0, this.kind = '', this.model, this.error = '', this.action = '', this.unix = 0});
  factory BrickFailure.fromJson(Map<String, dynamic> j) => BrickFailure(
    attempt: _int(j, 'attempt'),
    kind: _str(j, 'kind'),
    model: _optText(j, 'model'),
    error: _str(j, 'error'),
    action: _str(j, 'action'),
    unix: _int(j, 'unix'),
  );
  final int attempt;
  final String kind;
  final String? model;
  final String error, action;
  final int unix;
}

/// A brick moved one route up after repeated failures.
final class BrickEscalation {
  const BrickEscalation({this.fromRoute, this.toRoute, this.model, this.afterFailures});
  factory BrickEscalation.fromJson(Map<String, dynamic> j) => BrickEscalation(
    fromRoute: _optText(j, 'from_route'),
    toRoute: _optText(j, 'to_route'),
    model: _optText(j, 'model'),
    afterFailures: _optInt(j, 'after_failures'),
  );
  final String? fromRoute, toRoute, model;
  final int? afterFailures;
}

/// A brick sent back to the planner, and the proposal it became.
final class BrickSentBack {
  const BrickSentBack({this.proposal, this.unix = 0});
  factory BrickSentBack.fromJson(Map<String, dynamic> j) =>
      BrickSentBack(proposal: _optText(j, 'proposal'), unix: _int(j, 'unix'));
  final String? proposal;
  final int unix;
}

T? _objOrNull<T>(Map<String, dynamic> j, String k, T Function(Map<String, dynamic>) read) {
  final v = j[k];
  return v is Map ? read(v.cast<String, dynamic>()) : null;
}

// ---- Starting a waves run ----

/// A brick of a waves run's dry run: its wave, whether it can start, and what it would do.
final class PreflightBrick {
  const PreflightBrick({
    required this.brick,
    this.title = '',
    this.wave = '',
    this.ok = true,
    this.problems = const [],
    this.builder = const BrickBuilder(),
    this.verifier = const BrickVerifier(),
    this.gates = const [],
    this.limits = const BrickLimits(),
    this.estimateUsd,
  });
  factory PreflightBrick.fromJson(Map<String, dynamic> j) => PreflightBrick(
    brick: _str(j, 'brick'),
    title: _str(j, 'title'),
    wave: _str(j, 'wave'),
    ok: j['ok'] is bool ? j['ok'] as bool : true,
    problems: _textList(j['problems']),
    builder: BrickBuilder.fromJson(_objectOrNull(j, 'builder')),
    verifier: BrickVerifier.fromJson(_objectOrNull(j, 'verifier')),
    gates: [for (final g in _objects(j, 'gates')) BrickGate.fromJson(g)],
    limits: BrickLimits.fromJson(_objectOrNull(j, 'limits')),
    estimateUsd: _optDouble(j, 'estimate_usd'),
  );
  final String brick, title, wave;
  final bool ok;
  final List<String> problems;
  final BrickBuilder builder;
  final BrickVerifier verifier;
  final List<BrickGate> gates;
  final BrickLimits limits;
  final double? estimateUsd;
}

/// The budget a waves run would start with: the cap, the estimate, and where it pauses and stops.
final class PreflightBudget {
  const PreflightBudget({this.capUsd, this.estimatedUsd, this.pauseAtUsd, this.stopAtUsd});
  factory PreflightBudget.fromJson(Map<String, dynamic>? j) => j == null
      ? const PreflightBudget()
      : PreflightBudget(
          capUsd: _optDouble(j, 'cap_usd'),
          estimatedUsd: _optDouble(j, 'estimated_usd'),
          pauseAtUsd: _optDouble(j, 'pause_at_usd'),
          stopAtUsd: _optDouble(j, 'stop_at_usd'),
        );
  final double? capUsd, estimatedUsd, pauseAtUsd, stopAtUsd;
}

// ---- Journal and graph ----

/// One record of the run's durable journal: written before a step runs ([phase] `start`) and
/// after it ends (`end`, with `detail.ok`); [n] is its line number from 1.
final class JournalRecord {
  const JournalRecord({
    this.n = 0,
    this.schema = 1,
    this.unix = 0,
    this.activity = '',
    this.phase = '',
    this.brick,
    this.key,
    this.detail = const {},
  });
  factory JournalRecord.fromJson(Map<String, dynamic> j) => JournalRecord(
    n: _int(j, 'n'),
    schema: _optInt(j, 'journal') ?? 1,
    unix: _int(j, 'unix'),
    activity: _str(j, 'activity'),
    phase: _str(j, 'phase'),
    brick: _optText(j, 'brick'),
    key: _optText(j, 'key'),
    detail: _objectOrNull(j, 'detail') ?? const {},
  );
  final int n, schema, unix;
  final String activity, phase;
  final String? brick, key;
  final Map<String, dynamic> detail;
}

/// A brick's branch in the Git graph: where it left the run branch, its commits, and its merge back.
final class GraphBrick {
  const GraphBrick({
    required this.brick,
    this.branch = '',
    this.base,
    this.head,
    this.state = '',
    this.merge,
    this.commits = const [],
  });
  factory GraphBrick.fromJson(Map<String, dynamic> j) => GraphBrick(
    brick: _str(j, 'brick'),
    branch: _str(j, 'branch'),
    base: _optText(j, 'base'),
    head: _optText(j, 'head'),
    state: _str(j, 'state'),
    merge: _optText(j, 'merge'),
    commits: [for (final c in _objects(j, 'commits')) EvidenceCommit.fromJson(c)],
  );
  final String brick, branch;
  final String? base, head;
  final String state;
  final String? merge;
  final List<EvidenceCommit> commits;
}

/// A merge commit on the run branch: the brick it merged and its parents (the run branch, then the
/// brick's head).
final class GraphMerge {
  const GraphMerge({required this.sha, this.brick = '', this.parents = const [], this.unix = 0});
  factory GraphMerge.fromJson(Map<String, dynamic> j) =>
      GraphMerge(sha: _str(j, 'sha'), brick: _str(j, 'brick'), parents: _textList(j['parents']), unix: _int(j, 'unix'));
  final String sha, brick;
  final List<String> parents;
  final int unix;
}

/// A brick a recovering host found cut off, and what it does: `again` (the attempt starts again
/// from its last checkpoint), `integrate` (verified, goes straight to integration) or `merged`
/// (the journaled merge was found in Git).
final class RecoveredBrick {
  const RecoveredBrick({required this.brick, this.state = '', this.attempt = 0, this.action = ''});
  factory RecoveredBrick.fromJson(Map<String, dynamic> j) => RecoveredBrick(
    brick: _str(j, 'brick'),
    state: _str(j, 'state'),
    attempt: _int(j, 'attempt'),
    action: _str(j, 'action'),
  );
  final String brick, state;
  final int attempt;
  final String action;
}

/// The first 7 characters of a sha.
String shortSha(String? sha) => sha == null ? '' : (sha.length > 7 ? sha.substring(0, 7) : sha).replaceAll('…', '');

// ---- Messages ----

/// Attached to a run: the full run, its host, the newest `live_seq` and how many messages follow
/// from `after`.
final class RunAttachedMessage extends EngineMessage {
  const RunAttachedMessage({this.req, this.run, this.raw, this.host, this.liveSeq = 0, this.replayed = 0});
  @override
  final String? req;
  final ExecutionRun? run;
  final Map<String, dynamic>? raw;
  final RunHost? host;
  final int liveSeq, replayed;
}

/// A wave became `active` or `done`.
final class RunWaveMessage extends EngineMessage {
  const RunWaveMessage({this.run = '', this.liveSeq, required this.wave});
  final String run;
  final int? liveSeq;
  final RunWave wave;
}

/// A lane was taken or freed.
final class RunLanesMessage extends EngineMessage {
  const RunLanesMessage({this.run = '', this.liveSeq, this.maxParallel, this.lanes = const []});
  final String run;
  final int? liveSeq, maxParallel;
  final List<RunLane> lanes;
}

/// A budget threshold was crossed ([threshold] `pause_80`, `stop_100`) or a person decided
/// (`raised`, `cheap_only`, `stop`); [rawBudget] folds a shortened budget into the known one.
final class RunBudgetMessage extends EngineMessage {
  const RunBudgetMessage({
    this.run = '',
    this.liveSeq,
    this.budget = const RunBudget(),
    this.rawBudget,
    this.threshold = '',
    this.options = const [],
    this.by = '',
  });
  final String run;
  final int? liveSeq;
  final RunBudget budget;
  final Map<String, dynamic>? rawBudget;
  final String threshold;
  final List<String> options;
  final String by;
}

/// One integration step of [brick] into the run branch: [step] `queued`, `merging`, `merged`,
/// `already_merged`, `conflict`, `rebase` or `integration_brick`, [by] `code` or `coordinator`.
final class RunIntegrationMessage extends EngineMessage {
  const RunIntegrationMessage({
    this.run = '',
    this.liveSeq,
    required this.brick,
    required this.step,
    this.into = '',
    this.merge,
    this.files = const [],
    this.integrationBrick,
    this.by = 'code',
    this.reason,
  });
  final String run;
  final int? liveSeq;
  final String brick, step, into;
  final String? merge;
  final List<String> files;
  final String? integrationBrick;
  final String by;
  final String? reason;

  bool get conflict => step == 'conflict';
}

/// The failure policy acted on [brick]'s [attempt].
final class RunFailureMessage extends EngineMessage {
  const RunFailureMessage({
    this.run = '',
    this.liveSeq,
    required this.brick,
    this.attempt = 0,
    this.kind = '',
    this.action = '',
    this.fromModel,
    this.toModel,
    this.error = '',
  });
  final String run;
  final int? liveSeq;
  final String brick;
  final int attempt;
  final String kind, action;
  final String? fromModel, toModel;
  final String error;
}

/// A judgement call ([question] `conflict`, `escalate`, `send_back`): the [options] code offered,
/// the [choice], and who chose: the coordinator model ([by] `coordinator`, [model]) or code's
/// default rule (`code`).
final class RunDecisionMessage extends EngineMessage {
  const RunDecisionMessage({
    this.run = '',
    this.liveSeq,
    this.brick,
    this.question = '',
    this.options = const [],
    this.choice = '',
    this.by = 'code',
    this.model,
    this.reason = '',
    this.costUsd,
  });
  final String run;
  final int? liveSeq;
  final String? brick;
  final String question;
  final List<String> options;
  final String choice, by;
  final String? model;
  final String reason;
  final double? costUsd;

  /// The coordinator model made this call (not code).
  bool get byModel => by == 'coordinator';
}

/// A host resumed the run after a crash, a kill or a reboot: the bricks it found cut off, the
/// merges it confirmed in Git, and the journal it read.
final class RunRecoveredMessage extends EngineMessage {
  const RunRecoveredMessage({
    this.run = '',
    this.liveSeq,
    this.host,
    this.interrupted = const [],
    this.mergesConfirmed = const [],
    this.journalRecords = 0,
  });
  final String run;
  final int? liveSeq;
  final RunHost? host;
  final List<RecoveredBrick> interrupted;
  final List<String> mergesConfirmed;
  final int journalRecords;
}

/// A blocked brick was sent back to the planner: the plan proposal it became ([proposal] null when
/// the planner failed, with [error]).
final class RunSendBackMessage extends EngineMessage {
  const RunSendBackMessage({
    this.run = '',
    this.liveSeq,
    required this.brick,
    this.proposal,
    this.instruction = '',
    this.error,
    this.costUsd,
  });
  final String run;
  final int? liveSeq;
  final String brick;
  final String? proposal;
  final String instruction;
  final String? error;

  /// The planner's call (M10), or null when unpriced.
  final double? costUsd;
}

/// Reply to `get_run_journal`.
final class RunJournalMessage extends EngineMessage {
  const RunJournalMessage({this.req, this.run = '', this.items = const [], this.total = 0});
  @override
  final String? req;
  final String run;
  final List<JournalRecord> items;
  final int total;
}

/// Reply to `get_run_graph`: the run branch from [base] to [head], each brick's branch, and the
/// merges on the run branch, oldest first.
final class RunGraphMessage extends EngineMessage {
  const RunGraphMessage({
    this.req,
    this.run = '',
    this.branch = '',
    this.base,
    this.head,
    this.bricks = const [],
    this.merges = const [],
  });
  @override
  final String? req;
  final String run, branch;
  final String? base, head;
  final List<GraphBrick> bricks;
  final List<GraphMerge> merges;

  /// The branch of [brick], if it is in the graph.
  GraphBrick? brick(String brick) => bricks.where((b) => b.brick == brick).firstOrNull;
}

/// Parses the waves message [type], or returns null when it isn't one.
EngineMessage? _wavesMessage(String type, Map<String, dynamic> j) => switch (type) {
  'run_attached' => RunAttachedMessage(
    req: _optStr(j, 'req'),
    run: j['run'] is Map ? ExecutionRun.fromJson(_object(j, 'run')) : null,
    raw: _objectOrNull(j, 'run'),
    host: RunHost.parse(j['host']),
    liveSeq: _int(j, 'live_seq'),
    replayed: _int(j, 'replayed'),
  ),
  'run_wave' => RunWaveMessage(run: _str(j, 'run'), liveSeq: _liveSeq(j), wave: RunWave.fromJson(_object(j, 'wave'))),
  'run_lanes' => RunLanesMessage(
    run: _str(j, 'run'),
    liveSeq: _liveSeq(j),
    maxParallel: _optInt(j, 'max_parallel'),
    lanes: [for (final l in _objects(j, 'lanes')) RunLane.fromJson(l)],
  ),
  'run_budget' => RunBudgetMessage(
    run: _str(j, 'run'),
    liveSeq: _liveSeq(j),
    budget: RunBudget.fromJson(_object(j, 'budget')),
    rawBudget: _objectOrNull(j, 'budget'),
    threshold: _str(j, 'threshold'),
    options: _textList(j['options']),
    by: _str(j, 'by'),
  ),
  'run_integration' => RunIntegrationMessage(
    run: _str(j, 'run'),
    liveSeq: _liveSeq(j),
    brick: _str(j, 'brick'),
    step: _str(j, 'step'),
    into: _str(j, 'into'),
    merge: _optText(j, 'merge'),
    files: _textList(j['files']),
    integrationBrick: _optText(j, 'integration_brick'),
    by: _str(j, 'by', 'code'),
    reason: _optText(j, 'reason'),
  ),
  'run_failure' => RunFailureMessage(
    run: _str(j, 'run'),
    liveSeq: _liveSeq(j),
    brick: _str(j, 'brick'),
    attempt: _int(j, 'attempt'),
    kind: _str(j, 'kind'),
    action: _str(j, 'action'),
    fromModel: _optText(j, 'from_model'),
    toModel: _optText(j, 'to_model'),
    error: _str(j, 'error'),
  ),
  'run_decision' => RunDecisionMessage(
    run: _str(j, 'run'),
    liveSeq: _liveSeq(j),
    brick: _optText(j, 'brick'),
    question: _str(j, 'question'),
    options: _textList(j['options']),
    choice: _str(j, 'choice'),
    by: _str(j, 'by', 'code'),
    model: _optText(j, 'model'),
    reason: _str(j, 'reason'),
    costUsd: _optDouble(j, 'cost_usd'),
  ),
  'run_recovered' => RunRecoveredMessage(
    run: _str(j, 'run'),
    liveSeq: _liveSeq(j),
    host: RunHost.parse(j['host']),
    interrupted: [for (final i in _objects(j, 'interrupted')) RecoveredBrick.fromJson(i)],
    mergesConfirmed: _textList(j['merges_confirmed']),
    journalRecords: _int(j, 'journal_records'),
  ),
  'run_send_back' => RunSendBackMessage(
    run: _str(j, 'run'),
    liveSeq: _liveSeq(j),
    brick: _str(j, 'brick'),
    proposal: _optText(j, 'proposal'),
    instruction: _str(j, 'instruction'),
    error: _optText(j, 'error'),
    costUsd: _optDouble(j, 'cost_usd'),
  ),
  'run_journal' => RunJournalMessage(
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    items: [for (final i in _objects(j, 'items')) JournalRecord.fromJson(i)],
    total: _int(j, 'total'),
  ),
  'run_graph' => RunGraphMessage(
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    branch: _str(j, 'branch'),
    base: _optText(j, 'base'),
    head: _optText(j, 'head'),
    bricks: [for (final b in _objects(j, 'bricks')) GraphBrick.fromJson(b)],
    merges: [for (final m in _objects(j, 'merges')) GraphMerge.fromJson(m)],
  ),
  _ => null,
};
