// Istilam (intake) messages and commands: requests (`submit_task`, `list_tasks`, `get_task`) and
// their sources (`list_sources`, `read_source`, `search_sources`, `approve_source_read`).
// Parsing is tolerant like the rest of the protocol: unknown fields are ignored and missing ones
// fall back to empty values.

part of 'protocol.dart';

Map<String, dynamic> _object(Map<String, dynamic> j, String k) =>
    j[k] is Map ? (j[k] as Map).cast<String, dynamic>() : const <String, dynamic>{};

double? _optDouble(Map<String, dynamic> j, String k) {
  final v = j[k];
  if (v is num && v.isFinite) return v.toDouble();
  if (v is String) return double.tryParse(v);
  return null;
}

/// A page selection as the engine takes it (`"4-6"`, `"2,5-7"`), from text, a number or a list of
/// numbers; empty when [v] says nothing.
String pagesText(Object? v) {
  if (v == null) return '';
  if (v is num) return '${v.toInt()}';
  if (v is List) {
    final pages = [
      for (final p in v)
        if (p is num) p.toInt() else if (p is String && int.tryParse(p) != null) int.parse(p),
    ]..sort();
    if (pages.isEmpty) return [for (final p in v) '$p'].join(',');
    final parts = <String>[];
    var start = pages.first, end = pages.first;
    for (final p in pages.skip(1)) {
      if (p == end || p == end + 1) {
        end = p;
        continue;
      }
      parts.add(start == end ? '$start' : '$start-$end');
      start = end = p;
    }
    parts.add(start == end ? '$start' : '$start-$end');
    return parts.join(',');
  }
  return v.toString().trim();
}

/// What a request asks of intake and planning (`preferences` in `submit_task` and the task).
final class TaskPreferences {
  const TaskPreferences({this.planningMode = 'auto', this.clarification = 'ask', this.sourcesCloud});
  factory TaskPreferences.fromJson(Map<String, dynamic> j) => TaskPreferences(
    planningMode: _str(j, 'planning_mode', 'auto'),
    clarification: _str(j, 'clarification', 'ask'),
    sourcesCloud: _optStr(j, 'sources_cloud'),
  );

  /// `auto`, `lamha`, `mujaz`, `mufassal` or `shamil`.
  final String planningMode;

  /// `ask` or `skip`.
  final String clarification;

  /// `never`, `ask` or `allow`; null keeps the project's setting.
  final String? sourcesCloud;

  Map<String, Object?> toJson() => {
    'planning_mode': planningMode,
    'clarification': clarification,
    'sources_cloud': ?sourcesCloud,
  };
}

/// How intake sized a request: [size] `XS`…`XL`, [risk] `low` / `medium` / `high`, its [type]
/// (`hotfix`, `addition`, `new_feature`, `change`, `scope_change`, `foundation_change`,
/// `new_project`), the planning [mode] it picked, and [why]. On an existing project also who
/// decided the type ([decidedBy] `rules` or `model:<provider:model>`), the plan nodes the words
/// [matches], and the [lane] (`fast` or `normal`) with one reason per check in [laneWhy].
final class TaskClassification {
  const TaskClassification({
    this.size = '',
    this.risk = '',
    this.type = '',
    this.mode = '',
    this.why = '',
    this.decidedBy,
    this.matches = const [],
    this.lane,
    this.laneWhy = const [],
  });
  factory TaskClassification.fromJson(Map<String, dynamic> j) => TaskClassification(
    size: _str(j, 'size'),
    risk: _str(j, 'risk'),
    type: _str(j, 'type'),
    mode: _str(j, 'mode'),
    why: j['why'] is List ? _strings(j, 'why').join(' ') : _str(j, 'why'),
    decidedBy: _optText(j, 'decided_by'),
    matches: [for (final m in _objects(j, 'matches')) ClassificationMatch.fromJson(m)],
    lane: _optText(j, 'lane'),
    laneWhy: j['lane_why'] is String
        ? [
            for (final l in (j['lane_why'] as String).split(RegExp(r'\n|; ')))
              if (l.trim().isNotEmpty) l.trim(),
          ]
        : _textList(j['lane_why']),
  );
  final String size, risk, type, mode, why;
  final String? decidedBy;
  final List<ClassificationMatch> matches;
  final String? lane;
  final List<String> laneWhy;

