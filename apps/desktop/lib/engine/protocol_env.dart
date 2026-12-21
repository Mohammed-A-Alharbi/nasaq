// Environment (Al-Muassis) messages and commands: detection, the environment plan and its steps,
// gate G3, applying step by step with a journal, the readiness report, the environment files,
// isolation and drift (engine-protocol.md, "Environment"). Parsing is tolerant like the rest of the
// protocol: unknown fields are ignored and missing ones fall back to empty values.

part of 'protocol.dart';

/// The step kinds in the order they run (pipeline.md §8.2).
const envStepKinds = [
  'workspace',
  'git',
  'scaffold',
  'isolation',
  'runtime',
  'tool',
  'hirfa',
  'connection',
  'mcp',
  'service',
  'asas',
  'readiness',
  'lock',
];

/// Steps that can never be skipped.
const envUnskippable = {'workspace', 'readiness', 'lock'};

/// Text that may be missing, null, a number or empty (null then).
String? _envText(Map<String, dynamic> j, String k) {
  final v = j[k];
  if (v == null) return null;
  final s = v is String ? v : v.toString();
  return s.isEmpty ? null : s;
}

Map<String, dynamic>? _envObject(Object? v) => v is Map ? v.cast<String, dynamic>() : null;

/// The computer detection ran on: [family] `windows`, `linux` or `macos`.
final class EnvOs {
  const EnvOs({this.family = '', this.version = '', this.arch = ''});
  factory EnvOs.fromJson(Map<String, dynamic> j) =>
      EnvOs(family: _str(j, 'family'), version: _str(j, 'version'), arch: _str(j, 'arch'));
  final String family, version, arch;
}

/// One tool detection looked for: [source] `system`, `managed` (NASAQ's runtimes folder, which
/// wins) or `missing`; [raw] is the tool's own version line.
final class EnvTool {
  const EnvTool({required this.id, this.found = false, this.version, this.source = 'missing', this.path, this.raw});
  factory EnvTool.fromJson(Map<String, dynamic> j) => EnvTool(
    id: _str(j, 'id'),
    found: _bool(j, 'found'),
    version: _envText(j, 'version'),
    source: _str(j, 'source', _bool(j, 'found') ? 'system' : 'missing'),
    path: _envText(j, 'path'),
    raw: _envText(j, 'raw'),
  );
  final String id;
  final bool found;
  final String? version;
  final String source;
  final String? path, raw;
}

/// Docker or Podman: whether it is installed and its daemon answers.
final class EnvContainerTool {
  const EnvContainerTool({this.found = false, this.version, this.running = false, this.detail = ''});
  factory EnvContainerTool.fromJson(Map<String, dynamic>? j) => j == null
      ? const EnvContainerTool()
      : EnvContainerTool(
          found: _bool(j, 'found'),
          version: _envText(j, 'version'),
          running: _bool(j, 'running'),
          detail: _str(j, 'detail'),
        );
  final bool found;
  final String? version;
  final bool running;
  final String detail;
}

/// WSL on Windows: [applicable] is false on other systems.
final class EnvWsl {
  const EnvWsl({this.applicable = false, this.available = false, this.version, this.distros = const []});
  factory EnvWsl.fromJson(Map<String, dynamic>? j) => j == null
      ? const EnvWsl()
      : EnvWsl(
          applicable: _bool(j, 'applicable'),
          available: _bool(j, 'available'),
          version: _optInt(j, 'version'),
          distros: _textList(j['distros']),
        );
  final bool applicable, available;
  final int? version;
  final List<String> distros;
}

/// What can run containers here, and the one NASAQ would use ([preferred] `docker`, `podman` or null).
final class EnvContainers {
  const EnvContainers({
    this.docker = const EnvContainerTool(),
    this.podman = const EnvContainerTool(),
    this.wsl = const EnvWsl(),
    this.preferred,
  });
  factory EnvContainers.fromJson(Map<String, dynamic> j) => EnvContainers(
    docker: EnvContainerTool.fromJson(_envObject(j['docker'])),
    podman: EnvContainerTool.fromJson(_envObject(j['podman'])),
    wsl: EnvWsl.fromJson(_envObject(j['wsl'])),
    preferred: _envText(j, 'preferred'),
  );
  final EnvContainerTool docker, podman;
  final EnvWsl wsl;
  final String? preferred;

