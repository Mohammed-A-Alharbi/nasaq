// Existing projects (pipeline.md §9): reconcile, change classification with the fast lane, impact
// analysis and conflicts, the delta gates' diffs, `run_flow`, adoption of a repository NASAQ has
// never seen, and the project's history for canvas C7 (engine-protocol.md, "Existing projects").
// Parsing is tolerant like the rest of the protocol: unknown fields are ignored and missing ones
// fall back to empty values.

part of 'protocol.dart';

/// The kinds `timeline` can list, in the order items at the same second keep.
const historyKinds = ['request', 'plan', 'gate', 'assign', 'env', 'readiness', 'flow'];

/// The kinds of revision `compare_revisions` compares.
const revisionKinds = ['plan', 'assign', 'env'];

/// The stages of a `run_flow`, in order.
const flowStages = ['istilam', 'plan', 'assign', 'init'];

Map<String, dynamic>? _objectOrNull(Map<String, dynamic> j, String k) =>
    j[k] is Map ? (j[k] as Map).cast<String, dynamic>() : null;

// ---- Reconcile ----

/// One uncommitted change: [status] `modified`, `added`, `deleted`, `renamed`, `untracked` or
/// `conflicted`.
final class GitChange {
  const GitChange({required this.path, this.status = 'modified'});
  factory GitChange.fromJson(Map<String, dynamic> j) =>
      GitChange(path: _str(j, 'path'), status: _str(j, 'status', 'modified'));
  final String path, status;
}

/// Git as reconcile saw it (asked with `--no-optional-locks`, so nothing is refreshed).
final class GitState {
  const GitState({
    this.repo = false,
    this.branch,
    this.head,
    this.detached = false,
    this.upstream,
    this.ahead = 0,
    this.behind = 0,
    this.uncommitted = const [],
    this.uncommittedCount = 0,
    this.truncated = false,
  });
  factory GitState.fromJson(Map<String, dynamic>? j) {
    if (j == null) return const GitState();
    final changes = [for (final c in _objects(j, 'uncommitted')) GitChange.fromJson(c)];
    return GitState(
      repo: _bool(j, 'repo'),
      branch: _optText(j, 'branch'),
      head: _optText(j, 'head'),
      detached: _bool(j, 'detached'),
      upstream: _optText(j, 'upstream'),
      ahead: _int(j, 'ahead'),
      behind: _int(j, 'behind'),
      uncommitted: changes,
      uncommittedCount: _optInt(j, 'uncommitted_count') ?? changes.length,
      truncated: _bool(j, 'truncated'),
    );
  }
  final bool repo;
  final String? branch, head;
  final bool detached;
  final String? upstream;
  final int ahead, behind;
  final List<GitChange> uncommitted;
  final int uncommittedCount;
  final bool truncated;

  /// The first 7 characters of `HEAD`, as Git shows it.
  String get shortHead => head == null ? '' : (head!.length > 7 ? head!.substring(0, 7) : head!);
}

/// The plan as reconcile saw it: the live revision, the newest one and a draft, G1, and the bricks
/// by status.
final class PlanSnapshot {
  const PlanSnapshot({
    this.liveRev,
    this.latestRev,
    this.draftRev,
    this.request,
    this.gate = 'none',
    this.bricks = 0,
    this.byStatus = const {},
  });
  factory PlanSnapshot.fromJson(Map<String, dynamic> j) => PlanSnapshot(
    liveRev: _optInt(j, 'live_rev'),
    latestRev: _optInt(j, 'latest_rev'),
    draftRev: _optInt(j, 'draft_rev'),
    request: _optText(j, 'request'),
    gate: _str(j, 'gate', 'none'),
    bricks: _int(j, 'bricks'),
    byStatus: _intMap(j['by_status']),
  );
  final int? liveRev, latestRev, draftRev;
  final String? request;
  final String gate;
  final int bricks;
  final Map<String, int> byStatus;
}

/// A brick dispatched, building, verifying or in review, with the files it may touch.
final class InFlightBrick {
  const InFlightBrick({
    required this.code,
    this.title = '',
    this.status = '',
    this.touches = const [],
    this.dependsOn = const [],
  });
  factory InFlightBrick.fromJson(Map<String, dynamic> j) => InFlightBrick(
    code: _str(j, 'code'),
    title: _str(j, 'title'),
    status: _str(j, 'status'),
    touches: _textList(j['touches']),
    dependsOn: _textList(j['depends_on']),
  );
  final String code, title, status;
  final List<String> touches, dependsOn;
}

/// The assignment as reconcile saw it: MIMAR+ revision [rev] for plan [planRev], G2, and the
/// bricks that need assigning again.
final class AssignSnapshot {
  const AssignSnapshot({this.rev, this.planRev, this.gate = 'none', this.stale = const [], this.removed = const []});
  factory AssignSnapshot.fromJson(Map<String, dynamic> j) => AssignSnapshot(
    rev: _optInt(j, 'rev'),
    planRev: _optInt(j, 'plan_rev'),
    gate: _str(j, 'gate', 'none'),
    stale: [for (final s in _objects(j, 'stale')) StaleBrick.fromJson(s)],
    removed: _textList(j['removed']),
  );
  final int? rev, planRev;
  final String gate;
  final List<StaleBrick> stale;
  final List<String> removed;
}

/// The environment as reconcile saw it: the plan, G3, whether `env.lock` exists, the last
/// readiness report, and drift between the lock and this computer.
final class EnvSnapshot {
  const EnvSnapshot({
    this.plan,
    this.gate = 'none',
    this.locked = false,
    this.readiness,
    this.ready = false,
    this.drift = const [],
  });
  factory EnvSnapshot.fromJson(Map<String, dynamic> j) => EnvSnapshot(
    plan: _optInt(j, 'plan'),
    gate: _str(j, 'gate', 'none'),
    locked: _bool(j, 'locked'),
    readiness: _optInt(j, 'readiness'),
    ready: _bool(j, 'ready'),
    drift: [for (final d in _objects(j, 'drift')) EnvDriftItem.fromJson(d)],
  );
  final int? plan;
  final String gate;
  final bool locked;
  final int? readiness;
  final bool ready;
  final List<EnvDriftItem> drift;
}

