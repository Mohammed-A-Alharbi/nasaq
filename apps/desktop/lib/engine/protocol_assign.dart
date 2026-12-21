// Assignment (Al-Muwazzi) messages and commands: MIMAR+ and its revisions, pins, re-assignment,
// budget options, stale bricks and gate G2 (engine-protocol.md, "Assignment"). Parsing is tolerant
// like the rest of the protocol: unknown fields are ignored and missing ones fall back to empty
// values.

part of 'protocol.dart';

/// The routes a brick's model can take, cheapest first.
const assignRoutes = ['fast', 'balanced', 'smart'];

/// A binding a brick is pinned to: `route:<name>`, `provider:model` or `human`.
String routeBinding(String route) => 'route:$route';

/// Text fields of [j] that may be missing, null or a number.
String? _optText(Map<String, dynamic> j, String k) {
  final v = j[k];
  if (v == null) return null;
  final s = v.toString();
  return s.isEmpty ? null : s;
}

Map<String, int> _intMap(Object? v) {
  if (v is! Map) return const {};
  return {
    for (final e in v.entries)
      if (e.value is num)
        '${e.key}': (e.value as num).toInt()
      else if (int.tryParse('${e.value}') != null)
        '${e.key}': int.parse('${e.value}'),
  };
}

Map<String, String> _textMap(Object? v) {
  if (v is! Map) return const {};
  return {
    for (final e in v.entries)
      if (e.value != null) '${e.key}': '${e.value}',
  };
}

/// Why an assignment revision exists: [kind] `assign`, `pin`, `unpin`, `reassign`, `option` or
/// `gate_edit`, [by] whom (`user:<name>`, `agent:<name>`, `role:muwazzi`) and a [summary].
final class AssignCause {
  const AssignCause({this.kind = '', this.by = '', this.summary = ''});
  factory AssignCause.fromJson(Object? v) {
    if (v is! Map) return AssignCause(kind: v?.toString() ?? '');
    final j = v.cast<String, dynamic>();
    return AssignCause(kind: _str(j, 'kind'), by: _str(j, 'by'), summary: _str(j, 'summary'));
  }
  final String kind, by, summary;
}

/// The assigner role and model that reviewed a revision's scores, and what it spent. [model] is
/// null and [reviewed] false when no model call was made; [error] when the call failed.
final class AssignerInfo {
  const AssignerInfo({
    this.role = '',
    this.model,
    this.reviewed = false,
    this.inputTokens = 0,
    this.outputTokens = 0,
    this.costUsd,
    this.error,
  });
  factory AssignerInfo.fromJson(Map<String, dynamic> j) => AssignerInfo(
    role: _str(j, 'role'),
    model: _optText(j, 'model'),
    reviewed: _bool(j, 'reviewed'),
    inputTokens: _int(j, 'input_tokens'),
    outputTokens: _int(j, 'output_tokens'),
    costUsd: _optDouble(j, 'cost_usd'),
    error: _optText(j, 'error'),
  );
  final String role;
  final String? model;
  final bool reviewed;
  final int inputTokens, outputTokens;
  final double? costUsd;
  final String? error;
}

/// An assignment revision's header: its number and parent, the plan revision and request it was
/// made for, its state, cause and assigner.
final class AssignMeta {
  const AssignMeta({
    this.rev = 0,
    this.parentRev,
    this.planRev,
    this.request = '',
    this.state = 'ready',
    this.cause = const AssignCause(),
    this.assigner,
    this.createdUnix = 0,
  });
  factory AssignMeta.fromJson(Map<String, dynamic> j) => AssignMeta(
    rev: _int(j, 'rev'),
    parentRev: _optInt(j, 'parent_rev'),
    planRev: _optInt(j, 'plan_rev'),
    request: _str(j, 'request'),
    state: _str(j, 'state', 'ready'),
    cause: AssignCause.fromJson(j['cause']),
    assigner: j['assigner'] is Map ? AssignerInfo.fromJson(_object(j, 'assigner')) : null,
    createdUnix: _int(j, 'created_unix'),
  );
  final int rev;
  final int? parentRev, planRev;
  final String request;

  /// `ready`, `needs_input` (see the unassignable items) or `sent_back`.
  final String state;
  final AssignCause cause;
  final AssignerInfo? assigner;
  final int createdUnix;
}

/// The coordinator (Al-Munassiq) for the run: its route and model, null for a single-agent run.
final class AssignCoordinator {
  const AssignCoordinator({this.role = '', this.route, this.resolved, this.reason = ''});
  factory AssignCoordinator.fromJson(Map<String, dynamic> j) => AssignCoordinator(
    role: _str(j, 'role'),
    route: _optText(j, 'route'),
    resolved: _optText(j, 'resolved'),
    reason: _str(j, 'reason'),
  );
  final String role;
  final String? route, resolved;
  final String reason;