  /// Whether intake has classified the request yet.
  bool get isEmpty => size.isEmpty && risk.isEmpty && type.isEmpty && mode.isEmpty;

  /// The request may take the hotfix fast lane.
  bool get fastLane => lane == 'fast';

  /// The role's model decided the type, not the rules.
  bool get byModel => decidedBy != null && decidedBy!.startsWith('model:');
}

/// Who sent a request: [kind] `human` or `agent`, and their [id] (`user:ibrahim`).
final class TaskSubmitter {
  const TaskSubmitter({this.kind = '', this.id = ''});
  factory TaskSubmitter.fromJson(Map<String, dynamic> j) => TaskSubmitter(kind: _str(j, 'kind'), id: _str(j, 'id'));
  final String kind, id;
}

/// A line from a source that tried to give instructions; reported, never followed.
final class SuspiciousLine {
  const SuspiciousLine({this.page, required this.text});
  final int? page;
  final String text;
}

/// Pages of a source that need a model to be read ([capability] `ocr` or `vision`), and why.
/// [model] and [costUsd] are what reading them would use, when the engine says.
final class SourceNeed {
  const SourceNeed({this.pages = '', this.capability = '', this.reason = '', this.model, this.costUsd});
  factory SourceNeed.fromJson(Map<String, dynamic> j) => SourceNeed(
    pages: pagesText(j['pages']),
    capability: _str(j, 'capability'),
    reason: _str(j, 'reason'),
    model: _optStr(j, 'model'),
    costUsd: _optDouble(j, 'estimated_cost_usd') ?? _optDouble(j, 'cost_usd'),
  );

  /// The pages, as `approve_source_read` takes them (`"4-6"`); empty for the whole source.
  final String pages;
  final String capability, reason;
  final String? model;
  final double? costUsd;
}

/// One source of a request (`SRC3`): what it is, how it was read and how well, and what it still needs.
final class SourceInfo {
  const SourceInfo({
    required this.id,
    this.name = '',
    this.kind = 'other',
    this.size = 0,
    this.pages = 0,
    this.digest = '',
    this.method = '',
    this.confidence = '',
    this.costUsd,
    this.flags = const [],
    this.suspicious = const [],
    this.needs = const [],
    this.requests = const [],
  });
  factory SourceInfo.fromJson(Map<String, dynamic> j) => SourceInfo(
    id: _str(j, 'id'),
    name: _str(j, 'name', _str(j, 'id')),
    kind: _str(j, 'kind', 'other'),
    size: _int(j, 'size'),
    pages: _int(j, 'pages'),
    digest: _str(j, 'digest'),
    method: _str(j, 'method'),
    confidence: _str(j, 'confidence'),
    costUsd: _optDouble(j, 'cost_usd'),
    flags: _strings(j, 'flags'),
    suspicious: [
      for (final e in (j['suspicious'] is List ? j['suspicious'] as List : const []))
        if (e is Map)
          SuspiciousLine(
            page: e['page'] is num ? (e['page'] as num).toInt() : int.tryParse('${e['page']}'),
            text: (e['text'] ?? '').toString(),
          )
        else if (e != null)
          SuspiciousLine(text: e.toString()),
    ],
    needs: [for (final n in _objects(j, 'needs')) SourceNeed.fromJson(n)],
    requests: _strings(j, 'requests'),
  );

  final String id, name;

  /// `text`, `pdf`, `docx`, `image` or `other`.
  final String kind;

  /// Bytes, and pages (0 when it has none).
  final int size, pages;

  /// One line on what it holds.
  final String digest;

  /// How it was read: `builtin`, `ocr:tesseract`, `vision:<model>`…
  final String method;

  /// `high`, `medium` or `low`; empty before it is read.
  final String confidence;