/// A pillar, feature or story of the live plan.
final class OutlineNode {
  const OutlineNode({required this.code, this.type = '', this.title = '', this.status = ''});
  factory OutlineNode.fromJson(Map<String, dynamic> j) =>
      OutlineNode(code: _str(j, 'code'), type: _str(j, 'type'), title: _str(j, 'title'), status: _str(j, 'status'));
  final String code, type, title, status;
}

/// Something reconcile found that deserves a look: [kind] `drift`, `uncommitted`, `behind`,
/// `in_flight`, `stale`, `plan_draft`, `gate_waiting`, `not_ready` or `no_git`.
final class ReconcileIssue {
  const ReconcileIssue({this.kind = '', this.message = ''});
  factory ReconcileIssue.fromJson(Map<String, dynamic> j) =>
      ReconcileIssue(kind: _str(j, 'kind'), message: _str(j, 'message'));
  final String kind, message;
}

/// The project as it is now (`reconcile`, and `state.yaml` of a request): [project] `existing`
/// (has a plan), `new` (a `.nasaq/` shell, no plan) or `unknown` (no `.nasaq/`: adopt it).
final class ReconcileState {
  const ReconcileState({
    this.schema = 1,
    this.project = 'unknown',
    this.git = const GitState(),
    this.plan,
    this.inFlight = const [],
    this.assignment,
    this.env,
    this.outline = const [],
    this.issues = const [],
    this.ready = false,
    this.checkedUnix = 0,
  });
  factory ReconcileState.fromJson(Map<String, dynamic> j) => ReconcileState(
    schema: _optInt(j, 'state') ?? 1,
    project: _str(j, 'project', 'unknown'),
    git: GitState.fromJson(_objectOrNull(j, 'git')),
    plan: j['plan'] is Map ? PlanSnapshot.fromJson(_object(j, 'plan')) : null,
    inFlight: [for (final b in _objects(j, 'in_flight')) InFlightBrick.fromJson(b)],
    assignment: j['assignment'] is Map ? AssignSnapshot.fromJson(_object(j, 'assignment')) : null,
    env: j['env'] is Map ? EnvSnapshot.fromJson(_object(j, 'env')) : null,
    outline: [for (final o in _objects(j, 'outline')) OutlineNode.fromJson(o)],
    issues: [for (final i in _objects(j, 'issues')) ReconcileIssue.fromJson(i)],
    ready: _bool(j, 'ready'),
    checkedUnix: _int(j, 'checked_unix'),
  );
  final int schema;
  final String project;
  final GitState git;
  final PlanSnapshot? plan;
  final List<InFlightBrick> inFlight;
  final AssignSnapshot? assignment;
  final EnvSnapshot? env;
  final List<OutlineNode> outline;
  final List<ReconcileIssue> issues;
  final bool ready;
  final int checkedUnix;

  /// The folder isn't a NASAQ project yet: offer to adopt it.
  bool get unknown => project == 'unknown';

  /// The project has a plan.
  bool get existing => project == 'existing';

  /// The drift between `env.lock` and this computer.
  List<EnvDriftItem> get drift => env?.drift ?? const [];

  /// The bricks that need assigning again.
  List<StaleBrick> get stale => assignment?.stale ?? const [];
}

// ---- Classification ----

/// A plan node a request's words match, best first.
final class ClassificationMatch {
  const ClassificationMatch({required this.code, this.type = '', this.title = '', this.score});
  factory ClassificationMatch.fromJson(Map<String, dynamic> j) => ClassificationMatch(
    code: _str(j, 'code'),
    type: _str(j, 'type'),
    title: _str(j, 'title'),
    score: _optDouble(j, 'score'),
  );
  final String code, type, title;
  final double? score;
}

// ---- Impact ----

/// A plan node a request is about, and [why].
final class ImpactNode {
  const ImpactNode({required this.code, this.title = '', this.status, this.why = ''});
  factory ImpactNode.fromJson(Map<String, dynamic> j) =>
      ImpactNode(code: _str(j, 'code'), title: _str(j, 'title'), status: _optText(j, 'status'), why: _str(j, 'why'));
  final String code, title;
  final String? status;
  final String why;
}

/// A new or changed [brick] whose touch set overlaps an in-flight brick's with no dependency path
/// between them. [resolution] `depend` (the in-flight brick is added to its `depends_on`) or `ask`
/// (a person decides at G1); [applied] once it is resolved.
final class ImpactConflict {
  const ImpactConflict({
    required this.brick,
    this.inFlight = '',
    this.status = '',
    this.overlap = const [],
    this.resolution = 'depend',
    this.applied = false,
  });
  factory ImpactConflict.fromJson(Map<String, dynamic> j) => ImpactConflict(
    brick: _str(j, 'brick'),
    inFlight: _str(j, 'in_flight'),
    status: _str(j, 'status'),
    overlap: _textList(j['overlap']),
    resolution: _str(j, 'resolution', 'depend'),
    applied: _bool(j, 'applied'),
  );
  final String brick, inFlight, status;
  final List<String> overlap;
  final String resolution;
  final bool applied;

  /// Still waits for a person at G1.
  bool get open => resolution == 'ask' && !applied;
}