  /// Whether Docker or Podman is running, so the container tier can be used.
  bool get any => docker.running || podman.running;
}

/// What detection found (`env_detect`): the system, each tool, the container runtimes and the host
/// tier's OS sandbox ([sandbox] `enforced`, `unavailable` or `not_on_this_os`). Detection never
/// installs, starts or changes anything.
final class EnvDetection {
  const EnvDetection({
    this.schema = 1,
    this.os = const EnvOs(),
    this.tools = const [],
    this.containers = const EnvContainers(),
    this.sandbox = '',
    this.detectedUnix = 0,
  });
  factory EnvDetection.fromJson(Map<String, dynamic> j) => EnvDetection(
    schema: _optInt(j, 'detection') ?? 1,
    os: EnvOs.fromJson(_object(j, 'os')),
    tools: [for (final t in _objects(j, 'tools')) EnvTool.fromJson(t)],
    containers: EnvContainers.fromJson(_object(j, 'containers')),
    sandbox: _str(j, 'sandbox'),
    detectedUnix: _int(j, 'detected_unix'),
  );
  final int schema;
  final EnvOs os;
  final List<EnvTool> tools;
  final EnvContainers containers;
  final String sandbox;
  final int detectedUnix;

  /// Tool [id], if detection looked for it.
  EnvTool? tool(String id) => tools.where((t) => t.id == id).firstOrNull;
}

/// How to do a step a person has to do (a system tool NASAQ never installs): the [windows] and
/// [linux] commands, the [docs], and what to do [then] (`retry_env_step`).
final class EnvGuide {
  const EnvGuide({this.summary = '', this.windows, this.linux, this.docs, this.then});
  factory EnvGuide.fromJson(Map<String, dynamic> j) => EnvGuide(
    summary: _str(j, 'summary'),
    windows: _envText(j, 'windows'),
    linux: _envText(j, 'linux'),
    docs: _envText(j, 'docs'),
    then: _envText(j, 'then'),
  );
  static EnvGuide? parse(Object? v) => v is Map ? EnvGuide.fromJson(v.cast<String, dynamic>()) : null;
  final String summary;
  final String? windows, linux, docs, then;

  /// The command for [family] (`windows`, else Linux).
  String? commandFor(String family) => family == 'windows' ? windows : linux;
}

/// The isolation tier in force ([tier] `host` or `container`), where it comes from ([source]
/// `default`, `project`, `plan`: MIMAR+ raised it, or `user`: set with `set_isolation`) and why.
final class EnvIsolation {
  const EnvIsolation({this.tier = 'host', this.source = '', this.reason = ''});
  factory EnvIsolation.fromJson(Object? v) {
    if (v is String) return EnvIsolation(tier: v);
    if (v is! Map) return const EnvIsolation();
    final j = v.cast<String, dynamic>();
    return EnvIsolation(tier: _str(j, 'tier', 'host'), source: _str(j, 'source'), reason: _str(j, 'reason'));
  }
  final String tier, source, reason;

  bool get container => tier == 'container';
}

/// What a step is about (kind-specific): usually a [name] with the version [want]ed and the one
/// there now ([have]); [raw] keeps every field.
final class EnvTarget {
  const EnvTarget({this.name, this.want, this.have, this.raw = const {}});
  factory EnvTarget.fromJson(Object? v) {
    if (v is! Map) return const EnvTarget();
    final j = v.cast<String, dynamic>();
    return EnvTarget(name: _envText(j, 'name'), want: _envText(j, 'want'), have: _envText(j, 'have'), raw: j);
  }
  final String? name, want, have;
  final Map<String, dynamic> raw;
}

