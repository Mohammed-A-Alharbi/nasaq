// Planning (Al-Mukhattit) messages and commands: the MIMAR plan and its revisions, clarifying
// questions, validation, patches, AI edit proposals and gate G1 (engine-protocol.md, "Planning").
// Parsing is tolerant like the rest of the protocol: unknown fields are ignored and missing ones
// fall back to empty values.

part of 'protocol.dart';

int? _optInt(Map<String, dynamic> j, String k) {
  final v = j[k];
  if (v is int) return v;
  if (v is num && v.isFinite) return v.toInt();
  if (v is String) return int.tryParse(v);
  return null;
}

/// A text list that may also come as one string (`"review"`), or null/missing.
List<String> _textList(Object? v) {
  if (v == null) return const [];
  if (v is String) return v.isEmpty ? const [] : [v];
  if (v is List) {
    return [
      for (final e in v)
        if (e is Map) (e['text'] ?? e['id'] ?? e['code'] ?? '').toString() else if (e != null) e.toString(),
    ];
  }
  return [v.toString()];
}

/// The node levels of a MIMAR tree, top down.
const planNodeTypes = ['pillar', 'feature', 'story', 'brick'];

/// The type a child of a node of [type] has (`project` for the root); null under a brick.
String? childTypeOf(String type) => switch (type) {
  'project' => 'pillar',
  'pillar' => 'feature',
  'feature' => 'story',
  'story' => 'brick',
  _ => null,
};

/// The type a parent of a node of [type] has; `project` for a pillar.
String? parentTypeOf(String type) => switch (type) {
  'pillar' => 'project',
  'feature' => 'pillar',
  'story' => 'feature',
  'brick' => 'story',
  _ => null,
};

/// Brick states from `dispatched` on: the plan can't change them (rule E09).
const frozenStatuses = {'dispatched', 'building', 'verifying', 'in_review', 'done'};

/// One acceptance item: what must hold, and the command that checks it.
final class PlanCriterion {
  const PlanCriterion({required this.text, this.check});
  factory PlanCriterion.fromJson(Object? v) {
    if (v is Map) {
      final j = v.cast<String, dynamic>();
      final check = _optStr(j, 'check');
      return PlanCriterion(text: _str(j, 'text'), check: check == null || check.isEmpty ? null : check);
    }
    return PlanCriterion(text: v?.toString() ?? '');
  }
  final String text;
  final String? check;

  Map<String, Object?> toJson() => {'text': text, 'check': ?check};

  @override
  bool operator ==(Object other) => other is PlanCriterion && other.text == text && other.check == check;
  @override
  int get hashCode => Object.hash(text, check);
}

List<PlanCriterion> _criteria(Map<String, dynamic> j, String k) => [
  for (final e in (j[k] is List ? j[k] as List : const [])) PlanCriterion.fromJson(e),
];

/// What a brick's agent must read first: project [files], [sources] (`SRC1`), [contracts] and [notes].
final class BrickContext {
  const BrickContext({this.files = const [], this.sources = const [], this.contracts = const [], this.notes = ''});
  factory BrickContext.fromJson(Map<String, dynamic> j) => BrickContext(
    files: _textList(j['files']),
    sources: _textList(j['sources']),
    contracts: _textList(j['contracts']),
    notes: j['notes'] is List ? _textList(j['notes']).join('\n') : _str(j, 'notes'),
  );
  final List<String> files, sources, contracts;
  final String notes;

  bool get isEmpty => files.isEmpty && sources.isEmpty && contracts.isEmpty && notes.isEmpty;

  Map<String, Object?> toJson() => {'files': files, 'sources': sources, 'contracts': contracts, 'notes': notes};
}

/// Requests to the assigner (not orders): abilities a brick [needs] and the role it suggests.
final class BrickHints {
  const BrickHints({this.needs = const [], this.suggestedRole});
  factory BrickHints.fromJson(Map<String, dynamic> j) =>
      BrickHints(needs: _textList(j['needs']), suggestedRole: _optStr(j, 'suggested_role'));
  final List<String> needs;
  final String? suggestedRole;

  bool get isEmpty => needs.isEmpty && (suggestedRole == null || suggestedRole!.isEmpty);
}

/// The dual budget of a brick: agent turns, human review minutes, human-only hours, and how sure.
final class BrickEstimate {
  const BrickEstimate({this.aiTurns, this.reviewMin, this.humanHours, this.confidence = ''});
  factory BrickEstimate.fromJson(Map<String, dynamic> j) => BrickEstimate(
    aiTurns: _optInt(j, 'ai_turns'),
    reviewMin: _optInt(j, 'review_min'),
    humanHours: _optDouble(j, 'human_hours'),
    confidence: _str(j, 'confidence'),
  );
  final int? aiTurns, reviewMin;
  final double? humanHours;