  /// What reading it cost in USD; null when nothing was spent or the price is unknown.
  final double? costUsd;

  /// What the engine noticed, such as `no_text_layer` or `truncated`.
  final List<String> flags;

  /// Lines that tried to give instructions.
  final List<SuspiciousLine> suspicious;

  /// Pages that still need a model.
  final List<SourceNeed> needs;

  /// The requests (`REQ-0001`) it belongs to.
  final List<String> requests;

  bool get lowConfidence => confidence == 'low';
}

/// A request in the list (`list_tasks`).
final class TaskSummary {
  const TaskSummary({
    required this.id,
    this.text = '',
    this.createdUnix = 0,
    this.status = 'draft',
    this.classification = const TaskClassification(),
    this.sources = 0,
    this.flagged = 0,
  });
  factory TaskSummary.fromJson(Map<String, dynamic> j) => TaskSummary(
    id: _str(j, 'id'),
    text: _str(j, 'text'),
    createdUnix: _int(j, 'created_unix'),
    status: _str(j, 'status', 'draft'),
    classification: TaskClassification.fromJson(_object(j, 'classification')),
    sources: j['sources'] is List ? (j['sources'] as List).length : _int(j, 'sources'),
    flagged: j['flagged'] is List ? (j['flagged'] as List).length : _int(j, 'flagged'),
  );
  final String id, text;
  final int createdUnix;

  /// `draft`, `intake`, `needs_input`, `ready` or `failed`.
  final String status;
  final TaskClassification classification;

  /// How many sources it has, and how many of them are flagged.
  final int sources, flagged;
}

/// One request in full (`get_task`, and the reply to `submit_task`).
final class TaskInfo {
  const TaskInfo({
    required this.id,
    this.text = '',
    this.submitter = const TaskSubmitter(),
    this.preferences = const TaskPreferences(),
    this.createdUnix = 0,
    this.status = 'draft',
    this.classification = const TaskClassification(),
    this.sources = const [],
  });
  factory TaskInfo.fromJson(Map<String, dynamic> j) => TaskInfo(
    id: _str(j, 'id'),
    text: _str(j, 'text'),
    submitter: TaskSubmitter.fromJson(_object(j, 'submitter')),
    preferences: TaskPreferences.fromJson(_object(j, 'preferences')),
    createdUnix: _int(j, 'created_unix'),
    status: _str(j, 'status', 'draft'),
    classification: TaskClassification.fromJson(_object(j, 'classification')),
    sources: [for (final s in _objects(j, 'sources')) SourceInfo.fromJson(s)],
  );
  final String id, text;
  final TaskSubmitter submitter;
  final TaskPreferences preferences;
  final int createdUnix;
  final String status;
  final TaskClassification classification;
  final List<SourceInfo> sources;

  /// This request as a row of the list.
  TaskSummary get summary => TaskSummary(
    id: id,
    text: text,
    createdUnix: createdUnix,
    status: status,
    classification: classification,
    sources: sources.length,
    flagged: sources.where((s) => s.flags.isNotEmpty || s.suspicious.isNotEmpty || s.lowConfidence).length,
  );
}

/// One search hit in a source's text (`search_sources`).
final class SourceHit {
  const SourceHit({required this.id, this.page, this.score = 0, this.snippet = ''});
  factory SourceHit.fromJson(Map<String, dynamic> j) => SourceHit(
    id: _str(j, 'id', _str(j, 'source')),
    page: j['page'] is num ? (j['page'] as num).toInt() : int.tryParse('${j['page']}'),
    score: _double(j, 'score'),
    snippet: _str(j, 'snippet', _str(j, 'text')),
  );
  final String id;
  final int? page;
  final double score;
  final String snippet;
}