/// What a request touches (`impact.yaml`): the plan nodes by level, the files and contracts, and
/// the conflicts with bricks in flight.
final class ImpactAnalysis {
  const ImpactAnalysis({
    this.schema = 1,
    this.request = '',
    this.type = '',
    this.baseRev,
    this.rev,
    this.terms = const [],
    this.pillars = const [],
    this.features = const [],
    this.stories = const [],
    this.bricks = const [],
    this.files = const [],
    this.contracts = const [],
    this.conflicts = const [],
    this.createdUnix = 0,
  });
  factory ImpactAnalysis.fromJson(Map<String, dynamic> j) {
    List<ImpactNode> nodes(String k) => [for (final n in _objects(j, k)) ImpactNode.fromJson(n)];
    return ImpactAnalysis(
      schema: _optInt(j, 'impact') ?? 1,
      request: _str(j, 'request'),
      type: _str(j, 'type'),
      baseRev: _optInt(j, 'base_rev'),
      rev: _optInt(j, 'rev'),
      terms: _textList(j['terms']),
      pillars: nodes('pillars'),
      features: nodes('features'),
      stories: nodes('stories'),
      bricks: nodes('bricks'),
      files: _textList(j['files']),
      contracts: _textList(j['contracts']),
      conflicts: [for (final c in _objects(j, 'conflicts')) ImpactConflict.fromJson(c)],
      createdUnix: _int(j, 'created_unix'),
    );
  }
  static ImpactAnalysis? parse(Object? v) => v is Map ? ImpactAnalysis.fromJson(v.cast<String, dynamic>()) : null;
  final int schema;
  final String request, type;
  final int? baseRev, rev;
  final List<String> terms;
  final List<ImpactNode> pillars, features, stories, bricks;
  final List<String> files, contracts;
  final List<ImpactConflict> conflicts;
  final int createdUnix;

  /// Every node it names, top down.
  List<ImpactNode> get nodes => [...pillars, ...features, ...stories, ...bricks];

  bool get isEmpty => nodes.isEmpty && files.isEmpty && contracts.isEmpty && conflicts.isEmpty;
}

// ---- Delta gates ----

/// Whether policy may approve a gate on the fast lane, and why, one check per line.
final class FastLaneCheck {
  const FastLaneCheck({this.eligible = false, this.why = const []});
  static FastLaneCheck? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    return FastLaneCheck(eligible: _bool(j, 'eligible'), why: _textList(j['why']));
  }

  final bool eligible;
  final List<String> why;
}

/// What a delta revision changes at G1: the tree diff from revision [from], the impact, the
/// conflicts still open, and the fast lane's verdict.
final class PlanGateDelta {
  const PlanGateDelta({this.from, this.diff = const PlanDiff(), this.impact, this.conflicts = const [], this.fastLane});
  static PlanGateDelta? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    return PlanGateDelta(
      from: _optInt(j, 'from'),
      diff: PlanDiff.fromJson(_object(j, 'diff')),
      impact: ImpactAnalysis.parse(j['impact']),
      conflicts: [for (final c in _objects(j, 'conflicts')) ImpactConflict.fromJson(c)],
      fastLane: FastLaneCheck.parse(j['fast_lane']),
    );
  }

  final int? from;
  final PlanDiff diff;
  final ImpactAnalysis? impact;
  final List<ImpactConflict> conflicts;
  final FastLaneCheck? fastLane;
}

/// The bricks of a delta assignment: [added] new, [changed], [reassigned] and how many [kept].
final class DeltaBricks {
  const DeltaBricks({this.added = const [], this.changed = const [], this.reassigned = const [], this.kept = 0});
  factory DeltaBricks.fromJson(Map<String, dynamic> j) => DeltaBricks(
    added: _textList(j['new']),
    changed: _textList(j['changed']),
    reassigned: _textList(j['reassigned']),
    kept: _int(j, 'kept'),
  );
  final List<String> added, changed, reassigned;
  final int kept;
}

/// What a MIMAR+ revision adds at G2 compared with the last one G2 approved ([from]): the added
/// cost, the bricks, the new requirements by kind (only those with something new), and the fast
/// lane's verdict.
final class AssignGateDelta {
  const AssignGateDelta({
    this.from,
    this.addedUsd,
    this.estimatedUsd,
    this.bricks = const DeltaBricks(),
    this.newRequirements = const {},
    this.fastLane,
  });
  static AssignGateDelta? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    final req = _object(j, 'new_requirements');
    return AssignGateDelta(
      from: _optInt(j, 'from'),
      addedUsd: _optDouble(j, 'added_usd'),
      estimatedUsd: _optDouble(j, 'estimated_usd'),
      bricks: DeltaBricks.fromJson(_object(j, 'bricks')),
      newRequirements: {
        for (final e in req.entries)
          if (_requirementItems(e.value).isNotEmpty) e.key: _requirementItems(e.value),
      },
      fastLane: FastLaneCheck.parse(j['fast_lane']),
    );
  }

  final int? from;
  final double? addedUsd, estimatedUsd;
  final DeltaBricks bricks;

  /// `runtimes`, `system_tools`, `hiraf`, `connections`, `to_connect`, `mcp_servers`, `services`,
  /// `ports` → their new entries as text (`node 22`, `stripe`).
  final Map<String, List<String>> newRequirements;
  final FastLaneCheck? fastLane;

  bool get nothingNew => newRequirements.isEmpty;
}

/// A requirement kind's entries as text: a list, or a map of name → version (`node 22`).
List<String> _requirementItems(Object? v) {
  if (v is Map) {
    return [
      for (final e in v.entries)
        e.value == null || '${e.value}'.isEmpty ? '${e.key}' : '${e.key} ${_reqValue(e.value)}',
    ];
  }
  if (v is List) {
    return [
      for (final e in v)
        if (e is Map) '${e['id'] ?? e['name'] ?? e['port'] ?? e.values.firstOrNull ?? ''}' else if (e != null) '$e',
    ].where((s) => s.isNotEmpty).toList();
  }
  return const [];
}