  /// No coordinator: one agent runs the bricks in order.
  bool get single => route == null && resolved == null;
}

/// A wave: bricks that run in parallel. [kind] `foundation` (W0, Asas), `parallel` or `serial`;
/// [reasons] say why bricks were moved out of it.
final class AssignWave {
  const AssignWave({required this.id, this.kind = '', this.bricks = const [], this.reviewMin, this.reasons = const []});
  factory AssignWave.fromJson(Map<String, dynamic> j) => AssignWave(
    id: _str(j, 'id'),
    kind: _str(j, 'kind'),
    bricks: _textList(j['bricks']),
    reviewMin: _optInt(j, 'review_min'),
    reasons: _textList(j['reasons']),
  );
  final String id, kind;
  final List<String> bricks;
  final int? reviewMin;
  final List<String> reasons;

  bool get foundation => kind == 'foundation' || id == 'W0';
}

/// A dependency the waves added: [brick] runs after [after] because their touch sets overlap.
final class AddedDependency {
  const AddedDependency({required this.brick, required this.after, this.reason = ''});
  factory AddedDependency.fromJson(Map<String, dynamic> j) =>
      AddedDependency(brick: _str(j, 'brick'), after: _str(j, 'after'), reason: _str(j, 'reason'));
  final String brick, after, reason;
}

/// A review's change to a difficulty score: [by] points, why, and the model that suggested it.
final class DifficultyAdjust {
  const DifficultyAdjust({this.by = 0, this.reason = '', this.model});
  factory DifficultyAdjust.fromJson(Map<String, dynamic> j) =>
      DifficultyAdjust(by: _int(j, 'by'), reason: _str(j, 'reason'), model: _optText(j, 'model'));
  final int by;
  final String reason;
  final String? model;
}

/// A brick's difficulty: the [score] (1–10) its route is chosen by, the computed [base], each
/// factor's points and the review's [adjusted] change.
final class AssignDifficulty {
  const AssignDifficulty({this.score = 0, this.base, this.factors = const {}, this.adjusted});
  factory AssignDifficulty.fromJson(Object? v) {
    if (v is num) return AssignDifficulty(score: v.toInt());
    if (v is! Map) return const AssignDifficulty();
    final j = v.cast<String, dynamic>();
    return AssignDifficulty(
      score: _int(j, 'score'),
      base: _optInt(j, 'base'),
      factors: _intMap(j['factors']),
      adjusted: j['adjusted'] is Map ? DifficultyAdjust.fromJson(_object(j, 'adjusted')) : null,
    );
  }
  final int score;
  final int? base;
  final Map<String, int> factors;
  final DifficultyAdjust? adjusted;
}

/// The difficulty factors in the order pipeline.md §7.2 lists them, with their most points.
const difficultyFactors = [
  ('reasoning', 2),
  ('blast', 2),
  ('context', 1),
  ('novelty', 1),
  ('risk', 3),
  ('verification', 1),
];

/// After how many failed attempts a brick moves to the route [to] (the next one up, or `human`).
final class AssignEscalate {
  const AssignEscalate({this.afterFailures, this.to = ''});
  factory AssignEscalate.fromJson(Map<String, dynamic> j) =>
      AssignEscalate(afterFailures: _optInt(j, 'after_failures'), to: _str(j, 'to'));
  final int? afterFailures;
  final String to;

  bool get isEmpty => afterFailures == null && to.isEmpty;
}

/// The model a brick gets: its [route], the [resolved] `provider:model` (null when none
/// qualifies), the [fallback] list, the escalation rule, the [pin] set by hand and the reasons.
final class AssignModelChoice {
  const AssignModelChoice({
    this.route,
    this.resolved,
    this.fallback = const [],
    this.escalate = const AssignEscalate(),
    this.pin,
    this.reasons = const [],
  });
  factory AssignModelChoice.fromJson(Object? v) {
    if (v is String) return AssignModelChoice(resolved: v);
    if (v is! Map) return const AssignModelChoice();
    final j = v.cast<String, dynamic>();
    return AssignModelChoice(
      route: _optText(j, 'route'),
      resolved: _optText(j, 'resolved'),
      fallback: _textList(j['fallback']),
      escalate: AssignEscalate.fromJson(_object(j, 'escalate')),
      pin: _optText(j, 'pin'),
      reasons: _textList(j['reasons']),
    );
  }
  final String? route, resolved;
  final List<String> fallback;
  final AssignEscalate escalate;

  /// `route:smart`, `provider:model` or `human` when pinned by hand.
  final String? pin;
  final List<String> reasons;

  bool get pinned => pin != null;
}