/// One step of the environment plan, in the order they run. [id] is unique in the plan and is the
/// canvas node id; [change] `add` (+, new), `fix` (~, drift from env.lock) or `check` (=, always run);
/// [canAuto] false when a person has to do it ([guide]); [needs] `network`, `docker`,
/// `secret:<connection>`. [requirement] and [check] are read when the engine sends them.
final class EnvStep {
  const EnvStep({
    required this.id,
    this.kind = '',
    this.change = 'add',
    this.title = '',
    this.detail = '',
    this.needsApproval = false,
    this.risk = 'low',
    this.canAuto = true,
    this.needs = const [],
    this.guide,
    this.target = const EnvTarget(),
    this.requirement,
    this.check,
  });
  factory EnvStep.fromJson(Map<String, dynamic> j) {
    final id = _str(j, 'id');
    return EnvStep(
      id: id,
      kind: _str(j, 'kind', _envKindOf(id)),
      change: _str(j, 'change', 'add'),
      title: _str(j, 'title'),
      detail: _str(j, 'detail'),
      needsApproval: _bool(j, 'needs_approval'),
      risk: _str(j, 'risk', 'low'),
      canAuto: j['can_auto'] != false,
      needs: _textList(j['needs']),
      guide: EnvGuide.parse(j['guide']),
      target: EnvTarget.fromJson(j['target']),
      requirement: _envText(j, 'requirement') ?? _envText(j, 'why'),
      check: _envText(j, 'check'),
    );
  }
  final String id, kind, change, title, detail;
  final bool needsApproval;
  final String risk;
  final bool canAuto;
  final List<String> needs;
  final EnvGuide? guide;
  final EnvTarget target;
  final String? requirement, check;

  /// The connections this step needs a secret for (`secret:<connection>`).
  List<String> get secrets => [
    for (final n in needs)
      if (n.startsWith('secret:')) n.substring(7),
  ];

  /// The part after `kind:` (`node` for `runtime:node`), or the id.
  String get name => id.contains(':') ? id.substring(id.indexOf(':') + 1) : id;

  /// A connection (Wasla) or MCP server node.
  bool get isConnection => kind == 'connection' || kind == 'mcp';
}

/// A way out of a blocked plan: [id] `guide` (with a [guide]), `switch_to_host` or `cancel` (with
/// the engine command [cmd] that does it), and its [label].
final class EnvOption {
  const EnvOption({required this.id, this.label = '', this.guide, this.cmd});
  factory EnvOption.fromJson(Map<String, dynamic> j) => EnvOption(
    id: _str(j, 'id'),
    label: _str(j, 'label'),
    guide: EnvGuide.parse(j['guide']),
    cmd: j['cmd'] is Map && (j['cmd'] as Map)['cmd'] is String ? _object(j, 'cmd') : null,
  );
  final String id, label;
  final EnvGuide? guide;
  final Map<String, dynamic>? cmd;

  /// [cmd] as a command to send.
  EngineCommand? get engineCommand => cmd == null ? null : EngineCommand('${cmd!['cmd']}', {...cmd!}..remove('cmd'));
}

/// The plan's counts: steps to [add], [fix] and [check], how many need approval, how many a
/// person does ([guided]), and the connections that need a secret.
final class EnvPlanSummary {
  const EnvPlanSummary({
    this.add = 0,
    this.fix = 0,
    this.check = 0,
    this.needsApproval = 0,
    this.guided = 0,
    this.secrets = const [],
  });
  factory EnvPlanSummary.fromJson(Map<String, dynamic> j) => EnvPlanSummary(
    add: _int(j, 'add'),
    fix: _int(j, 'fix'),
    check: _int(j, 'check'),
    needsApproval: _int(j, 'needs_approval'),
    guided: _int(j, 'guided'),
    secrets: _textList(j['secrets']),
  );
  final int add, fix, check, needsApproval, guided;
  final List<String> secrets;
}