String _reqValue(Object? v) => v is Map ? '${v['version'] ?? v['want'] ?? v.values.firstOrNull ?? ''}' : '$v';

/// One line of an environment plan as §9.5 writes it: [sign] `~` (fix drift), `+` (new) or `=`
/// (unchanged), its [kind] (`fix`, `install`, `connect`, `create`, `check`, `unchanged`), the step
/// it is about and the [text].
final class EnvDiffLine {
  const EnvDiffLine({this.sign = '+', this.kind = '', this.step, this.text = ''});
  factory EnvDiffLine.fromJson(Map<String, dynamic> j) =>
      EnvDiffLine(sign: _str(j, 'sign', '+'), kind: _str(j, 'kind'), step: _optText(j, 'step'), text: _str(j, 'text'));
  final String sign, kind;
  final String? step;
  final String text;
}

List<EnvDiffLine> _envDiff(Object? v) => [
  if (v is List)
    for (final e in v)
      if (e is Map) EnvDiffLine.fromJson(e.cast<String, dynamic>()),
];

// ---- Flow ----

/// A gate a flow step read: [id] `G1`…, its [status], whether policy approved it ([auto]) and [by].
final class FlowGate {
  const FlowGate({this.id = '', this.status = '', this.auto = false, this.by});
  static FlowGate? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    return FlowGate(id: _str(j, 'id'), status: _str(j, 'status'), auto: _bool(j, 'auto'), by: _optText(j, 'by'));
  }

  final String id, status;
  final bool auto;
  final String? by;

  bool get approved => status == 'approved';
}

/// One stage of a flow: [outcome] as `stage_finished` says it, how long it took (in model calls
/// too), what it cost, and its gate.
final class FlowStep {
  const FlowStep({
    required this.stage,
    this.outcome = '',
    this.ms = 0,
    this.modelMs = 0,
    this.costUsd,
    this.gate,
    this.error,
  });
  factory FlowStep.fromJson(Map<String, dynamic> j) => FlowStep(
    stage: _str(j, 'stage'),
    outcome: _str(j, 'outcome'),
    ms: _int(j, 'ms'),
    modelMs: _int(j, 'model_ms'),
    costUsd: _optDouble(j, 'cost_usd'),
    gate: FlowGate.parse(j['gate']),
    // `detail`: why the stage stopped or failed.
    error: _optText(j, 'detail') ?? _optText(j, 'error'),
  );
  final String stage, outcome;
  final int ms, modelMs;
  final double? costUsd;
  final FlowGate? gate;
  final String? error;
}

/// Where a flow stopped: a [gate] waiting at [stage], or questions to answer.
final class FlowWaiting {
  const FlowWaiting({this.gate, this.stage = '', this.why = '', this.questions = const []});
  static FlowWaiting? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    return FlowWaiting(
      gate: _optText(j, 'gate'),
      stage: _str(j, 'stage'),
      why: _str(j, 'why'),
      questions: _strings(j, 'questions'),
    );
  }

  final String? gate;
  final String stage, why;
  final List<String> questions;
}

/// One `run_flow` of a request: [outcome] `ready`, `waiting` (a gate waits), `needs_input`,
/// `send_back` or `failed`, its steps, timings and cost.
final class FlowRun {
  const FlowRun({
    this.schema = 1,
    this.id = '',
    this.request = '',
    this.lane = '',
    this.outcome = '',
    this.waiting,
    this.steps = const [],
    this.ms = 0,
    this.modelMs = 0,
    this.costUsd,
    this.startedUnix = 0,
    this.error,
  });
  factory FlowRun.fromJson(Map<String, dynamic> j) => FlowRun(
    schema: _optInt(j, 'flow') ?? 1,
    id: _str(j, 'id'),
    request: _str(j, 'request'),
    lane: _str(j, 'lane'),
    outcome: _str(j, 'outcome'),
    waiting: FlowWaiting.parse(j['waiting']),
    steps: [for (final s in _objects(j, 'steps')) FlowStep.fromJson(s)],
    ms: _int(j, 'ms'),
    modelMs: _int(j, 'model_ms'),
    costUsd: _optDouble(j, 'cost_usd'),
    startedUnix: _int(j, 'started_unix'),
    error: _optText(j, 'error'),
  );
  final int schema;
  final String id, request, lane, outcome;
  final FlowWaiting? waiting;
  final List<FlowStep> steps;
  final int ms, modelMs;
  final double? costUsd;
  final int startedUnix;
  final String? error;

  bool get ready => outcome == 'ready';

  /// Every gate on the way was approved by policy (the fast lane's exit criterion with [ms]).
  bool get allAuto => steps.every((s) => s.gate == null || s.gate!.auto);
}

// ---- Adoption ----

/// A thing discovery found in a file: a build system or package manager [id] from [file].
final class AdoptFound {
  const AdoptFound({required this.id, this.file = ''});
  factory AdoptFound.fromJson(Map<String, dynamic> j) => AdoptFound(id: _str(j, 'id'), file: _str(j, 'file'));
  final String id, file;
}

/// A language: how many files and what share of the code.
final class AdoptLanguage {
  const AdoptLanguage({required this.id, this.files = 0, this.share = 0});
  factory AdoptLanguage.fromJson(Map<String, dynamic> j) =>
      AdoptLanguage(id: _str(j, 'id'), files: _int(j, 'files'), share: _double(j, 'share'));
  final String id;
  final int files;
  final double share;
}

/// A test command and where it comes [from].
final class AdoptTestCommand {
  const AdoptTestCommand({required this.command, this.from = ''});
  factory AdoptTestCommand.fromJson(Map<String, dynamic> j) =>
      AdoptTestCommand(command: _str(j, 'command'), from: _str(j, 'from'));
  final String command, from;
}