/// Gate G0: intake wants to send [pages] of [source] to [model] for [capability], and waits.
final class SourceGate {
  const SourceGate({
    this.request = '',
    required this.source,
    this.name = '',
    this.pages = '',
    this.capability = '',
    this.model = '',
    this.costUsd,
    this.reason = '',
  });
  factory SourceGate.fromJson(Map<String, dynamic> j) => SourceGate(
    request: _str(j, 'request'),
    source: _str(j, 'source', _str(j, 'id')),
    name: _str(j, 'name'),
    pages: pagesText(j['pages']),
    capability: _str(j, 'capability'),
    model: _str(j, 'model'),
    costUsd: _optDouble(j, 'estimated_cost_usd') ?? _optDouble(j, 'cost_usd'),
    reason: _str(j, 'reason'),
  );
  final String request, source, name, pages, capability, model;
  final double? costUsd;
  final String reason;

  /// Identifies the gate, so the same one arriving twice (message and event) shows once.
  String get key => '$request/$source/$pages';
}

/// Reply to `submit_task` and `get_task`: one request in full.
final class TaskMessage extends EngineMessage {
  const TaskMessage({this.req, required this.task});
  @override
  final String? req;
  final TaskInfo task;
}

/// Reply to `list_tasks`.
final class TasksMessage extends EngineMessage {
  const TasksMessage({this.req, required this.items});
  @override
  final String? req;
  final List<TaskSummary> items;
}

/// Reply to `list_sources`.
final class SourcesMessage extends EngineMessage {
  const SourcesMessage({this.req, required this.items});
  @override
  final String? req;
  final List<SourceInfo> items;
}

/// Reply to `read_source`: the extracted text of [pages] of source [id].
final class SourceTextMessage extends EngineMessage {
  const SourceTextMessage({this.req, required this.id, this.pages = '', this.text = '', this.truncated = false});
  @override
  final String? req;
  final String id, pages, text;
  final bool truncated;
}

/// Reply to `search_sources`, best first.
final class SourceHitsMessage extends EngineMessage {
  const SourceHitsMessage({this.req, required this.items});
  @override
  final String? req;
  final List<SourceHit> items;
}

/// A source changed (after `approve_source_read`).
final class SourceUpdatedMessage extends EngineMessage {
  const SourceUpdatedMessage({this.req, required this.source});
  @override
  final String? req;
  final SourceInfo source;
}

/// Gate G0 is waiting: see [SourceGate].
final class SourceGateMessage extends EngineMessage {
  const SourceGateMessage({this.req, required this.gate});
  @override
  final String? req;
  final SourceGate gate;
}

/// Parses the intake message [type], or returns null when it isn't one.
EngineMessage? _intakeMessage(String type, Map<String, dynamic> j) => switch (type) {
  'task' => TaskMessage(req: _optStr(j, 'req'), task: TaskInfo.fromJson(_object(j, 'task'))),
  'tasks' => TasksMessage(
    req: _optStr(j, 'req'),
    items: [for (final t in _objects(j, 'items')) TaskSummary.fromJson(t)],
  ),
  'sources' => SourcesMessage(
    req: _optStr(j, 'req'),
    items: [for (final s in _objects(j, 'items')) SourceInfo.fromJson(s)],
  ),
  'source_text' => SourceTextMessage(
    req: _optStr(j, 'req'),
    id: _str(j, 'id'),
    pages: pagesText(j['pages']),
    text: _str(j, 'text'),
    truncated: _bool(j, 'truncated'),
  ),
  'source_hits' => SourceHitsMessage(
    req: _optStr(j, 'req'),
    items: [for (final h in _objects(j, 'items')) SourceHit.fromJson(h)],
  ),
  'source_updated' => SourceUpdatedMessage(req: _optStr(j, 'req'), source: SourceInfo.fromJson(_object(j, 'source'))),
  'source_gate' => SourceGateMessage(req: _optStr(j, 'req'), gate: SourceGate.fromJson(j)),
  _ => null,
};

/// The `attachments` of `send` and `submit_task`: files on disk by path, content without a file
/// by name with its bytes in base64.
List<Map<String, String>> _attachments(List<String> paths, Map<String, List<int>> blobs) => [
  for (final p in paths) {'path': p},
  for (final e in blobs.entries) {'name': e.key, 'data': base64Encode(e.value)},
];