/// Why an environment plan exists: [kind] `plan`, `gate_edit` or `isolation`, [by] whom, a [summary].
final class EnvCause {
  const EnvCause({this.kind = '', this.by = '', this.summary = ''});
  factory EnvCause.fromJson(Object? v) {
    if (v is! Map) return EnvCause(kind: v?.toString() ?? '');
    final j = v.cast<String, dynamic>();
    return EnvCause(kind: _str(j, 'kind'), by: _str(j, 'by'), summary: _str(j, 'summary'));
  }
  final String kind, by, summary;
}

/// An environment plan (`.nasaq/env/plans/plan-NNNN.yaml`): the difference between what MIMAR+ and
/// `env.toml` want and what is there, as [steps] in order; [unchanged] lists what is already met.
/// [blocked] says why G3 can't approve it now, and [options] what to do instead.
final class EnvPlan {
  const EnvPlan({
    this.schema = 1,
    required this.id,
    this.parent,
    this.request,
    this.assignRev,
    this.planRev,
    this.isolation = const EnvIsolation(),
    this.steps = const [],
    this.unchanged = const [],
    this.blocked = const [],
    this.options = const [],
    this.needsGate = true,
    this.summary = const EnvPlanSummary(),
    this.cause = const EnvCause(),
    this.warnings = const [],
    this.createdUnix = 0,
    this.diff = const [],
  });
  factory EnvPlan.fromJson(Map<String, dynamic> j) => EnvPlan(
    schema: _optInt(j, 'env_plan') ?? 1,
    id: _int(j, 'id'),
    parent: _optInt(j, 'parent'),
    request: _envText(j, 'request'),
    assignRev: _optInt(j, 'assign_rev'),
    planRev: _optInt(j, 'plan_rev'),
    isolation: EnvIsolation.fromJson(j['isolation']),
    steps: [for (final s in _objects(j, 'steps')) EnvStep.fromJson(s)],
    unchanged: _textList(j['unchanged']),
    blocked: _textList(j['blocked']),
    options: [for (final o in _objects(j, 'options')) EnvOption.fromJson(o)],
    needsGate: j['needs_gate'] != false,
    summary: EnvPlanSummary.fromJson(_object(j, 'summary')),
    cause: EnvCause.fromJson(j['cause']),
    warnings: _textList(j['warnings']),
    createdUnix: _int(j, 'created_unix'),
    diff: _envDiff(j['diff']),
  );
  final int schema, id;
  final int? parent;
  final String? request;
  final int? assignRev, planRev;
  final EnvIsolation isolation;
  final List<EnvStep> steps;
  final List<String> unchanged, blocked;
  final List<EnvOption> options;
  final bool needsGate;
  final EnvPlanSummary summary;
  final EnvCause cause;
  final List<String> warnings;
  final int createdUnix;

  /// The plan as §9.5 lines: drift fixes (`~`), new requirements (`+`), what stays (`=`).
  final List<EnvDiffLine> diff;

  /// This plan with [lines] as its diff (the message carries it beside the plan).
  EnvPlan withDiff(List<EnvDiffLine> lines) => lines.isEmpty || diff.isNotEmpty
      ? this
      : EnvPlan(
          schema: schema,
          id: id,
          parent: parent,
          request: request,
          assignRev: assignRev,
          planRev: planRev,
          isolation: isolation,
          steps: steps,
          unchanged: unchanged,
          blocked: blocked,
          options: options,
          needsGate: needsGate,
          summary: summary,
          cause: cause,
          warnings: warnings,
          createdUnix: createdUnix,
          diff: lines,
        );

  /// Step [id], if the plan has it.
  EnvStep? step(String id) => steps.where((s) => s.id == id).firstOrNull;
}

/// One OS's command in a diagnosis.
final class EnvCommand {
  const EnvCommand({this.os = '', this.command = ''});
  factory EnvCommand.fromJson(Map<String, dynamic> j) => EnvCommand(os: _str(j, 'os'), command: _str(j, 'command'));
  final String os, command;
}