  /// `low`, `medium` or `high`; empty when not given.
  final String confidence;

  bool get isEmpty => aiTurns == null && reviewMin == null && humanHours == null && confidence.isEmpty;

  Map<String, Object?> toJson() => {
    'ai_turns': ?aiTurns,
    'review_min': ?reviewMin,
    'human_hours': ?humanHours,
    if (confidence.isNotEmpty) 'confidence': confidence,
  };
}

/// One node of the MIMAR tree: a pillar, feature, story or brick, with its [children].
final class PlanNode {
  const PlanNode({
    required this.id,
    required this.type,
    this.title = '',
    this.status = 'draft',
    this.description = '',
    this.supersededReason,
    this.movedFrom,
    this.rollingWave = false,
    this.children = const [],
    this.asas = false,
    this.outcomes = const [],
    this.priority = '',
    this.value = '',
    this.statement = '',
    this.acceptance = const [],
    this.kind = '',
    this.deliverable = '',
    this.context = const BrickContext(),
    this.touches = const [],
    this.dependsOn = const [],
    this.follows,
    this.hints = const BrickHints(),
    this.risk = '',
    this.humanGate = const [],
    this.estimate = const BrickEstimate(),
  });

  factory PlanNode.fromJson(Map<String, dynamic> j) {
    final id = _str(j, 'id', _str(j, 'code'));
    return PlanNode(
      id: id,
      type: _str(j, 'type', 'brick'),
      title: _str(j, 'title'),
      status: _str(j, 'status', 'draft'),
      description: _str(j, 'description'),
      supersededReason: _optStr(j, 'superseded_reason'),
      movedFrom: _optStr(j, 'moved_from'),
      rollingWave: _bool(j, 'rolling_wave'),
      children: [for (final c in _objects(j, 'children')) PlanNode.fromJson(c)],
      asas: _bool(j, 'asas') || (id == '0' && _str(j, 'type') == 'pillar'),
      outcomes: _textList(j['outcomes']),
      priority: _str(j, 'priority'),
      value: _str(j, 'value'),
      statement: _str(j, 'statement'),
      acceptance: _criteria(j, 'acceptance'),
      kind: _str(j, 'kind'),
      deliverable: _str(j, 'deliverable'),
      context: BrickContext.fromJson(_object(j, 'context')),
      touches: _textList(j['touches']),
      dependsOn: _textList(j['depends_on']),
      follows: _optStr(j, 'follows'),
      hints: BrickHints.fromJson(_object(j, 'hints')),
      risk: _str(j, 'risk'),
      humanGate: _textList(j['human_gate']),
      estimate: BrickEstimate.fromJson(_object(j, 'estimate')),
    );
  }

  /// The WBS code (`1.2.1.3`); pillar `0` is Asas.
  final String id;

  /// `pillar`, `feature`, `story` or `brick`.
  final String type;
  final String title;

  /// `draft`, `ready`, `dispatched`, `building`, `verifying`, `in_review`, `done`, `blocked`,
  /// `rework` or `superseded`.
  final String status;
  final String description;
  final String? supersededReason, movedFrom;

  /// The branch may stop above bricks (far-term work).
  final bool rollingWave;
  final List<PlanNode> children;

  // Pillar.
  final bool asas;
  final List<String> outcomes;

  // Feature: `must`, `should`, `could` or `wont`, and the value statement.
  final String priority, value;

  // Story: the user story or enabler statement.
  final String statement;

  // Story and brick.
  final List<PlanCriterion> acceptance;

  // Brick.
  final String kind, deliverable;
  final BrickContext context;
  final List<String> touches, dependsOn;
  final String? follows;
  final BrickHints hints;

  /// `low`, `medium`, `high` or `critical`.
  final String risk;

  /// `none`, `review`, `approve_before`, `approve_after`; several when the risk needs them.
  final List<String> humanGate;
  final BrickEstimate estimate;

  bool get isBrick => type == 'brick';
  bool get superseded => status == 'superseded';
  bool get frozen => isBrick && frozenStatuses.contains(status);

  /// Whether this is pillar 0, or a node under it.
  bool get inAsas => asas || id == '0' || id.startsWith('0.');

  /// This node and everything under it, depth first.
  Iterable<PlanNode> get walk sync* {
    yield this;
    for (final c in children) {
      yield* c.walk;
    }
  }
}

/// A measurable outcome of the project (`O1`).
final class PlanOutcome {
  const PlanOutcome({required this.id, this.text = '', this.metric = ''});
  factory PlanOutcome.fromJson(Object? v) {
    if (v is! Map) return PlanOutcome(id: '', text: v?.toString() ?? '');
    final j = v.cast<String, dynamic>();
    return PlanOutcome(id: _str(j, 'id'), text: _str(j, 'text'), metric: _str(j, 'metric'));
  }
  final String id, text, metric;
}