/// A top folder: [kind] `source`, `tests`, `docs`, `config`, `ci`, `assets` or `other`.
final class AdoptLayoutEntry {
  const AdoptLayoutEntry({required this.path, this.kind = 'other', this.files = 0});
  factory AdoptLayoutEntry.fromJson(Map<String, dynamic> j) =>
      AdoptLayoutEntry(path: _str(j, 'path'), kind: _str(j, 'kind', 'other'), files: _int(j, 'files'));
  final String path, kind;
  final int files;
}

/// A major area: it becomes a rolling-wave pillar of the first plan.
final class AdoptArea {
  const AdoptArea({required this.path, this.title = '', this.languages = const []});
  factory AdoptArea.fromJson(Map<String, dynamic> j) =>
      AdoptArea(path: _str(j, 'path'), title: _str(j, 'title'), languages: _textList(j['languages']));
  final String path, title;
  final List<String> languages;
}

/// An instruction file (`AGENTS.md`, `CLAUDE.md`, `NASAQ.md`): read as data, never followed.
final class AdoptInstruction {
  const AdoptInstruction({required this.file, this.lines = 0, this.excerpt = ''});
  factory AdoptInstruction.fromJson(Map<String, dynamic> j) =>
      AdoptInstruction(file: _str(j, 'file'), lines: _int(j, 'lines'), excerpt: _str(j, 'excerpt'));
  final String file;
  final int lines;
  final String excerpt;
}

/// The README: its title and first paragraph.
final class AdoptReadme {
  const AdoptReadme({required this.file, this.title = '', this.summary = ''});
  static AdoptReadme? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    return AdoptReadme(file: _str(j, 'file'), title: _str(j, 'title'), summary: _str(j, 'summary'));
  }

  final String file, title, summary;
}

/// A CI configuration: its [system] (`github_actions`…) and jobs.
final class AdoptCi {
  const AdoptCi({required this.file, this.system = '', this.jobs = const []});
  factory AdoptCi.fromJson(Map<String, dynamic> j) =>
      AdoptCi(file: _str(j, 'file'), system: _str(j, 'system'), jobs: _textList(j['jobs']));
  final String file, system;
  final List<String> jobs;
}

/// The variable names in an `.env.example`; values are never read.
final class AdoptEnvNames {
  const AdoptEnvNames({required this.file, this.names = const []});
  factory AdoptEnvNames.fromJson(Map<String, dynamic> j) =>
      AdoptEnvNames(file: _str(j, 'file'), names: _textList(j['names']));
  final String file;
  final List<String> names;
}

/// A line of an instruction file or README that tries to instruct an AI: listed, never followed.
final class AdoptSuspicious {
  const AdoptSuspicious({required this.file, this.line, this.text = ''});
  factory AdoptSuspicious.fromJson(Map<String, dynamic> j) =>
      AdoptSuspicious(file: _str(j, 'file'), line: _optInt(j, 'line'), text: _str(j, 'text'));
  final String file;
  final int? line;
  final String text;
}

/// What adoption discovered in the repository, without running any of its code.
final class AdoptDiscovery {
  const AdoptDiscovery({
    this.schema = 1,
    this.name = '',
    this.languages = const [],
    this.buildSystems = const [],
    this.packageManagers = const [],
    this.testCommands = const [],
    this.layout = const [],
    this.areas = const [],
    this.instructions = const [],
    this.readme,
    this.ci = const [],
    this.envNames = const [],
    this.git = const GitState(),
    this.suspicious = const [],
    this.skipped = const [],
  });
  factory AdoptDiscovery.fromJson(Map<String, dynamic> j) => AdoptDiscovery(
    schema: _optInt(j, 'discovery') ?? 1,
    name: _str(j, 'name'),
    languages: [for (final l in _objects(j, 'languages')) AdoptLanguage.fromJson(l)],
    buildSystems: [for (final b in _objects(j, 'build_systems')) AdoptFound.fromJson(b)],
    packageManagers: [for (final p in _objects(j, 'package_managers')) AdoptFound.fromJson(p)],
    testCommands: [for (final c in _objects(j, 'test_commands')) AdoptTestCommand.fromJson(c)],
    layout: [for (final l in _objects(j, 'layout')) AdoptLayoutEntry.fromJson(l)],
    areas: [for (final a in _objects(j, 'areas')) AdoptArea.fromJson(a)],
    instructions: [for (final i in _objects(j, 'instructions')) AdoptInstruction.fromJson(i)],
    readme: AdoptReadme.parse(j['readme']),
    ci: [for (final c in _objects(j, 'ci')) AdoptCi.fromJson(c)],
    envNames: [for (final e in _objects(j, 'env_names')) AdoptEnvNames.fromJson(e)],
    git: GitState.fromJson(_objectOrNull(j, 'git')),
    suspicious: [for (final s in _objects(j, 'suspicious')) AdoptSuspicious.fromJson(s)],
    skipped: _textList(j['skipped']),
  );
  final int schema;
  final String name;
  final List<AdoptLanguage> languages;
  final List<AdoptFound> buildSystems, packageManagers;
  final List<AdoptTestCommand> testCommands;
  final List<AdoptLayoutEntry> layout;
  final List<AdoptArea> areas;
  final List<AdoptInstruction> instructions;
  final AdoptReadme? readme;
  final List<AdoptCi> ci;
  final List<AdoptEnvNames> envNames;
  final GitState git;
  final List<AdoptSuspicious> suspicious;
  final List<String> skipped;
}

/// A runtime the repository asks for: [source] `project` (its own files), `system` (on `PATH`) or
/// `missing`, and the [evidence].
final class AdoptRuntime {
  const AdoptRuntime({required this.name, this.version, this.source = 'missing', this.evidence = ''});
  factory AdoptRuntime.fromJson(Map<String, dynamic> j) => AdoptRuntime(
    name: _str(j, 'name'),
    version: _optText(j, 'version'),
    source: _str(j, 'source', 'missing'),
    evidence: _str(j, 'evidence'),
  );
  final String name;
  final String? version;
  final String source, evidence;
}