/// What a brick is expected to spend: tokens and USD (each USD null without a price).
final class AssignEstimate {
  const AssignEstimate({
    this.aiTurns,
    this.inputTokens,
    this.cachedInputTokens,
    this.outputTokens,
    this.modelUsd,
    this.verifierUsd,
    this.aiCostUsd,
  });
  factory AssignEstimate.fromJson(Map<String, dynamic> j) => AssignEstimate(
    aiTurns: _optInt(j, 'ai_turns'),
    inputTokens: _optInt(j, 'input_tokens'),
    cachedInputTokens: _optInt(j, 'cached_input_tokens'),
    outputTokens: _optInt(j, 'output_tokens'),
    modelUsd: _optDouble(j, 'model_usd'),
    verifierUsd: _optDouble(j, 'verifier_usd'),
    aiCostUsd: _optDouble(j, 'ai_cost_usd'),
  );
  final int? aiTurns, inputTokens, cachedInputTokens, outputTokens;
  final double? modelUsd, verifierUsd, aiCostUsd;
}

/// The agent that checks a brick, its route and model, and whether that model must differ.
final class AssignVerifier {
  const AssignVerifier({this.agent = '', this.route, this.resolved, this.differentModel = false});
  factory AssignVerifier.fromJson(Map<String, dynamic> j) => AssignVerifier(
    agent: _str(j, 'agent'),
    route: _optText(j, 'route'),
    resolved: _optText(j, 'resolved'),
    differentModel: _bool(j, 'different_model'),
  );
  final String agent;
  final String? route, resolved;
  final bool differentModel;
}

/// One brick's assignment in MIMAR+: difficulty, agent, autonomy, model, estimate, what it needs
/// (capabilities, Hiraf, tools, MCP, connections), worktree, verifier, reasons and stale flag.
final class BrickAssignment {
  const BrickAssignment({
    this.difficulty = const AssignDifficulty(),
    this.agent = '',
    this.autonomy,
    this.model = const AssignModelChoice(),
    this.estimate = const AssignEstimate(),
    this.needs = const [],
    this.hiraf = const [],
    this.tools = const [],
    this.mcp = const [],
    this.connections = const [],
    this.worktree = false,
    this.verifier,
    this.reasons = const [],
    this.fingerprint = '',
    this.stale = false,
  });
  factory BrickAssignment.fromJson(Map<String, dynamic> j) => BrickAssignment(
    difficulty: AssignDifficulty.fromJson(j['difficulty']),
    agent: _str(j, 'agent'),
    autonomy: _optInt(j, 'autonomy'),
    model: AssignModelChoice.fromJson(j['model']),
    estimate: AssignEstimate.fromJson(_object(j, 'estimate')),
    needs: _textList(j['needs']),
    hiraf: _textList(j['hiraf']),
    tools: _textList(j['tools']),
    mcp: _textList(j['mcp']),
    connections: _textList(j['connections']),
    worktree: _bool(j, 'worktree'),
    verifier: j['verifier'] is Map ? AssignVerifier.fromJson(_object(j, 'verifier')) : null,
    reasons: _textList(j['reasons']),
    fingerprint: _str(j, 'fingerprint'),
    stale: _bool(j, 'stale'),
  );
  final AssignDifficulty difficulty;

  /// `hirfa:core-agents/implementer@1`, or `human` when a person builds it.
  final String agent;
  final int? autonomy;
  final AssignModelChoice model;
  final AssignEstimate estimate;
  final List<String> needs, hiraf, tools, mcp, connections;
  final bool worktree;
  final AssignVerifier? verifier;
  final List<String> reasons;
  final String fingerprint;
  final bool stale;

  bool get human => agent == 'human' || model.pin == 'human';
}

/// One brick a budget option moves: from a route and model to another, and what it saves.
final class BudgetChange {
  const BudgetChange({required this.brick, this.fromRoute, this.fromModel, this.toRoute, this.toModel, this.savesUsd});
  factory BudgetChange.fromJson(Map<String, dynamic> j) {
    final from = _object(j, 'from'), to = _object(j, 'to');
    return BudgetChange(
      brick: _str(j, 'brick'),
      fromRoute: _optText(from, 'route'),
      fromModel: _optText(from, 'model'),
      toRoute: _optText(to, 'route'),
      toModel: _optText(to, 'model'),
      savesUsd: _optDouble(j, 'saves_usd'),
    );
  }
  final String brick;
  final String? fromRoute, fromModel, toRoute, toModel;
  final double? savesUsd;
}