/// A source the plan draws on (`SRC1`), and what it gives.
final class PlanSourceRef {
  const PlanSourceRef({required this.id, this.path = '', this.gives = ''});
  factory PlanSourceRef.fromJson(Object? v) {
    if (v is! Map) return PlanSourceRef(id: v?.toString() ?? '');
    final j = v.cast<String, dynamic>();
    return PlanSourceRef(id: _str(j, 'id'), path: _str(j, 'path'), gives: _str(j, 'gives'));
  }
  final String id, path, gives;
}

/// A project risk and its mitigation.
final class PlanRisk {
  const PlanRisk({this.text = '', this.mitigation = ''});
  factory PlanRisk.fromJson(Object? v) {
    if (v is! Map) return PlanRisk(text: v?.toString() ?? '');
    final j = v.cast<String, dynamic>();
    return PlanRisk(text: _str(j, 'text'), mitigation: _str(j, 'mitigation'));
  }
  final String text, mitigation;
}

/// The plan's root (level 0): vision, outcomes, constraints, assumptions, open questions, sources, risks.
final class PlanProject {
  const PlanProject({
    this.title = '',
    this.vision = '',
    this.outcomes = const [],
    this.constraints = const [],
    this.nonGoals = const [],
    this.assumptions = const [],
    this.openQuestions = const [],
    this.sources = const [],
    this.risks = const [],
  });
  factory PlanProject.fromJson(Map<String, dynamic> j) => PlanProject(
    title: _str(j, 'title'),
    vision: _str(j, 'vision'),
    outcomes: [for (final o in (j['outcomes'] is List ? j['outcomes'] as List : const [])) PlanOutcome.fromJson(o)],
    constraints: _textList(j['constraints']),
    nonGoals: _textList(j['non_goals']),
    assumptions: _textList(j['assumptions']),
    openQuestions: _textList(j['open_questions']),
    sources: [for (final s in (j['sources'] is List ? j['sources'] as List : const [])) PlanSourceRef.fromJson(s)],
    risks: [for (final r in (j['risks'] is List ? j['risks'] as List : const [])) PlanRisk.fromJson(r)],
  );
  final String title, vision;
  final List<PlanOutcome> outcomes;
  final List<String> constraints, nonGoals, assumptions, openQuestions;
  final List<PlanSourceRef> sources;
  final List<PlanRisk> risks;
}

/// A cycle: its goal, its review capacity in minutes, and the bricks planned in it.
final class PlanCycle {
  const PlanCycle({required this.id, this.goal = '', this.reviewCapacityMin, this.bricks = const []});
  factory PlanCycle.fromJson(Map<String, dynamic> j) => PlanCycle(
    id: _str(j, 'id'),
    goal: _str(j, 'goal'),
    reviewCapacityMin: _optInt(j, 'review_capacity_min'),
    bricks: _textList(j['bricks']),
  );
  final String id, goal;
  final int? reviewCapacityMin;
  final List<String> bricks;
}

/// Why a revision exists: [kind] `planner`, `edit`, `proposal` or `gate_edit`, [by] whom
/// (`user:<name>`, `agent:<name>`, `role:mukhattit`), a [summary] and the [proposal] it came from.
final class PlanCause {
  const PlanCause({this.kind = '', this.by = '', this.summary = '', this.proposal});
  factory PlanCause.fromJson(Map<String, dynamic> j) => PlanCause(
    kind: _str(j, 'kind'),
    by: _str(j, 'by'),
    summary: _str(j, 'summary'),
    proposal: _optStr(j, 'proposal'),
  );
  final String kind, by, summary;
  final String? proposal;
}

/// The planner role and model that wrote a revision, and what it spent.
final class PlannerInfo {
  const PlannerInfo({
    this.role = '',
    this.model = '',
    this.inputTokens = 0,
    this.outputTokens = 0,
    this.costUsd,
    this.calls = 0,
  });
  factory PlannerInfo.fromJson(Map<String, dynamic> j) => PlannerInfo(
    role: _str(j, 'role'),
    model: _str(j, 'model'),
    inputTokens: _int(j, 'input_tokens'),
    outputTokens: _int(j, 'output_tokens'),
    costUsd: _optDouble(j, 'cost_usd'),
    calls: _int(j, 'calls'),
  );
  final String role, model;
  final int inputTokens, outputTokens, calls;
  final double? costUsd;
}