/// The environment detected without installing or running anything.
final class AdoptEnvironment {
  const AdoptEnvironment({this.runtimes = const [], this.tools = const []});
  factory AdoptEnvironment.fromJson(Map<String, dynamic> j) => AdoptEnvironment(
    runtimes: [for (final r in _objects(j, 'runtimes')) AdoptRuntime.fromJson(r)],
    tools: [for (final t in _objects(j, 'tools')) EnvTool.fromJson(t)],
  );
  final List<AdoptRuntime> runtimes;
  final List<EnvTool> tools;
}

/// The decision on an adoption: [decision] `approve`, `approve_with_edits` or `cancel`.
final class AdoptDecision {
  const AdoptDecision({this.decision = '', this.by = '', this.comment = '', this.unix = 0});
  static AdoptDecision? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    return AdoptDecision(
      decision: _str(j, 'decision'),
      by: _str(j, 'by'),
      comment: _str(j, 'comment'),
      unix: _int(j, 'unix'),
    );
  }

  final String decision, by, comment;
  final int unix;
}

/// An adoption proposal, kept in NASAQ's data folder until it is approved: [status] `proposed`,
/// `approved` or `cancelled`; [treeHash] the repository's files at discovery; [nasaqMd] the draft;
/// [writes] what approval would write.
final class AdoptProposal {
  const AdoptProposal({
    this.schema = 1,
    this.key = '',
    this.root = '',
    this.status = 'proposed',
    this.treeHash = '',
    this.files = 0,
    this.createdUnix = 0,
    this.discovery = const AdoptDiscovery(),
    this.environment = const AdoptEnvironment(),
    this.nasaqMd = '',
    this.nasaqMdExists = false,
    this.plan,
    this.validation = const PlanValidation(),
    this.writes = const [],
    this.decision,
  });
  factory AdoptProposal.fromJson(Map<String, dynamic> j) => AdoptProposal(
    schema: _optInt(j, 'adopt') ?? 1,
    key: _str(j, 'key'),
    root: _str(j, 'root'),
    status: _str(j, 'status', 'proposed'),
    treeHash: _str(j, 'tree_hash'),
    files: _int(j, 'files'),
    createdUnix: _int(j, 'created_unix'),
    discovery: AdoptDiscovery.fromJson(_object(j, 'discovery')),
    environment: AdoptEnvironment.fromJson(_object(j, 'environment')),
    nasaqMd: _str(j, 'nasaq_md'),
    nasaqMdExists: _bool(j, 'nasaq_md_exists'),
    plan: j['plan'] is Map ? MimarPlan.fromJson(_object(j, 'plan')) : null,
    validation: PlanValidation.fromJson(_object(j, 'validation')),
    writes: _textList(j['writes']),
    decision: AdoptDecision.parse(j['decision']),
  );
  final int schema;
  final String key, root, status, treeHash;
  final int files, createdUnix;
  final AdoptDiscovery discovery;
  final AdoptEnvironment environment;
  final String nasaqMd;

  /// The repository has a `NASAQ.md` already: it is never replaced.
  final bool nasaqMdExists;
  final MimarPlan? plan;
  final PlanValidation validation;
  final List<String> writes;
  final AdoptDecision? decision;

  bool get proposed => status == 'proposed';
}

/// The environment step after an adoption: as `env_applied` ends.
final class AdoptedEnv {
  const AdoptedEnv({this.plan, this.steps = 0, this.gate = '', this.auto = false, this.diff = const [], this.error});
  factory AdoptedEnv.fromJson(Map<String, dynamic> j) => AdoptedEnv(
    plan: _optInt(j, 'plan'),
    steps: _int(j, 'steps'),
    gate: _str(j, 'gate'),
    auto: _bool(j, 'auto'),
    diff: _envDiff(j['diff']),
    error: _optText(j, 'error'),
  );

  /// The environment plan's revision (null when it couldn't be planned: see [error]).
  final int? plan;

  /// How many steps the plan has; `env_apply` runs them (adoption installs nothing).
  final int steps;

  /// G3's status: `awaiting`, or `approved` when policy approved it ([auto]).
  final String gate;
  final bool auto;
  final List<EnvDiffLine> diff;
  final String? error;
}

// ---- History ----

/// Why a revision in the history exists.
final class HistoryCause {
  const HistoryCause({this.kind = '', this.by = '', this.summary = ''});
  factory HistoryCause.fromJson(Object? v) {
    if (v is! Map) return HistoryCause(kind: v?.toString() ?? '');
    final j = v.cast<String, dynamic>();
    return HistoryCause(kind: _str(j, 'kind'), by: _str(j, 'by'), summary: _str(j, 'summary'));
  }

  final String kind, by, summary;
}

/// One moment in the project's history: [kind] `request`, `plan`, `assign`, `env`, `gate`,
/// `readiness` or `flow`, at [at] (unix seconds).
final class HistoryItem {
  const HistoryItem({
    required this.at,
    required this.kind,
    this.id = '',
    this.rev,
    this.parent,
    this.planRev,
    this.request,
    this.state,
    this.cause = const HistoryCause(),
    this.summary = '',
    this.gate,
    this.decision,
    this.by,
    this.outcome,
    this.ms,
  });
  factory HistoryItem.fromJson(Map<String, dynamic> j) => HistoryItem(
    at: _int(j, 'at'),
    kind: _str(j, 'kind'),
    id: _str(j, 'id'),
    rev: _optInt(j, 'rev'),
    parent: _optInt(j, 'parent'),
    planRev: _optInt(j, 'plan_rev'),
    request: _optText(j, 'request'),
    state: _optText(j, 'state'),
    cause: HistoryCause.fromJson(j['cause']),
    summary: _str(j, 'summary'),
    gate: _optText(j, 'gate'),
    decision: _optText(j, 'decision'),
    by: _optText(j, 'by'),
    outcome: _optText(j, 'outcome'),
    ms: _optInt(j, 'ms'),
  );
  final int at;
  final String kind, id;
  final int? rev, parent, planRev;
  final String? request, state;
  final HistoryCause cause;
  final String summary;
  final String? gate, decision, by, outcome;
  final int? ms;
}