/// The `muassis` role's reading of a failure: the [cause], a [fix] and [commands] to run yourself
/// (shown, never run), whether a retry should then work, and what the call cost.
final class EnvDiagnosis {
  const EnvDiagnosis({
    this.cause = '',
    this.fix = '',
    this.commands = const [],
    this.retry = false,
    this.confidence,
    this.model,
    this.costUsd,
    this.error,
  });
  factory EnvDiagnosis.fromJson(Map<String, dynamic> j) => EnvDiagnosis(
    cause: _str(j, 'cause'),
    fix: _str(j, 'fix'),
    commands: [for (final c in _objects(j, 'commands')) EnvCommand.fromJson(c)],
    retry: _bool(j, 'retry'),
    confidence: _envText(j, 'confidence'),
    model: _envText(j, 'model'),
    costUsd: _optDouble(j, 'cost_usd'),
    error: _envText(j, 'error'),
  );
  static EnvDiagnosis? parse(Object? v) => v is Map ? EnvDiagnosis.fromJson(v.cast<String, dynamic>()) : null;
  final String cause, fix;
  final List<EnvCommand> commands;
  final bool retry;
  final String? confidence, model;
  final double? costUsd;

  /// Why there is no diagnosis, when the call failed.
  final String? error;

  /// The command for [family] (`windows`, else Linux), if the diagnosis has one.
  String? commandFor(String family) =>
      commands.where((c) => c.os == (family == 'windows' ? 'windows' : 'linux')).firstOrNull?.command;
}

/// What a person has to do before a `needs_input` step can go on: the [text], a [guide] for a
/// system install, or an engine command [cmd] that opens the way.
final class EnvAsk {
  const EnvAsk({this.text = '', this.guide, this.cmd});
  static EnvAsk? parse(Object? v) {
    if (v == null) return null;
    if (v is! Map) return EnvAsk(text: '$v');
    final j = v.cast<String, dynamic>();
    return EnvAsk(
      text: _str(j, 'text'),
      guide: EnvGuide.parse(j['guide']),
      cmd: j['cmd'] is Map && (j['cmd'] as Map)['cmd'] is String ? _object(j, 'cmd') : null,
    );
  }

  final String text;
  final EnvGuide? guide;
  final Map<String, dynamic>? cmd;

  /// [cmd] as a command to send.
  EngineCommand? get engineCommand => cmd == null ? null : EngineCommand('${cmd!['cmd']}', {...cmd!}..remove('cmd'));
}

/// A step's entry in the apply journal: [state] `pending`, `running`, `done`, `failed`,
/// `needs_input` or `skipped`, its attempts, and what the last one left.
final class EnvStepState {
  const EnvStepState({
    required this.id,
    this.state = 'pending',
    this.attempts = 0,
    this.evidence,
    this.error,
    this.outputTail,
    this.ask,
    this.diagnosis,
    this.reason,
    this.message,
    this.updatedUnix = 0,
  });
  factory EnvStepState.fromJson(Map<String, dynamic> j) => EnvStepState(
    id: _str(j, 'id', _str(j, 'step')),
    state: _str(j, 'state', 'pending'),
    attempts: _int(j, 'attempts'),
    evidence: _envText(j, 'evidence'),
    error: _envText(j, 'error'),
    outputTail: _envText(j, 'output_tail'),
    ask: EnvAsk.parse(j['ask']),
    diagnosis: EnvDiagnosis.parse(j['diagnosis']),
    reason: _envText(j, 'reason'),
    message: _envText(j, 'message'),
    updatedUnix: _int(j, 'updated_unix'),
  );
  final String id, state;
  final int attempts;
  final String? evidence, error, outputTail;
  final EnvAsk? ask;
  final EnvDiagnosis? diagnosis;

  /// Why it was skipped.
  final String? reason;

  /// What a running step is doing now (from `env_step`).
  final String? message;
  final int updatedUnix;

  bool get done => state == 'done';
  bool get skipped => state == 'skipped';

  /// Done or skipped: the run goes past it.
  bool get settled => done || skipped;