/// A revision's header: its number and parent, request, mode, state, author and counts.
final class PlanMeta {
  const PlanMeta({
    this.rev = 0,
    this.parentRev,
    this.request = '',
    this.mode = '',
    this.state = 'valid',
    this.planner,
    this.errors = 0,
    this.warnings = 0,
    this.cause = const PlanCause(),
    this.createdUnix = 0,
  });
  factory PlanMeta.fromJson(Map<String, dynamic> j) {
    final v = _object(j, 'validator');
    return PlanMeta(
      rev: _int(j, 'rev'),
      parentRev: _optInt(j, 'parent_rev'),
      request: _str(j, 'request'),
      mode: _str(j, 'mode'),
      state: _str(j, 'state', 'valid'),
      planner: j['planner'] is Map ? PlannerInfo.fromJson(_object(j, 'planner')) : null,
      errors: _int(v, 'errors'),
      warnings: _int(v, 'warnings'),
      cause: PlanCause.fromJson(_object(j, 'cause')),
      createdUnix: _int(j, 'created_unix'),
    );
  }
  final int rev;
  final int? parentRev;
  final String request, mode;

  /// `valid` or `draft` (has validator errors).
  final String state;
  final PlannerInfo? planner;
  final int errors, warnings;
  final PlanCause cause;
  final int createdUnix;
}

/// A MIMAR plan (`mimar.yaml` as JSON): its header, the project block, cycles and the tree.
final class MimarPlan {
  MimarPlan({
    this.mimar = 1,
    this.meta = const PlanMeta(),
    this.project = const PlanProject(),
    this.cycles = const [],
    this.tree = const [],
  });
  factory MimarPlan.fromJson(Map<String, dynamic> j) => MimarPlan(
    mimar: j.containsKey('mimar') ? _int(j, 'mimar') : 1,
    meta: PlanMeta.fromJson(_object(j, 'meta')),
    project: PlanProject.fromJson(_object(j, 'project')),
    cycles: [for (final c in _objects(j, 'cycles')) PlanCycle.fromJson(c)],
    tree: [for (final n in _objects(j, 'tree')) PlanNode.fromJson(n)],
  );

  final int mimar;
  final PlanMeta meta;
  final PlanProject project;
  final List<PlanCycle> cycles;

  /// The pillars, each with its features, stories and bricks.
  final List<PlanNode> tree;

  late final Map<String, PlanNode> _byCode = {
    for (final p in tree)
      for (final n in p.walk) n.id: n,
  };

  late final Map<String, String> _parents = {for (final p in tree) ..._parentsOf(p)};

  static Map<String, String> _parentsOf(PlanNode n) => {
    for (final c in n.children) ...{c.id: n.id, ..._parentsOf(c)},
  };

  /// Every node, depth first.
  Iterable<PlanNode> get nodes => _byCode.values;

  /// The node with [code], if any.
  PlanNode? node(String code) => _byCode[code];

  /// The code of [code]'s parent; null for a pillar (its parent is the project).
  String? parentOf(String code) => _parents[code];

  /// The bricks, depth first.
  Iterable<PlanNode> get bricks => nodes.where((n) => n.isBrick);

  /// How many nodes of [type] are in the plan, superseded ones left out.
  int count(String type) => nodes.where((n) => n.type == type && !n.superseded).length;

  /// The review minutes every brick still in the plan needs.
  int get reviewMinutes => bricks.where((b) => !b.superseded).fold(0, (a, b) => a + (b.estimate.reviewMin ?? 0));

  /// The agent turns every brick still in the plan needs.
  int get aiTurns => bricks.where((b) => !b.superseded).fold(0, (a, b) => a + (b.estimate.aiTurns ?? 0));
}

/// One validator finding: a stable [rule] (`E04`, `W01`), on a [node] (a code, `project`, a cycle
/// id, or null for the whole plan).
final class PlanFinding {
  const PlanFinding({required this.rule, this.severity = 'error', this.node, this.message = '', this.hard = false});
  factory PlanFinding.fromJson(Map<String, dynamic> j) {
    final rule = _str(j, 'rule');
    final node = _optStr(j, 'node');
    return PlanFinding(
      rule: rule,
      severity: _str(j, 'severity', rule.startsWith('W') ? 'warning' : 'error'),
      node: node == null || node.isEmpty ? null : node,
      message: _str(j, 'message'),
      hard: _bool(j, 'hard'),
    );
  }
  final String rule, severity;
  final String? node;
  final String message;

  /// A W01 above 60 review minutes: split the brick.
  final bool hard;

  bool get isError => severity == 'error';
}

/// What the validator found: how many errors and warnings, and each finding (errors first).
final class PlanValidation {
  const PlanValidation({this.errors = 0, this.warnings = 0, this.findings = const []});
  factory PlanValidation.fromJson(Map<String, dynamic> j) {
    final findings = [for (final f in _objects(j, 'findings')) PlanFinding.fromJson(f)];
    return PlanValidation(
      errors: j.containsKey('errors') ? _int(j, 'errors') : findings.where((f) => f.isError).length,
      warnings: j.containsKey('warnings') ? _int(j, 'warnings') : findings.where((f) => !f.isError).length,
      findings: findings,
    );
  }
  final int errors, warnings;
  final List<PlanFinding> findings;