/// A way back under the cap when over budget: [kind] `cheaper_routes`, `fewer_bricks` or
/// `raise_cap`, its new estimate, what it saves, the bricks it moves or defers, and the new cap.
final class BudgetOption {
  const BudgetOption({
    required this.id,
    this.kind = '',
    this.summary = '',
    this.estimatedUsd,
    this.savesUsd,
    this.withinCap = false,
    this.capUsd,
    this.defer = const [],
    this.changes = const [],
  });
  factory BudgetOption.fromJson(Map<String, dynamic> j) => BudgetOption(
    id: _str(j, 'id'),
    kind: _str(j, 'kind'),
    summary: _str(j, 'summary'),
    estimatedUsd: _optDouble(j, 'estimated_usd'),
    savesUsd: _optDouble(j, 'saves_usd'),
    withinCap: _bool(j, 'within_cap'),
    capUsd: _optDouble(j, 'cap_usd'),
    defer: _textList(j['defer']),
    changes: [for (final c in _objects(j, 'changes')) BudgetChange.fromJson(c)],
  );
  final String id, kind, summary;
  final double? estimatedUsd, savesUsd;
  final bool withinCap;
  final double? capUsd;
  final List<String> defer;
  final List<BudgetChange> changes;
}

/// The cost against the cap: [estimatedUsd] of [capUsd] (from [capSource] `request`, `project`,
/// `option` or `none`), bricks without a price, the per-brick cap, parallelism, review minutes, and
/// the [options] when [over].
final class AssignBudget {
  const AssignBudget({
    this.capUsd,
    this.capSource = 'none',
    this.estimatedUsd,
    this.complete = true,
    this.unpriced = const [],
    this.perBrickCapUsd,
    this.overBrickCap = const [],
    this.maxParallelAgents,
    this.reviewMin,
    this.reviewCapacityMin,
    this.over = false,
    this.options = const [],
  });
  factory AssignBudget.fromJson(Map<String, dynamic> j) {
    final cap = _optDouble(j, 'ai_cost_usd_cap');
    final est = _optDouble(j, 'estimated_usd');
    return AssignBudget(
      capUsd: cap,
      capSource: _str(j, 'cap_source', cap == null ? 'none' : 'project'),
      estimatedUsd: est,
      complete: j.containsKey('complete') ? _bool(j, 'complete') : true,
      unpriced: _textList(j['unpriced']),
      perBrickCapUsd: _optDouble(j, 'per_brick_cap_usd'),
      overBrickCap: _textList(j['over_brick_cap']),
      maxParallelAgents: _optInt(j, 'max_parallel_agents'),
      reviewMin: _optInt(j, 'review_min'),
      reviewCapacityMin: _optInt(j, 'review_capacity_min'),
      over: j.containsKey('over') ? _bool(j, 'over') : (cap != null && est != null && est > cap),
      options: [for (final o in _objects(j, 'options')) BudgetOption.fromJson(o)],
    );
  }
  final double? capUsd;
  final String capSource;
  final double? estimatedUsd;
  final bool complete;
  final List<String> unpriced;
  final double? perBrickCapUsd;
  final List<String> overBrickCap;
  final int? maxParallelAgents, reviewMin, reviewCapacityMin;
  final bool over;
  final List<BudgetOption> options;
}

/// What Stage 3 (Al-Muassis) will set up: isolation, runtimes, tools, Hiraf, MCP servers,
/// connections (those [toConnect] aren't set up yet), services and ports.
final class AssignRequirements {
  const AssignRequirements({
    this.isolation = '',
    this.isolationReason = '',
    this.runtimes = const {},
    this.systemTools = const [],
    this.hiraf = const [],
    this.mcpServers = const [],
    this.connections = const [],
    this.toConnect = const [],
    this.services = const [],
    this.ports = const [],
  });
  factory AssignRequirements.fromJson(Map<String, dynamic> j) => AssignRequirements(
    isolation: _str(j, 'isolation'),
    isolationReason: _str(j, 'isolation_reason'),
    runtimes: _textMap(j['runtimes']),
    systemTools: _textList(j['system_tools']),
    hiraf: _textList(j['hiraf']),
    mcpServers: _textList(j['mcp_servers']),
    connections: _textList(j['connections']),
    toConnect: _textList(j['to_connect']),
    services: _textList(j['services']),
    ports: _textList(j['ports']),
  );
  final String isolation, isolationReason;
  final Map<String, String> runtimes;
  final List<String> systemTools, hiraf, mcpServers, connections, toConnect, services, ports;

  /// How many things Stage 3 sets up.
  int get count =>
      runtimes.length +
      systemTools.length +
      hiraf.length +
      mcpServers.length +
      connections.length +
      services.length +
      ports.length;
}