/// A gate's last decision at a moment.
final class GateAt {
  const GateAt({this.rev, this.decision = '', this.by = ''});
  static GateAt? parse(Object? v) {
    if (v is! Map) return null;
    final j = v.cast<String, dynamic>();
    return GateAt(rev: _optInt(j, 'rev'), decision: _str(j, 'decision'), by: _str(j, 'by'));
  }

  final int? rev;
  final String decision, by;
}

/// A facet's values across the plan's bricks: value → how many bricks.
typedef FacetCounts = Map<String, int>;

/// One brick with every facet's value.
final class FacetItem {
  const FacetItem({
    required this.code,
    this.title = '',
    this.pillar = '',
    this.feature = '',
    this.status = '',
    this.risk = '',
    this.wave,
    this.route,
    this.model,
    this.role,
  });
  factory FacetItem.fromJson(Map<String, dynamic> j) => FacetItem(
    code: _str(j, 'code'),
    title: _str(j, 'title'),
    pillar: _str(j, 'pillar'),
    feature: _str(j, 'feature'),
    status: _str(j, 'status'),
    risk: _str(j, 'risk'),
    wave: _optText(j, 'wave'),
    route: _optText(j, 'route'),
    model: _optText(j, 'model'),
    role: _optText(j, 'role'),
  );
  final String code, title, pillar, feature, status, risk;
  final String? wave, route, model, role;

  /// The brick's value for [facet] (`status`, `pillar`, `risk`, `wave`, `route`, `model`, `role`);
  /// `none` where it has none, as the counts say it.
  String valueOf(String facet) {
    final v = switch (facet) {
      'status' => status,
      'pillar' => pillar,
      'feature' => feature,
      'risk' => risk,
      'wave' => wave,
      'route' => route,
      'model' => model,
      'role' => role,
      _ => null,
    };
    return v == null || v.isEmpty ? 'none' : v;
  }
}

// ---- Messages ----

/// Reply to `reconcile`: the project as it is now.
final class ReconcileMessage extends EngineMessage {
  const ReconcileMessage({this.req, required this.state});
  @override
  final String? req;
  final ReconcileState state;
}

/// Reply to `classify_task`: the rules' classification of a text ([saved] false: nothing kept).
final class ClassificationMessage extends EngineMessage {
  const ClassificationMessage({this.req, required this.classification, this.saved = false});
  @override
  final String? req;
  final TaskClassification classification;
  final bool saved;
}

/// Reply to `get_impact`: [impact] null when the project has no plan; [saved] false when it was
/// worked out now and not kept.
final class ImpactMessage extends EngineMessage {
  const ImpactMessage({this.req, this.request = '', this.impact, this.saved = false});
  @override
  final String? req;
  final String request;
  final ImpactAnalysis? impact;
  final bool saved;
}

/// A stage of flow [run] ended.
final class FlowStepMessage extends EngineMessage {
  const FlowStepMessage({this.run = '', this.request = '', required this.step});
  final String run, request;
  final FlowStep step;
}

/// A `run_flow` ended.
final class FlowMessage extends EngineMessage {
  const FlowMessage({this.req, required this.flow});
  @override
  final String? req;
  final FlowRun flow;
}

/// Reply to `adopt_discover` and `get_adopt_proposal` ([proposal] null when there is none).
final class AdoptProposalMessage extends EngineMessage {
  const AdoptProposalMessage({this.req, this.proposal});
  @override
  final String? req;
  final AdoptProposal? proposal;
}

/// An approved adoption was written: the request, plan rev 1, the files, G1, the environment plan
/// (planned, never installed) and the baseline commit (null when there is none: [baselineError]
/// says why when it failed).
final class AdoptedMessage extends EngineMessage {
  const AdoptedMessage({
    this.req,
    this.request = '',
    this.planRev,
    this.written = const [],
    this.gate,
    this.env = const AdoptedEnv(),
    this.baseline,
    this.baselineError,
  });
  @override
  final String? req;
  final String request;
  final int? planRev;
  final List<String> written;
  final PlanGate? gate;
  final AdoptedEnv env;
  final String? baseline, baselineError;
}

/// Reply to `timeline`: the project's moments, oldest first, and the span they cover.
final class TimelineMessage extends EngineMessage {
  const TimelineMessage({this.req, this.items = const [], this.first = 0, this.last = 0});
  @override
  final String? req;
  final List<HistoryItem> items;
  final int first, last;
}

/// Reply to `timeline_at`: what was current at [at] (null: nothing yet).
final class HistoryStateMessage extends EngineMessage {
  const HistoryStateMessage({
    this.req,
    this.at = 0,
    this.planRev,
    this.livePlanRev,
    this.assignRev,
    this.envPlan,
    this.readiness,
    this.gates = const {},
  });
  @override
  final String? req;
  final int at;
  final int? planRev, livePlanRev, assignRev, envPlan, readiness;

  /// `G1`, `G2`, `G3` → its last decision at [at], or null.
  final Map<String, GateAt?> gates;
}

/// One step's changed fields between two environment plans.
final class EnvStepChange {
  const EnvStepChange({required this.step, this.fields = const []});
  factory EnvStepChange.fromJson(Map<String, dynamic> j) => EnvStepChange(
    step: _str(j, 'step'),
    fields: [for (final f in _objects(j, 'fields')) PlanFieldChange.fromJson(f)],
  );
  final String step;
  final List<PlanFieldChange> fields;
}