  /// The findings on node [code] (`project` for the project block).
  List<PlanFinding> on(String code) => [
    for (final f in findings)
      if (f.node == code) f,
  ];
}

/// A clarifying question; [defaultText] is the assumption the planner uses if it's skipped.
final class PlanQuestion {
  const PlanQuestion({required this.id, this.text = '', this.why = '', this.defaultText = ''});
  factory PlanQuestion.fromJson(Map<String, dynamic> j) => PlanQuestion(
    id: _str(j, 'id'),
    text: _str(j, 'text', _str(j, 'question')),
    why: _str(j, 'why'),
    defaultText: _str(j, 'default'),
  );
  final String id, text, why, defaultText;
}

/// One revision in the list (`list_plan_revisions`).
final class PlanRevision {
  const PlanRevision({
    required this.rev,
    this.parentRev,
    this.request = '',
    this.state = 'valid',
    this.errors = 0,
    this.warnings = 0,
    this.cause = const PlanCause(),
    this.createdUnix = 0,
    this.live = false,
  });
  factory PlanRevision.fromJson(Map<String, dynamic> j) => PlanRevision(
    rev: _int(j, 'rev'),
    parentRev: _optInt(j, 'parent_rev'),
    request: _str(j, 'request'),
    state: _str(j, 'state', 'valid'),
    errors: _int(j, 'errors'),
    warnings: _int(j, 'warnings'),
    cause: j['cause'] is Map ? PlanCause.fromJson(_object(j, 'cause')) : PlanCause(kind: _str(j, 'cause')),
    createdUnix: _int(j, 'created_unix'),
    live: _bool(j, 'live'),
  );
  final int rev;
  final int? parentRev;
  final String request, state;
  final int errors, warnings;
  final PlanCause cause;
  final int createdUnix;
  final bool live;
}

/// One field that differs between two revisions: its name (a dotted path for the project block and
/// cycles) and its value before and after (any JSON; null when absent).
final class PlanFieldChange {
  const PlanFieldChange({required this.field, this.from, this.to});
  factory PlanFieldChange.fromJson(Map<String, dynamic> j) =>
      PlanFieldChange(field: _str(j, 'field'), from: j['from'], to: j['to']);
  final String field;
  final Object? from, to;
}

/// A node a diff adds, under [parent] (null: a pillar).
final class PlanDiffAdded {
  const PlanDiffAdded({required this.code, this.type = '', this.title = '', this.parent});
  factory PlanDiffAdded.fromJson(Map<String, dynamic> j) => PlanDiffAdded(
    code: _str(j, 'code', _str(j, 'id')),
    type: _str(j, 'type'),
    title: _str(j, 'title'),
    parent: _optStr(j, 'parent'),
  );
  final String code, type, title;
  final String? parent;
}

/// A node whose fields a diff changes.
final class PlanDiffChanged {
  const PlanDiffChanged({required this.code, this.fields = const []});
  factory PlanDiffChanged.fromJson(Map<String, dynamic> j) => PlanDiffChanged(
    code: _str(j, 'code', _str(j, 'id')),
    fields: [for (final f in _objects(j, 'fields')) PlanFieldChange.fromJson(f)],
  );
  final String code;
  final List<PlanFieldChange> fields;
}

/// A node a diff moves from parent [from] to parent [to].
final class PlanDiffMoved {
  const PlanDiffMoved({required this.code, this.from, this.to});
  factory PlanDiffMoved.fromJson(Map<String, dynamic> j) =>
      PlanDiffMoved(code: _str(j, 'code', _str(j, 'id')), from: _optStr(j, 'from'), to: _optStr(j, 'to'));
  final String code;
  final String? from, to;
}

/// A node a diff supersedes, and why.
final class PlanDiffSuperseded {
  const PlanDiffSuperseded({required this.code, this.reason = ''});
  factory PlanDiffSuperseded.fromJson(Map<String, dynamic> j) =>
      PlanDiffSuperseded(code: _str(j, 'code', _str(j, 'id')), reason: _str(j, 'reason'));
  final String code, reason;
}

/// What changes between revision [from] and [to] (or what a patch would change).
final class PlanDiff {
  const PlanDiff({
    this.from,
    this.to,
    this.added = const [],
    this.changed = const [],
    this.moved = const [],
    this.superseded = const [],
    this.other = const [],
  });
  factory PlanDiff.fromJson(Map<String, dynamic> j) => PlanDiff(
    from: _optInt(j, 'from'),
    to: _optInt(j, 'to'),
    added: [for (final a in _objects(j, 'added')) PlanDiffAdded.fromJson(a)],
    changed: [for (final c in _objects(j, 'changed')) PlanDiffChanged.fromJson(c)],
    moved: [for (final m in _objects(j, 'moved')) PlanDiffMoved.fromJson(m)],
    superseded: [for (final s in _objects(j, 'superseded')) PlanDiffSuperseded.fromJson(s)],
    other: [for (final o in _objects(j, 'other')) PlanFieldChange.fromJson(o)],
  );
  final int? from, to;
  final List<PlanDiffAdded> added;
  final List<PlanDiffChanged> changed;
  final List<PlanDiffMoved> moved;
  final List<PlanDiffSuperseded> superseded;