/// A way to make a brick assignable: [kind] `install_hirfa`, `mark_human`, `add_provider`,
/// `set_route`, `change_plan` or `allow_cloud`, a [label], and what it takes: a terminal [command],
/// an engine command [cmd] to send, the [hirfa] or [route] it is about.
final class AssignAction {
  const AssignAction({required this.kind, this.label = '', this.hirfa, this.route, this.command, this.cmd});
  factory AssignAction.fromJson(Map<String, dynamic> j) => AssignAction(
    kind: _str(j, 'kind'),
    label: _str(j, 'label'),
    hirfa: _optText(j, 'hirfa'),
    route: _optText(j, 'route'),
    command: _optText(j, 'command'),
    cmd: j['cmd'] is Map && (j['cmd'] as Map)['cmd'] is String ? _object(j, 'cmd') : null,
  );
  final String kind, label;
  final String? hirfa, route, command;

  /// An engine command (`{"cmd": "pin_assign_model", …}`) that does it.
  final Map<String, dynamic>? cmd;

  /// [cmd] as a command to send.
  EngineCommand? get engineCommand => cmd == null ? null : EngineCommand('${cmd!['cmd']}', {...cmd!}..remove('cmd'));
}

/// A brick the assigner couldn't assign: the [problem] (`capability`, `model`, `too_large`, `vague`,
/// `cycle`), why, and what would fix it.
final class Unassignable {
  const Unassignable({required this.brick, this.problem = '', this.reason = '', this.actions = const []});
  factory Unassignable.fromJson(Map<String, dynamic> j) => Unassignable(
    brick: _str(j, 'brick'),
    problem: _str(j, 'problem'),
    reason: _str(j, 'reason'),
    actions: [for (final a in _objects(j, 'actions')) AssignAction.fromJson(a)],
  );
  final String brick, problem, reason;
  final List<AssignAction> actions;

  /// The plan has to change (Al-Mukhattit gets it back).
  bool get sendsBack => problem == 'too_large' || problem == 'vague';
}

/// The assignment went back to stage [to] (`plan`) because of [reason].
final class AssignSendBack {
  const AssignSendBack({this.to = 'plan', this.reason = ''});
  factory AssignSendBack.fromJson(Map<String, dynamic> j) =>
      AssignSendBack(to: _str(j, 'to', 'plan'), reason: _str(j, 'reason'));
  final String to, reason;
}

/// MIMAR+ (`mimar-plus.yaml` as JSON): the header, coordinator, budget, waves, added dependencies,
/// deferred bricks, each brick's assignment, the requirements, what can't be assigned and warnings.
final class MimarPlus {
  MimarPlus({
    this.mimarPlus = 1,
    this.meta = const AssignMeta(),
    this.coordinator = const AssignCoordinator(),
    this.budget = const AssignBudget(),
    this.waves = const [],
    this.addedDependencies = const [],
    this.deferred = const [],
    this.assignments = const {},
    this.requirements = const AssignRequirements(),
    this.unassignable = const [],
    this.sendBack,
    this.warnings = const [],
  });
  factory MimarPlus.fromJson(Map<String, dynamic> j) {
    final a = _object(j, 'assignments');
    return MimarPlus(
      mimarPlus: j.containsKey('mimar_plus') ? _int(j, 'mimar_plus') : 1,
      meta: AssignMeta.fromJson(_object(j, 'meta')),
      coordinator: AssignCoordinator.fromJson(_object(j, 'coordinator')),
      budget: AssignBudget.fromJson(_object(j, 'budget')),
      waves: [for (final w in _objects(j, 'waves')) AssignWave.fromJson(w)],
      addedDependencies: [for (final d in _objects(j, 'added_dependencies')) AddedDependency.fromJson(d)],
      deferred: _textList(j['deferred']),
      assignments: {
        for (final e in a.entries)
          if (e.value is Map) e.key: BrickAssignment.fromJson((e.value as Map).cast<String, dynamic>()),
      },
      requirements: AssignRequirements.fromJson(_object(j, 'requirements')),
      unassignable: [for (final u in _objects(j, 'unassignable')) Unassignable.fromJson(u)],
      sendBack: j['send_back'] is Map ? AssignSendBack.fromJson(_object(j, 'send_back')) : null,
      warnings: _textList(j['warnings']),
    );
  }
  final int mimarPlus;
  final AssignMeta meta;
  final AssignCoordinator coordinator;
  final AssignBudget budget;
  final List<AssignWave> waves;
  final List<AddedDependency> addedDependencies;
  final List<String> deferred;
  final Map<String, BrickAssignment> assignments;
  final AssignRequirements requirements;
  final List<Unassignable> unassignable;
  final AssignSendBack? sendBack;
  final List<String> warnings;

  late final Map<String, String> _waveOf = {
    for (final w in waves)
      for (final b in w.bricks) b: w.id,
  };

  /// The wave brick [code] runs in, if any.
  String? waveOf(String code) => _waveOf[code];