  /// Stopped the run: failed or waiting for a person.
  bool get stopped => state == 'failed' || state == 'needs_input';
}

/// One G3 decision: [decision] `approve`, `approve_with_edits`, `send_back` or `cancel`, on plan [rev].
typedef EnvGateDecision = AssignGateDecision;

/// Gate G3 for environment plan [plan]: [status] `none`, `awaiting`, `approved`, `sent_back` or
/// `cancelled`; [auto] when policy approved it (nothing installed, connected, started or secret);
/// [blocked] why *Approve* is refused now and [options] what to do instead.
final class EnvGate {
  const EnvGate({
    this.gate = 'G3',
    this.request = '',
    this.plan,
    this.status = 'none',
    this.auto = false,
    this.blocked = const [],
    this.options = const [],
    this.needsApproval = const [],
    this.secrets = const [],
    this.isolation = const EnvIsolation(),
    this.decisions = const [],
    this.diff = const [],
  });
  factory EnvGate.fromJson(Map<String, dynamic> j) => EnvGate(
    gate: _str(j, 'gate', 'G3'),
    request: _str(j, 'request'),
    plan: _optInt(j, 'plan'),
    status: _str(j, 'status', 'none'),
    auto: _bool(j, 'auto'),
    blocked: _textList(j['blocked']),
    options: [for (final o in _objects(j, 'options')) EnvOption.fromJson(o)],
    needsApproval: _textList(j['needs_approval']),
    secrets: _textList(j['secrets']),
    isolation: EnvIsolation.fromJson(j['isolation']),
    decisions: [for (final d in _objects(j, 'decisions')) AssignGateDecision.fromJson(d)],
    diff: _envDiff(j['diff']),
  );
  final String gate, request;
  final int? plan;
  final String status;
  final bool auto;
  final List<String> blocked;
  final List<EnvOption> options;
  final List<String> needsApproval, secrets;
  final EnvIsolation isolation;
  final List<EnvGateDecision> decisions;

  /// The plan as §9.5 lines (the environment diff).
  final List<EnvDiffLine> diff;

  bool get awaiting => status == 'awaiting';
  bool get approved => status == 'approved';
}

/// What *Approve with changes* sends with G3: the steps left out of this plan.
final class EnvGateEdits {
  const EnvGateEdits({this.remove = const []});
  final List<String> remove;

  bool get isEmpty => remove.isEmpty;

  Map<String, Object?> toJson() => {'remove': remove};
}

/// One line of the readiness report: [requirement] (a step id such as `runtime:node`), the version
/// it wanted, [status] `ok`, `missing`, `failed` or `waived` (skipped), and the [evidence].
final class ReadinessItem {
  const ReadinessItem({required this.requirement, this.want, this.status = '', this.evidence = ''});
  factory ReadinessItem.fromJson(Map<String, dynamic> j) => ReadinessItem(
    requirement: _str(j, 'requirement'),
    want: _envText(j, 'want'),
    status: _str(j, 'status'),
    evidence: _str(j, 'evidence'),
  );
  final String requirement;
  final String? want;
  final String status, evidence;

  /// Counts as met: `ok` or `waived`.
  bool get met => status == 'ok' || status == 'waived';
}

/// Readiness report [n] for plan [plan]: each requirement with its evidence; [ready] when every
/// item is `ok` or `waived`.
final class ReadinessReport {
  const ReadinessReport({
    this.schema = 1,
    this.n = 0,
    this.plan,
    this.request,
    this.ready = false,
    this.items = const [],
    this.path = '',
    this.createdUnix = 0,
  });
  factory ReadinessReport.fromJson(Map<String, dynamic> j) => ReadinessReport(
    schema: _optInt(j, 'readiness') ?? 1,
    n: _int(j, 'n'),
    plan: _optInt(j, 'plan'),
    request: _envText(j, 'request'),
    ready: _bool(j, 'ready'),
    items: [for (final i in _objects(j, 'items')) ReadinessItem.fromJson(i)],
    path: _str(j, 'path'),
    createdUnix: _int(j, 'created_unix'),
  );
  final int schema, n;
  final int? plan;
  final String? request;
  final bool ready;
  final List<ReadinessItem> items;
  final String path;
  final int createdUnix;
}