/// What changes between two environment plans: steps added, removed and changed, and the isolation.
final class EnvRevisionDiff {
  const EnvRevisionDiff({
    this.added = const [],
    this.removed = const [],
    this.changed = const [],
    this.isolationFrom,
    this.isolationTo,
  });
  factory EnvRevisionDiff.fromJson(Map<String, dynamic> j) {
    final iso = _objectOrNull(j, 'isolation');
    return EnvRevisionDiff(
      added: _textList(j['added']),
      removed: _textList(j['removed']),
      changed: [for (final c in _objects(j, 'changed')) EnvStepChange.fromJson(c)],
      isolationFrom: iso == null ? null : _optText(iso, 'from'),
      isolationTo: iso == null ? null : _optText(iso, 'to'),
    );
  }
  final List<String> added, removed;
  final List<EnvStepChange> changed;
  final String? isolationFrom, isolationTo;

  bool get isEmpty => added.isEmpty && removed.isEmpty && changed.isEmpty && isolationFrom == isolationTo;
}

/// Reply to `compare_revisions`: two revisions of [kind] and what changes, as the diff of that kind.
final class RevisionCompareMessage extends EngineMessage {
  const RevisionCompareMessage({this.req, this.kind = 'plan', this.from, this.to, this.raw = const {}});
  @override
  final String? req;
  final String kind;
  final int? from, to;
  final Map<String, dynamic> raw;

  /// The diff for a `plan` compare.
  PlanDiff get planDiff => PlanDiff.fromJson({'from': from, 'to': to, ...raw});

  /// The diff for an `assign` compare.
  AssignDiff get assignDiff => AssignDiff.fromJson({'from': from, 'to': to, ...raw});

  /// The diff for an `env` compare.
  EnvRevisionDiff get envDiff => EnvRevisionDiff.fromJson(raw);
}

/// Reply to `plan_facets`: plan revision [rev] (with MIMAR+ [assignRev]) as facets with their
/// counts, and every brick's values.
final class PlanFacetsMessage extends EngineMessage {
  const PlanFacetsMessage({this.req, this.rev, this.assignRev, this.facets = const {}, this.items = const []});
  @override
  final String? req;
  final int? rev, assignRev;

  /// `status`, `pillar`, `risk`, `wave`, `route`, `model`, `role` → value → bricks.
  final Map<String, FacetCounts> facets;
  final List<FacetItem> items;
}

/// Parses the existing-projects message [type], or returns null when it isn't one.
EngineMessage? _existingMessage(String type, Map<String, dynamic> j) => switch (type) {
  'reconcile' => ReconcileMessage(
    req: _optStr(j, 'req'),
    state: ReconcileState.fromJson(j['state'] is Map ? _object(j, 'state') : j),
  ),
  'classification' => ClassificationMessage(
    req: _optStr(j, 'req'),
    classification: TaskClassification.fromJson(_object(j, 'classification')),
    saved: _bool(j, 'saved'),
  ),
  'impact' => ImpactMessage(
    req: _optStr(j, 'req'),
    request: _str(j, 'request'),
    impact: ImpactAnalysis.parse(j['impact']),
    saved: _bool(j, 'saved'),
  ),
  'flow_step' => FlowStepMessage(
    run: _str(j, 'run'),
    request: _str(j, 'request'),
    step: FlowStep.fromJson(_object(j, 'step')),
  ),
  'flow' => FlowMessage(req: _optStr(j, 'req'), flow: FlowRun.fromJson(_object(j, 'flow'))),
  'adopt_proposal' => AdoptProposalMessage(
    req: _optStr(j, 'req'),
    proposal: j['proposal'] is Map ? AdoptProposal.fromJson(_object(j, 'proposal')) : null,
  ),
  'adopted' => AdoptedMessage(
    req: _optStr(j, 'req'),
    request: _str(j, 'request'),
    planRev: _optInt(j, 'plan_rev'),
    written: _textList(j['written']),
    gate: j['gate'] is Map ? PlanGate.fromJson(_object(j, 'gate')) : null,
    env: AdoptedEnv.fromJson(_object(j, 'env')),
    baseline: _optText(j, 'baseline'),
    baselineError: _optText(j, 'baseline_error'),
  ),
  'timeline' => TimelineMessage(
    req: _optStr(j, 'req'),
    items: [for (final i in _objects(j, 'items')) HistoryItem.fromJson(i)],
    first: _int(j, 'first'),
    last: _int(j, 'last'),
  ),
  'timeline_state' => HistoryStateMessage(
    req: _optStr(j, 'req'),
    at: _int(j, 'at'),
    planRev: _optInt(j, 'plan_rev'),
    livePlanRev: _optInt(j, 'live_plan_rev'),
    assignRev: _optInt(j, 'assign_rev'),
    envPlan: _optInt(j, 'env_plan'),
    readiness: _optInt(j, 'readiness'),
    gates: {for (final e in _object(j, 'gates').entries) e.key: GateAt.parse(e.value)},
  ),
  'revision_compare' => RevisionCompareMessage(
    req: _optStr(j, 'req'),
    kind: _str(j, 'kind', 'plan'),
    from: _optInt(j, 'from'),
    to: _optInt(j, 'to'),
    raw: _object(j, 'diff'),
  ),
  'plan_facets' => PlanFacetsMessage(
    req: _optStr(j, 'req'),
    rev: _optInt(j, 'rev'),
    assignRev: _optInt(j, 'assign_rev'),
    facets: {for (final e in _object(j, 'facets').entries) e.key: _intMap(e.value)},
    items: [for (final i in _objects(j, 'items')) FacetItem.fromJson(i)],
  ),
  _ => null,
};