  /// The unassignable items about brick [code].
  List<Unassignable> unassignableFor(String code) => [
    for (final u in unassignable)
      if (u.brick == code) u,
  ];

  /// The most bricks in one wave.
  int get maxParallel => waves.fold(0, (a, w) => w.bricks.length > a ? w.bricks.length : a);

  /// Every brick code MIMAR+ knows: in a wave, assigned, deferred or unassignable.
  List<String> get bricks => {
    for (final w in waves) ...w.bricks,
    ...assignments.keys,
    ...deferred,
    for (final u in unassignable) u.brick,
  }.toList();

  /// The estimated USD of the bricks in [codes] (null when none of them has a price).
  double? costOf(Iterable<String> codes) {
    double? sum;
    for (final c in codes) {
      final v = assignments[c]?.estimate.aiCostUsd;
      if (v != null) sum = (sum ?? 0) + v;
    }
    return sum;
  }
}

/// One assignment revision in the list (`list_assign_revisions`).
final class AssignRevision {
  const AssignRevision({
    required this.rev,
    this.parentRev,
    this.planRev,
    this.request = '',
    this.state = 'ready',
    this.cause = const AssignCause(),
    this.estimatedUsd,
    this.bricks,
    this.createdUnix = 0,
    this.current = false,
  });
  factory AssignRevision.fromJson(Map<String, dynamic> j) => AssignRevision(
    rev: _int(j, 'rev'),
    parentRev: _optInt(j, 'parent_rev'),
    planRev: _optInt(j, 'plan_rev'),
    request: _str(j, 'request'),
    state: _str(j, 'state', 'ready'),
    cause: AssignCause.fromJson(j['cause']),
    estimatedUsd: _optDouble(j, 'estimated_usd'),
    bricks: j['bricks'] is List ? (j['bricks'] as List).length : _optInt(j, 'bricks'),
    createdUnix: _int(j, 'created_unix'),
    current: _bool(j, 'current'),
  );
  final int rev;
  final int? parentRev, planRev;
  final String request, state;
  final AssignCause cause;
  final double? estimatedUsd;

  /// How many bricks it assigns.
  final int? bricks;
  final int createdUnix;
  final bool current;
}

/// A brick whose fields a diff changes, field by field (`model.resolved`, `difficulty.score`).
final class AssignDiffChanged {
  const AssignDiffChanged({required this.brick, this.fields = const []});
  factory AssignDiffChanged.fromJson(Map<String, dynamic> j) => AssignDiffChanged(
    brick: _str(j, 'brick', _str(j, 'code')),
    fields: [for (final f in _objects(j, 'fields')) PlanFieldChange.fromJson(f)],
  );
  final String brick;
  final List<PlanFieldChange> fields;
}

/// What changes between assignment revisions [from] and [to]: bricks added, removed and changed,
/// the waves, the estimate and the rest (coordinator, requirements, deferred, added dependencies).
final class AssignDiff {
  const AssignDiff({
    this.from,
    this.to,
    this.planRevFrom,
    this.planRevTo,
    this.added = const [],
    this.removed = const [],
    this.changed = const [],
    this.wavesFrom,
    this.wavesTo,
    this.budgetFrom,
    this.budgetTo,
    this.other = const [],
  });
  factory AssignDiff.fromJson(Map<String, dynamic> j) {
    final p = _object(j, 'plan_rev'), w = _object(j, 'waves'), b = _object(j, 'budget');
    return AssignDiff(
      from: _optInt(j, 'from'),
      to: _optInt(j, 'to'),
      planRevFrom: _optInt(p, 'from'),
      planRevTo: _optInt(p, 'to'),
      added: _textList(j['added']),
      removed: _textList(j['removed']),
      changed: [for (final c in _objects(j, 'changed')) AssignDiffChanged.fromJson(c)],
      wavesFrom: w['from'],
      wavesTo: w['to'],
      budgetFrom: _optDouble(b, 'from'),
      budgetTo: _optDouble(b, 'to'),
      other: [for (final o in _objects(j, 'other')) PlanFieldChange.fromJson(o)],
    );
  }
  final int? from, to, planRevFrom, planRevTo;
  final List<String> added, removed;
  final List<AssignDiffChanged> changed;

  /// The waves before and after, when they differ (any JSON).
  final Object? wavesFrom, wavesTo;
  final double? budgetFrom, budgetTo;
  final List<PlanFieldChange> other;

  bool get wavesChanged => wavesFrom != null || wavesTo != null;

  bool get isEmpty => added.isEmpty && removed.isEmpty && changed.isEmpty && !wavesChanged && other.isEmpty;

  /// The bricks this diff touches.
  Set<String> get bricks => {...added, ...removed, for (final c in changed) c.brick};
}