  /// Project-block and cycle changes, as dotted paths.
  final List<PlanFieldChange> other;

  bool get isEmpty => added.isEmpty && changed.isEmpty && moved.isEmpty && superseded.isEmpty && other.isEmpty;

  /// How each node changes, by code: `added`, `changed`, `moved` or `superseded`.
  Map<String, String> get marks => {
    for (final c in changed) c.code: 'changed',
    for (final m in moved) m.code: 'moved',
    for (final a in added) a.code: 'added',
    for (final s in superseded) s.code: 'superseded',
  };
}

/// An AI edit proposal: the planner's patch for an [instruction], with its [rationale], [diff] and
/// [validation]; [status] `open`, `accepted`, `rejected` or `stale`.
final class PlanProposal {
  const PlanProposal({
    required this.id,
    this.baseRev,
    this.instruction = '',
    this.nodes = const [],
    this.status = 'open',
    this.rationale = '',
    this.patch,
    this.validation = const PlanValidation(),
    this.diff = const PlanDiff(),
    this.model = '',
    this.costUsd,
    this.createdUnix = 0,
    this.decidedUnix,
    this.acceptedRev,
    this.comment,
  });
  factory PlanProposal.fromJson(Map<String, dynamic> j) => PlanProposal(
    id: _str(j, 'id'),
    baseRev: _optInt(j, 'base_rev'),
    instruction: _str(j, 'instruction'),
    nodes: _textList(j['nodes']),
    status: _str(j, 'status', 'open'),
    rationale: _str(j, 'rationale'),
    patch: j['patch'] is Map ? _object(j, 'patch') : null,
    validation: PlanValidation.fromJson(_object(j, 'validation')),
    diff: PlanDiff.fromJson(_object(j, 'diff')),
    model: _str(j, 'model'),
    costUsd: _optDouble(j, 'cost_usd'),
    createdUnix: _int(j, 'created_unix'),
    decidedUnix: _optInt(j, 'decided_unix'),
    acceptedRev: _optInt(j, 'accepted_rev'),
    comment: _optStr(j, 'comment'),
  );
  final String id;
  final int? baseRev;
  final String instruction;

  /// The codes the instruction was about; empty for the whole plan.
  final List<String> nodes;
  final String status, rationale;
  final Map<String, dynamic>? patch;
  final PlanValidation validation;
  final PlanDiff diff;
  final String model;
  final double? costUsd;
  final int createdUnix;
  final int? decidedUnix, acceptedRev;
  final String? comment;

  bool get open => status == 'open';
}

/// One G1 decision: [decision] `approve`, `approve_with_edits`, `send_back` or `cancel`.
final class PlanGateDecision {
  const PlanGateDecision({required this.decision, this.rev, this.by = '', this.comment = '', this.unix = 0});
  factory PlanGateDecision.fromJson(Map<String, dynamic> j) => PlanGateDecision(
    decision: _str(j, 'decision'),
    rev: _optInt(j, 'rev'),
    by: _str(j, 'by'),
    comment: _str(j, 'comment'),
    unix: _int(j, 'unix'),
  );
  final String decision;
  final int? rev;
  final String by, comment;
  final int unix;
}

/// Gate G1 for a request's plan: [status] `none`, `awaiting`, `approved`, `sent_back` or
/// `cancelled`; [auto] when policy approved it.
final class PlanGate {
  const PlanGate({
    this.gate = 'G1',
    this.request = '',
    this.rev,
    this.status = 'none',
    this.auto = false,
    this.decisions = const [],
    this.delta,
  });
  factory PlanGate.fromJson(Map<String, dynamic> j) => PlanGate(
    gate: _str(j, 'gate', 'G1'),
    request: _str(j, 'request'),
    rev: _optInt(j, 'rev'),
    status: _str(j, 'status', 'none'),
    auto: _bool(j, 'auto'),
    decisions: [for (final d in _objects(j, 'decisions')) PlanGateDecision.fromJson(d)],
    delta: PlanGateDelta.parse(j['delta']),
  );
  final String gate, request;
  final int? rev;
  final String status;
  final bool auto;
  final List<PlanGateDecision> decisions;

  /// What a delta revision changes (null for a first revision).
  final PlanGateDelta? delta;