/// One environment file as the engine read it.
final class EnvFile {
  const EnvFile({this.path = '', this.text = '', this.exists = false});
  factory EnvFile.fromJson(Object? v) {
    if (v is! Map) return const EnvFile();
    final j = v.cast<String, dynamic>();
    return EnvFile(path: _str(j, 'path'), text: _str(j, 'text'), exists: _bool(j, 'exists'));
  }
  final String path, text;
  final bool exists;
}

/// One difference between `env.lock` and what is found now: [kind] `changed`, `missing`,
/// `stopped` or `unpinned`.
final class EnvDriftItem {
  const EnvDriftItem({this.what = '', this.kind = '', this.lock, this.now});
  factory EnvDriftItem.fromJson(Map<String, dynamic> j) =>
      EnvDriftItem(what: _str(j, 'what'), kind: _str(j, 'kind'), lock: _envText(j, 'lock'), now: _envText(j, 'now'));
  final String what, kind;
  final String? lock, now;
}

/// Reply to `env_detect`.
final class EnvDetectionMessage extends EngineMessage {
  const EnvDetectionMessage({this.req, required this.detection});
  @override
  final String? req;
  final EnvDetection detection;
}

/// The environment plan ([plan] null when there's none yet) with each step's journal entry and
/// G3's status: reply to `env_plan`, `get_env_plan` and `skip_env_step`.
final class EnvPlanMessage extends EngineMessage {
  const EnvPlanMessage({this.req, this.plan, this.dryRun = false, this.gate = 'none', this.steps = const []});
  @override
  final String? req;
  final EnvPlan? plan;
  final bool dryRun;
  final String gate;
  final List<EnvStepState> steps;
}

/// Gate G3: reply to `get_env_gate` and `decide_env_gate`, and after `env_plan`.
final class EnvGateMessage extends EngineMessage {
  const EnvGateMessage({this.req, required this.gate});
  @override
  final String? req;
  final EnvGate gate;
}

/// A step of run [run] started (`running`, sent again with progress) or ended (`done`, `failed`,
/// `needs_input`, `skipped`), with what it left.
final class EnvStepMessage extends EngineMessage {
  const EnvStepMessage({
    this.run = '',
    this.plan,
    required this.step,
    this.kind = '',
    this.state = 'running',
    this.attempt = 0,
    this.message = '',
    this.evidence,
    this.error,
    this.outputTail,
    this.ask,
    this.diagnosis,
  });
  final String run;
  final int? plan;
  final String step, kind, state;
  final int attempt;
  final String message;
  final String? evidence, error, outputTail;
  final EnvAsk? ask;
  final EnvDiagnosis? diagnosis;

  /// This message as a journal entry.
  EnvStepState get asState => EnvStepState(
    id: step,
    state: state,
    attempts: attempt,
    evidence: evidence,
    error: error,
    outputTail: outputTail,
    ask: ask,
    diagnosis: diagnosis,
    message: message.isEmpty ? null : message,
  );
}

/// An apply run ended: [outcome] `done`, `needs_input`, `failed`, `send_back` or `cancelled`, the
/// journal and whether the project is [ready].
final class EnvAppliedMessage extends EngineMessage {
  const EnvAppliedMessage({
    this.req,
    this.run = '',
    this.plan,
    this.outcome = '',
    this.steps = const [],
    this.ready = false,
  });
  @override
  final String? req;
  final String run;
  final int? plan;
  final String outcome;
  final List<EnvStepState> steps;
  final bool ready;
}

/// The readiness report ([report] null when there's none yet): reply to `get_readiness`, and after
/// an apply that finished.
final class ReadinessMessage extends EngineMessage {
  const ReadinessMessage({this.req, this.report, this.markdown});
  @override
  final String? req;
  final ReadinessReport? report;
  final String? markdown;
}