/// One stale brick and why (`new`, `changed: risk, touches`, `dependency 1.1.1.2 superseded`…).
final class StaleBrick {
  const StaleBrick({required this.brick, this.reasons = const []});
  factory StaleBrick.fromJson(Map<String, dynamic> j) =>
      StaleBrick(brick: _str(j, 'brick', _str(j, 'code')), reasons: _textList(j['reasons']));
  final String brick;
  final List<String> reasons;
}

/// One G2 decision: [decision] `approve`, `approve_with_edits`, `send_back` or `cancel`.
final class AssignGateDecision {
  const AssignGateDecision({required this.decision, this.rev, this.by = '', this.comment = '', this.unix = 0});
  factory AssignGateDecision.fromJson(Map<String, dynamic> j) => AssignGateDecision(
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

/// Gate G2 for the assignment: [status] `none`, `awaiting`, `approved`, `sent_back` or
/// `cancelled`; [auto] when policy approved it; [blocked] says why *Approve* would be refused now.
final class AssignGate {
  const AssignGate({
    this.gate = 'G2',
    this.request = '',
    this.rev,
    this.planRev,
    this.status = 'none',
    this.auto = false,
    this.blocked = const [],
    this.decisions = const [],
    this.delta,
  });
  factory AssignGate.fromJson(Map<String, dynamic> j) => AssignGate(
    gate: _str(j, 'gate', 'G2'),
    request: _str(j, 'request'),
    rev: _optInt(j, 'rev'),
    planRev: _optInt(j, 'plan_rev'),
    status: _str(j, 'status', 'none'),
    auto: _bool(j, 'auto'),
    blocked: _textList(j['blocked']),
    decisions: [for (final d in _objects(j, 'decisions')) AssignGateDecision.fromJson(d)],
    delta: AssignGateDelta.parse(j['delta']),
  );
  final String gate, request;
  final int? rev, planRev;
  final String status;
  final bool auto;
  final List<String> blocked;
  final List<AssignGateDecision> decisions;

  /// What this revision adds since the last one G2 approved (null when none was).
  final AssignGateDelta? delta;

  bool get awaiting => status == 'awaiting';
}

/// The changes *Approve with changes* sends with G2: a budget [option] and [pins] by brick (null
/// removes a pin).
final class AssignGateEdits {
  const AssignGateEdits({this.option, this.pins = const {}});
  final String? option;
  final Map<String, String?> pins;

  bool get isEmpty => option == null && pins.isEmpty;

  Map<String, Object?> toJson() => {'option': ?option, if (pins.isNotEmpty) 'pins': pins};
}

/// Reply to `get_assignment` and `assign_plan`: revision [rev] of MIMAR+ (null when there's none
/// yet, or for a dry run), the plan revisions, G2's status and the stale bricks.
final class AssignmentMessage extends EngineMessage {
  const AssignmentMessage({
    this.req,
    this.rev,
    this.planRev,
    this.livePlanRev,
    this.state = 'ready',
    this.dryRun = false,
    this.gate = 'none',
    this.stale = const [],
    this.mimarPlus,
    this.markdown,
    this.pool = const [],
  });
  @override
  final String? req;
  final int? rev, planRev, livePlanRev;

  /// `ready`, `needs_input` or `sent_back`.
  final String state;
  final bool dryRun;

  /// G2's status.
  final String gate;

  /// Codes stale against the live plan.
  final List<String> stale;
  final MimarPlus? mimarPlus;
  final String? markdown;

  /// The models a brick may be pinned to, when the engine lists them (`provider:model`).
  final List<String> pool;
}

/// Reply to `get_assignment` with `brick`: one brick's assignment, wave and stale state.
final class BrickAssignmentMessage extends EngineMessage {
  const BrickAssignmentMessage({
    this.req,
    this.rev,
    required this.brick,
    this.title = '',
    this.status = '',
    this.wave,
    this.assignment,
    this.stale = false,
    this.staleReasons = const [],
    this.unassignable = const [],
  });
  @override
  final String? req;
  final int? rev;
  final String brick, title, status;
  final String? wave;
  final BrickAssignment? assignment;
  final bool stale;
  final List<String> staleReasons;
  final List<Unassignable> unassignable;
}

/// Reply to `list_assign_revisions`, newest first.
final class AssignRevisionsMessage extends EngineMessage {
  const AssignRevisionsMessage({this.req, this.currentRev, this.items = const []});
  @override
  final String? req;
  final int? currentRev;
  final List<AssignRevision> items;
}

/// Reply to `diff_assignment`.
final class AssignDiffMessage extends EngineMessage {
  const AssignDiffMessage({this.req, required this.diff});
  @override
  final String? req;
  final AssignDiff diff;
}

/// A pin, unpin, re-assignment, budget option or G2 edit made revision [rev]; [diff] is from its parent.
final class AssignEditedMessage extends EngineMessage {
  const AssignEditedMessage({
    this.req,
    required this.rev,
    this.parentRev,
    this.state = 'ready',
    this.cause = const AssignCause(),
    this.diff = const AssignDiff(),
    this.budget,
  });
  @override
  final String? req;
  final int rev;
  final int? parentRev;
  final String state;
  final AssignCause cause;
  final AssignDiff diff;
  final AssignBudget? budget;
}

/// Reply to `list_assign_stale`: the bricks stale against the live plan, and why.
final class AssignStaleMessage extends EngineMessage {
  const AssignStaleMessage({
    this.req,
    this.rev,
    this.planRev,
    this.livePlanRev,
    this.items = const [],
    this.removed = const [],
  });
  @override
  final String? req;
  final int? rev, planRev, livePlanRev;
  final List<StaleBrick> items;

  /// Assigned bricks no longer active in the live plan.
  final List<String> removed;

  /// The reasons brick [code] is stale (empty when it isn't).
  List<String> reasonsFor(String code) => items.where((i) => i.brick == code).firstOrNull?.reasons ?? const [];
}

/// Gate G2's state: reply to `get_assign_gate` and `decide_assign_gate`, and after an assigner run.
final class AssignGateMessage extends EngineMessage {
  const AssignGateMessage({this.req, required this.gate});
  @override
  final String? req;
  final AssignGate gate;
}

/// The pool a message lists, as `provider:model` texts (strings or objects with `model` / `id`).
List<String> _pool(Object? v) {
  if (v is! List) return const [];
  return [
    for (final e in v)
      if (e is Map) '${e['model'] ?? e['id'] ?? ''}' else if (e != null) '$e',
  ].where((m) => m.isNotEmpty).toList();
}

/// Parses the assignment message [type], or returns null when it isn't one.
EngineMessage? _assignMessage(String type, Map<String, dynamic> j) => switch (type) {
  'assignment' => AssignmentMessage(
    req: _optStr(j, 'req'),
    rev: _optInt(j, 'rev'),
    planRev: _optInt(j, 'plan_rev'),
    livePlanRev: _optInt(j, 'live_plan_rev'),
    state: _str(j, 'state', 'ready'),
    dryRun: _bool(j, 'dry_run'),
    gate: _str(j, 'gate', 'none'),
    stale: _textList(j['stale']),
    mimarPlus: j['mimar_plus'] is Map ? MimarPlus.fromJson(_object(j, 'mimar_plus')) : null,
    markdown: _optStr(j, 'markdown'),
    pool: _pool(j['pool']),
  ),
  'brick_assignment' => BrickAssignmentMessage(
    req: _optStr(j, 'req'),
    rev: _optInt(j, 'rev'),
    brick: _str(j, 'brick'),
    title: _str(j, 'title'),
    status: _str(j, 'status'),
    wave: _optText(j, 'wave'),
    assignment: j['assignment'] is Map ? BrickAssignment.fromJson(_object(j, 'assignment')) : null,
    stale: _bool(j, 'stale'),
    staleReasons: _textList(j['stale_reasons']),
    unassignable: [for (final u in _objects(j, 'unassignable')) Unassignable.fromJson(u)],
  ),
  'assign_revisions' => AssignRevisionsMessage(
    req: _optStr(j, 'req'),
    currentRev: _optInt(j, 'current_rev'),
    items: [for (final r in _objects(j, 'items')) AssignRevision.fromJson(r)],
  ),
  // The diff's fields sit beside `req`; an object under `diff` is read too.
  'assign_diff' => AssignDiffMessage(
    req: _optStr(j, 'req'),
    diff: AssignDiff.fromJson(j['diff'] is Map ? _object(j, 'diff') : j),
  ),
  'assign_edited' => AssignEditedMessage(
    req: _optStr(j, 'req'),
    rev: _int(j, 'rev'),
    parentRev: _optInt(j, 'parent_rev'),
    state: _str(j, 'state', 'ready'),
    cause: AssignCause.fromJson(j['cause']),
    diff: AssignDiff.fromJson(_object(j, 'diff')),
    budget: j['budget'] is Map ? AssignBudget.fromJson(_object(j, 'budget')) : null,
  ),
  'assign_stale' => AssignStaleMessage(
    req: _optStr(j, 'req'),
    rev: _optInt(j, 'rev'),
    planRev: _optInt(j, 'plan_rev'),
    livePlanRev: _optInt(j, 'live_plan_rev'),
    items: [for (final i in _objects(j, 'items')) StaleBrick.fromJson(i)],
    removed: _textList(j['removed']),
  ),
  'assign_gate' => AssignGateMessage(req: _optStr(j, 'req'), gate: AssignGate.fromJson(j)),
  _ => null,
};