  bool get awaiting => status == 'awaiting';
}

/// A planning mode as data (`lamha`…): its names, how many questions it may ask, whether it runs a
/// critic pass, and the structure it aims for.
final class PlanningMode {
  const PlanningMode({
    required this.id,
    this.en = '',
    this.ar = '',
    this.questions = 0,
    this.critic = false,
    this.depth = '',
    this.bricksMin,
    this.bricksMax,
    this.route = '',
    this.source = 'builtin',
  });
  factory PlanningMode.fromJson(Map<String, dynamic> j) {
    final d = _object(j, 'display');
    final b = _object(j, 'bricks');
    return PlanningMode(
      id: _str(j, 'id'),
      en: _str(d, 'en'),
      ar: _str(d, 'ar'),
      questions: _int(j, 'questions'),
      critic: _bool(j, 'critic'),
      depth: _str(j, 'depth'),
      bricksMin: _optInt(b, 'min'),
      bricksMax: _optInt(b, 'max'),
      route: _str(j, 'route'),
      source: _str(j, 'source', 'builtin'),
    );
  }
  final String id, en, ar;
  final int questions;
  final bool critic;
  final String depth;
  final int? bricksMin, bricksMax;
  final String route, source;
}

/// One operation of a plan patch.
sealed class PlanOp {
  const PlanOp();
  Map<String, Object?> toJson();
}

/// Adds [node] (a map with `type`, `title`…) under [parent] (null: a pillar); [ref] names it for
/// later ops as `@ref`.
final class AddOp extends PlanOp {
  const AddOp({required this.parent, required this.node, this.ref});
  final String? parent;
  final Map<String, Object?> node;
  final String? ref;
  @override
  Map<String, Object?> toJson() => {'op': 'add', 'parent': parent, 'ref': ?ref, 'node': node};
}

/// Replaces fields of node [code] (`project` for the project block); a null value removes one.
final class UpdateOp extends PlanOp {
  const UpdateOp({required this.code, required this.set});
  final String code;
  final Map<String, Object?> set;
  @override
  Map<String, Object?> toJson() => {'op': 'update', 'code': code, 'set': set};
}

/// Moves node [code] under parent [to]; it keeps its code.
final class MoveOp extends PlanOp {
  const MoveOp({required this.code, required this.to});
  final String code, to;
  @override
  Map<String, Object?> toJson() => {'op': 'move', 'code': code, 'to': to};
}

/// Marks node [code] and everything under it superseded, with [reason]. Nothing is deleted.
final class SupersedeOp extends PlanOp {
  const SupersedeOp({required this.code, required this.reason});
  final String code, reason;
  @override
  Map<String, Object?> toJson() => {'op': 'supersede', 'code': code, 'reason': reason};
}

/// A patch against the live revision [baseRev]: what `edit_plan` and `decide_plan_gate` take.
final class PlanPatch {
  const PlanPatch({this.baseRev, this.summary = '', required this.ops});
  final int? baseRev;
  final String summary;
  final List<PlanOp> ops;

  Map<String, Object?> toJson() => {
    'patch': 1,
    'base_rev': ?baseRev,
    if (summary.isNotEmpty) 'summary': summary,
    'ops': [for (final o in ops) o.toJson()],
  };
}

/// Reply to `get_plan`, and after a planner run: revision [rev] (null when there's no plan yet).
final class PlanMessage extends EngineMessage {
  const PlanMessage({
    this.req,
    this.rev,
    this.liveRev,
    this.state = 'valid',
    this.request = '',
    this.gate = 'none',
    this.plan,
    this.validation = const PlanValidation(),
    this.markdown,
  });
  @override
  final String? req;
  final int? rev, liveRev;

  /// `valid` or `draft`.
  final String state;
  final String request;

  /// G1's status: `none`, `awaiting`, `approved`, `sent_back` or `cancelled`.
  final String gate;
  final MimarPlan? plan;
  final PlanValidation validation;
  final String? markdown;

  bool get isLive => rev != null && rev == liveRev;
}

/// The planner needs answers for [request] before it can plan.
final class PlanQuestionsMessage extends EngineMessage {
  const PlanQuestionsMessage({
    this.req,
    required this.request,
    this.mode = '',
    this.limit = 0,
    this.questions = const [],
  });
  @override
  final String? req;
  final String request, mode;

  /// The most questions the mode asks.
  final int limit;
  final List<PlanQuestion> questions;
}

/// Reply to `validate_plan`.
final class PlanValidationMessage extends EngineMessage {
  const PlanValidationMessage({this.req, this.rev, this.validation = const PlanValidation()});
  @override
  final String? req;
  final int? rev;
  final PlanValidation validation;
}