/// Reply to `get_env`: `env.toml`, `env.lock` and `devcontainer.json` as text, and the first two parsed.
final class EnvFilesMessage extends EngineMessage {
  const EnvFilesMessage({
    this.req,
    this.envToml = const EnvFile(),
    this.envLock = const EnvFile(),
    this.desired = const {},
    this.lock,
    this.container = const EnvFile(),
  });
  @override
  final String? req;
  final EnvFile envToml, envLock;
  final Map<String, dynamic> desired;
  final Map<String, dynamic>? lock;
  final EnvFile container;
}

/// Reply to `env_drift`: what changed since `env.lock` ([locked] false when there's no lock yet).
final class EnvDriftMessage extends EngineMessage {
  const EnvDriftMessage({this.req, this.ok = true, this.locked = false, this.items = const []});
  @override
  final String? req;
  final bool ok, locked;
  final List<EnvDriftItem> items;
}

List<EnvStepState> _envSteps(Map<String, dynamic> j) => [
  for (final s in _objects(j, 'steps')) EnvStepState.fromJson(s),
];

/// Parses the environment message [type], or returns null when it isn't one.
EngineMessage? _envMessage(String type, Map<String, dynamic> j) => switch (type) {
  'env_detection' => EnvDetectionMessage(
    req: _optStr(j, 'req'),
    detection: EnvDetection.fromJson(j['detection'] is Map ? _object(j, 'detection') : j),
  ),
  'env_plan' => EnvPlanMessage(
    req: _optStr(j, 'req'),
    plan: j['plan'] is Map ? EnvPlan.fromJson(_object(j, 'plan')).withDiff(_envDiff(j['diff'])) : null,
    dryRun: _bool(j, 'dry_run'),
    gate: _str(j, 'gate', 'none'),
    steps: _envSteps(j),
  ),
  'env_gate' => EnvGateMessage(req: _optStr(j, 'req'), gate: EnvGate.fromJson(j)),
  'env_step' => EnvStepMessage(
    run: _str(j, 'run'),
    plan: _optInt(j, 'plan'),
    step: _str(j, 'step'),
    kind: _str(j, 'kind', _envKindOf(_str(j, 'step'))),
    state: _str(j, 'state', 'running'),
    attempt: _int(j, 'attempt'),
    message: _str(j, 'message'),
    evidence: _envText(j, 'evidence'),
    error: _envText(j, 'error'),
    outputTail: _envText(j, 'output_tail'),
    ask: EnvAsk.parse(j['ask']),
    diagnosis: EnvDiagnosis.parse(j['diagnosis']),
  ),
  'env_applied' => EnvAppliedMessage(
    req: _optStr(j, 'req'),
    run: _str(j, 'run'),
    plan: _optInt(j, 'plan'),
    outcome: _str(j, 'outcome'),
    steps: _envSteps(j),
    ready: _bool(j, 'ready'),
  ),
  'readiness' => ReadinessMessage(
    req: _optStr(j, 'req'),
    report: j['report'] is Map ? ReadinessReport.fromJson(_object(j, 'report')) : null,
    markdown: _envText(j, 'markdown'),
  ),
  'env_files' => EnvFilesMessage(
    req: _optStr(j, 'req'),
    envToml: EnvFile.fromJson(j['env_toml']),
    envLock: EnvFile.fromJson(j['env_lock']),
    desired: _object(j, 'desired'),
    lock: _envObject(j['lock']),
    container: EnvFile.fromJson(j['container']),
  ),
  'env_drift' => EnvDriftMessage(
    req: _optStr(j, 'req'),
    ok: j['ok'] != false,
    locked: _bool(j, 'locked'),
    items: [for (final i in _objects(j, 'items')) EnvDriftItem.fromJson(i)],
  ),
  _ => null,
};

/// A step's kind from its id when the engine leaves it out: `runtime:node` is a `runtime` step.
String _envKindOf(String id) => id.contains(':') ? id.substring(0, id.indexOf(':')) : id;