/// Reply to `list_plan_revisions`, newest first.
final class PlanRevisionsMessage extends EngineMessage {
  const PlanRevisionsMessage({this.req, this.liveRev, this.items = const []});
  @override
  final String? req;
  final int? liveRev;
  final List<PlanRevision> items;
}

/// Reply to `diff_plan`.
final class PlanDiffMessage extends EngineMessage {
  const PlanDiffMessage({this.req, required this.diff});
  @override
  final String? req;
  final PlanDiff diff;
}

/// A patch made revision [rev]: [state] `valid` (now [liveRev]) or `draft` (it broke a rule).
final class PlanEditedMessage extends EngineMessage {
  const PlanEditedMessage({
    this.req,
    required this.rev,
    this.state = 'valid',
    this.liveRev,
    this.validation = const PlanValidation(),
    this.diff = const PlanDiff(),
  });
  @override
  final String? req;
  final int rev;
  final String state;
  final int? liveRev;
  final PlanValidation validation;
  final PlanDiff diff;

  bool get draft => state == 'draft';
}

/// Reply to `propose_plan_edit`: the planner's proposal.
final class PlanProposalMessage extends EngineMessage {
  const PlanProposalMessage({this.req, required this.proposal});
  @override
  final String? req;
  final PlanProposal proposal;
}

/// Reply to `list_plan_proposals`, newest first.
final class PlanProposalsMessage extends EngineMessage {
  const PlanProposalsMessage({this.req, this.items = const []});
  @override
  final String? req;
  final List<PlanProposal> items;
}

/// Gate G1's state: reply to `get_plan_gate` and `decide_plan_gate`, and after a planner run.
final class PlanGateMessage extends EngineMessage {
  const PlanGateMessage({this.req, required this.gate});
  @override
  final String? req;
  final PlanGate gate;
}

/// Reply to `list_planning_modes`.
final class PlanningModesMessage extends EngineMessage {
  const PlanningModesMessage({this.req, this.items = const []});
  @override
  final String? req;
  final List<PlanningMode> items;
}

/// Parses the planning message [type], or returns null when it isn't one.
EngineMessage? _planMessage(String type, Map<String, dynamic> j) => switch (type) {
  'plan' => PlanMessage(
    req: _optStr(j, 'req'),
    rev: _optInt(j, 'rev'),
    liveRev: _optInt(j, 'live_rev'),
    state: _str(j, 'state', 'valid'),
    request: _str(j, 'request'),
    gate: _str(j, 'gate', 'none'),
    plan: j['plan'] is Map ? MimarPlan.fromJson(_object(j, 'plan')) : null,
    validation: PlanValidation.fromJson(_object(j, 'validation')),
    markdown: _optStr(j, 'markdown'),
  ),
  'plan_questions' => PlanQuestionsMessage(
    req: _optStr(j, 'req'),
    request: _str(j, 'request'),
    mode: _str(j, 'mode'),
    limit: _int(j, 'limit'),
    questions: [for (final q in _objects(j, 'questions')) PlanQuestion.fromJson(q)],
  ),
  'plan_validation' => PlanValidationMessage(
    req: _optStr(j, 'req'),
    rev: _optInt(j, 'rev'),
    validation: PlanValidation.fromJson(_object(j, 'validation')),
  ),
  'plan_revisions' => PlanRevisionsMessage(
    req: _optStr(j, 'req'),
    liveRev: _optInt(j, 'live_rev'),
    items: [for (final r in _objects(j, 'items')) PlanRevision.fromJson(r)],
  ),
  // The diff's fields sit beside `req`; an object under `diff` is read too.
  'plan_diff' => PlanDiffMessage(
    req: _optStr(j, 'req'),
    diff: PlanDiff.fromJson(j['diff'] is Map ? _object(j, 'diff') : j),
  ),
  'plan_edited' => PlanEditedMessage(
    req: _optStr(j, 'req'),
    rev: _int(j, 'rev'),
    state: _str(j, 'state', 'valid'),
    liveRev: _optInt(j, 'live_rev'),
    validation: PlanValidation.fromJson(_object(j, 'validation')),
    diff: PlanDiff.fromJson(_object(j, 'diff')),
  ),
  'plan_proposal' => PlanProposalMessage(
    req: _optStr(j, 'req'),
    proposal: PlanProposal.fromJson(_object(j, 'proposal')),
  ),
  'plan_proposals' => PlanProposalsMessage(
    req: _optStr(j, 'req'),
    items: [for (final p in _objects(j, 'items')) PlanProposal.fromJson(p)],
  ),
  'plan_gate' => PlanGateMessage(req: _optStr(j, 'req'), gate: PlanGate.fromJson(j)),
  'planning_modes' => PlanningModesMessage(
    req: _optStr(j, 'req'),
    items: [for (final m in _objects(j, 'items')) PlanningMode.fromJson(m)],
  ),
  _ => null,
};
