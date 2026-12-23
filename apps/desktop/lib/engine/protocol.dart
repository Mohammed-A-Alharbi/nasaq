// Typed messages and commands of the engine protocol v1 (docs/plan/engine-protocol.md).
//
// One JSON object per line. Messages from the engine have "type"; commands to it have "cmd".
// Unknown fields are ignored; unknown message types become [UnknownMessage].

import 'dart:convert';

part 'protocol_assign.dart';
part 'protocol_delivery.dart';
part 'protocol_env.dart';
part 'protocol_execution.dart';
part 'protocol_existing.dart';
part 'protocol_hardening.dart';
part 'protocol_intake.dart';
part 'protocol_plan.dart';
part 'protocol_waves.dart';

/// The protocol version this app speaks.
const int protocolVersion = 1;

String _str(Map<String, dynamic> j, String k, [String fallback = '']) {
  final v = j[k];
  return v == null ? fallback : v.toString();
}

String? _optStr(Map<String, dynamic> j, String k) {
  return j[k]?.toString();
}

int _int(Map<String, dynamic> j, String k) {
  final v = j[k];
  if (v is int) return v;
  if (v is num) return v.toInt();
  if (v is String) return int.tryParse(v) ?? 0;
  return 0;
}

bool _bool(Map<String, dynamic> j, String k) => j[k] == true;

double _double(Map<String, dynamic> j, String k, [double fallback = 0]) {
  final v = j[k];
  if (v is num && v.isFinite) return v.toDouble();
  if (v is String) return double.tryParse(v) ?? fallback;
  return fallback;
}

/// A list of strings; objects in it give their `text` (or `question`, `path`) field.
List<String> _strings(Map<String, dynamic> j, String k) {
  final v = j[k];
  if (v is! List) return const [];
  return [
    for (final e in v)
      if (e is Map) (e['text'] ?? e['question'] ?? e['path'] ?? '').toString() else if (e != null) e.toString(),
  ];
}

List<Map<String, dynamic>> _objects(Map<String, dynamic> j, String k) {
  final v = j[k];
  if (v is! List) return const [];
  return [
    for (final e in v)
      if (e is Map) e.cast<String, dynamic>(),
  ];
}

/// A message from the engine.
sealed class EngineMessage {
  const EngineMessage();

  /// The `req` this message answers, if any.
  String? get req => null;

  /// Parses one line of engine output. Throws [FormatException] if it isn't a JSON object with "type".
  static EngineMessage parseLine(String line) {
    final decoded = jsonDecode(line);
    if (decoded is! Map) throw const FormatException('not a JSON object');
    return fromJson(decoded.cast<String, dynamic>());
  }

  /// Builds a typed message from a decoded object.
  static EngineMessage fromJson(Map<String, dynamic> j) {
    final type = j['type'];
    if (type is! String) throw const FormatException('missing "type"');
    final intake = _intakeMessage(type, j);
    if (intake != null) return intake;
    final plan = _planMessage(type, j);
    if (plan != null) return plan;
    final assign = _assignMessage(type, j);
    if (assign != null) return assign;
    final env = _envMessage(type, j);
    if (env != null) return env;
    final existing = _existingMessage(type, j);
    if (existing != null) return existing;
    final execution = _executionMessage(type, j);
    if (execution != null) return execution;
    final waves = _wavesMessage(type, j);
    if (waves != null) return waves;
    final delivery = _deliveryMessage(type, j);
    if (delivery != null) return delivery;
    final hardening = _hardeningMessage(type, j);
    if (hardening != null) return hardening;
    return switch (type) {
      'ready' => ReadyMessage.fromJson(j),
      'state' => StateMessage.fromJson(j),
      'request_started' => RequestStarted(conversation: _str(j, 'conversation'), text: _str(j, 'text')),
      'text' => TextMessage(_str(j, 'text')),
      'tool_start' => ToolStart(id: _str(j, 'id'), tool: _str(j, 'tool'), subject: _str(j, 'subject')),
      'tool_end' => ToolEnd(id: _str(j, 'id'), tool: _str(j, 'tool'), ok: _bool(j, 'ok'), output: _str(j, 'output')),
      'todos' => TodosMessage([for (final t in _objects(j, 'todos')) Todo.fromJson(t)]),
      'usage' => UsageMessage(inputTokens: _int(j, 'input_tokens'), outputTokens: _int(j, 'output_tokens')),
      'retry' => RetryMessage(attempt: _int(j, 'attempt'), waitSecs: _int(j, 'wait_secs'), error: _str(j, 'error')),
      'approval' => ApprovalMessage(
        id: _str(j, 'id'),
        tool: _str(j, 'tool'),
        subject: _str(j, 'subject'),
        reason: _str(j, 'reason'),
      ),
      'request_finished' => RequestFinished(
        outcome: _str(j, 'outcome', 'completed'),
        error: _optStr(j, 'error'),
        inputTokens: _int(j, 'input_tokens'),
        outputTokens: _int(j, 'output_tokens'),
        ms: _int(j, 'ms'),
      ),
      'conversations' => ConversationsMessage(
        req: _optStr(j, 'req'),
        items: [for (final c in _objects(j, 'items')) ConversationInfo.fromJson(c)],
      ),
      'history' => HistoryMessage(
        conversation: _str(j, 'conversation'),
        messages: [for (final m in _objects(j, 'messages')) HistoryEntry.fromJson(m)],
      ),
      'providers' => ProvidersMessage(
        req: _optStr(j, 'req'),
        items: [for (final p in _objects(j, 'items')) ProviderInfo.fromJson(p)],
      ),
      'models' => ModelsMessage(
        req: _optStr(j, 'req'),
        provider: _optStr(j, 'provider'),
        items: [
          for (final m in (j['items'] is List ? j['items'] as List : const []))
            if (m != null) m is Map ? _str(m.cast<String, dynamic>(), 'id') : m.toString(),
        ],
      ),
      'rules' => RulesMessage(
        req: _optStr(j, 'req'),
        items: [for (final r in _objects(j, 'items')) RuleFile.fromJson(r)],
      ),
      'skills' => SkillsMessage(
        req: _optStr(j, 'req'),
        items: [for (final s in _objects(j, 'items')) SkillInfo.fromJson(s)],
      ),
      'events' => EventsMessage(
        req: _optStr(j, 'req'),
        items: [for (final e in _objects(j, 'items')) EventRecord.fromJson(e)],
      ),
      'event' => EventMessage(
        j['item'] is Map ? EventRecord.fromJson((j['item'] as Map).cast<String, dynamic>()) : EventRecord.empty,
      ),
      'stages' => StagesMessage(
        req: _optStr(j, 'req'),
        items: [for (final s in _objects(j, 'items')) StageInfo.fromJson(s)],
      ),
      'stage_started' => StageStarted(run: _str(j, 'run'), stage: _str(j, 'stage')),
      'stage_progress' => StageProgress(
        run: _str(j, 'run'),
        stage: _str(j, 'stage'),
        step: _int(j, 'step'),
        total: _int(j, 'total'),
        message: _str(j, 'message'),
      ),
      'stage_finished' => StageFinished(
        run: _str(j, 'run'),
        stage: _str(j, 'stage'),
        outcome: _str(j, 'outcome', 'done'),
        artifacts: _strings(j, 'artifacts'),
        questions: _strings(j, 'questions'),
        error: _optStr(j, 'error'),
      ),
      'roles' => RolesMessage(
        req: _optStr(j, 'req'),
        items: [for (final r in _objects(j, 'items')) RoleInfo.fromJson(r)],
      ),
      'routes' => RoutesMessage(
        req: _optStr(j, 'req'),
        items: [for (final r in _objects(j, 'items')) RouteInfo.fromJson(r)],
      ),
      'role_started' => RoleStarted(_str(j, 'role')),
      'role_attempt' => RoleAttempt(role: _str(j, 'role'), attempt: _int(j, 'attempt'), max: _int(j, 'max')),
      'role_rejected' => RoleRejected(
        role: _str(j, 'role'),
        attempt: _int(j, 'attempt'),
        errors: _strings(j, 'errors'),
      ),
      'role_finished' => RoleFinished(
        role: _str(j, 'role'),
        outcome: _str(j, 'outcome', 'failed'),
        provider: _optStr(j, 'provider'),
        model: _optStr(j, 'model'),
        source: _optStr(j, 'source'),
        skipped: _strings(j, 'skipped'),
        output: j['output'],
        attempts: _int(j, 'attempts'),
        inputTokens: _int(j, 'input_tokens'),
        outputTokens: _int(j, 'output_tokens'),
        costUsd: j['cost_usd'] is num ? (j['cost_usd'] as num).toDouble() : null,
        error: _optStr(j, 'error'),
      ),
      'rule' => RuleMessage(
        req: _optStr(j, 'req'),
        scope: _str(j, 'scope', 'project'),
        name: _str(j, 'name'),
        path: _str(j, 'path'),
        text: _str(j, 'text'),
        readOnly: _bool(j, 'read_only'),
      ),
      'settings' => SettingsMessage.fromJson(j),
      'capabilities' => CapabilitiesMessage(
        req: _optStr(j, 'req'),
        items: [for (final c in _objects(j, 'items')) CapabilityInfo.fromJson(c)],
      ),
      'connections' => ConnectionsMessage(
        req: _optStr(j, 'req'),
        items: [for (final c in _objects(j, 'items')) ConnectionInfo.fromJson(c)],
      ),
      'hiraf' => HirafMessage(
        req: _optStr(j, 'req'),
        items: [for (final h in _objects(j, 'items')) HirfaInfo.fromJson(h)],
      ),
      'setup_status' => SetupStatusMessage(
        req: _optStr(j, 'req'),
        items: [for (final i in _objects(j, 'items')) SetupItem.fromJson(i)],
        done: _int(j, 'done'),
        total: _int(j, 'total'),
        ready: _bool(j, 'ready'),
      ),
      'hirfa_env_prepared' => HirfaEnvPreparedMessage(
        req: _optStr(j, 'req'),
        items: [for (final i in _objects(j, 'items')) HirfaEnvResult.fromJson(i)],
      ),
      'hirfa_preview' || 'hirfa_installed' => HirfaPreviewMessage(
        req: _optStr(j, 'req'),
        hirfa: HirfaPreview.fromJson(j['hirfa'] is Map ? (j['hirfa'] as Map).cast<String, dynamic>() : const {}),
        installed: type == 'hirfa_installed',
      ),
      'hiraf_verified' => HirafVerifiedMessage(
        req: _optStr(j, 'req'),
        items: [for (final p in _objects(j, 'items')) PinCheck.fromJson(p)],
      ),
      'mcp_imported' => McpImportedMessage(
        req: _optStr(j, 'req'),
        items: [for (final m in _objects(j, 'items')) McpImport.fromJson(m)],
      ),
      'connection_tested' => ConnectionTestedMessage(
        req: _optStr(j, 'req'),
        result: ConnectionTest.fromJson(j['result'] is Map ? (j['result'] as Map).cast<String, dynamic>() : const {}),
      ),
      'dir' => DirMessage(
        req: _optStr(j, 'req'),
        path: _str(j, 'path'),
        items: [for (final e in _objects(j, 'items')) DirEntry.fromJson(e)],
        truncated: _bool(j, 'truncated'),
      ),
      'file' => FileMessage.fromJson(j),
      'layout' => LayoutMessage(
        req: _optStr(j, 'req'),
        layout: CanvasLayout.fromJson(j['layout'] is Map ? (j['layout'] as Map).cast<String, dynamic>() : const {}),
      ),
      'ok' => OkMessage(
        _optStr(j, 'req'),
        run: _optStr(j, 'run'),
        from: _optStr(j, 'from'),
        removed: _strings(j, 'removed'),
        pin: j['pin'] is Map ? HirfaPin.fromJson((j['pin'] as Map).cast<String, dynamic>()) : null,
        stopping: j['stopping'] is bool ? j['stopping'] as bool : null,
        mode: _optText(j, 'mode'),
        host: RunHost.parse(j['host']),
        queued: _bool(j, 'queued'),
      ),
      'error' => ErrorMessage(
        req: _optStr(j, 'req'),
        code: _str(j, 'code', 'failed'),
        message: _str(j, 'message', 'unknown error'),
      ),
      _ => UnknownMessage(type, j),
    };
  }
}

/// Sent once at start: who the engine is and what it is set up with.
final class ReadyMessage extends EngineMessage {
  const ReadyMessage({
    required this.protocol,
    required this.version,
    required this.cwd,
    required this.project,
    required this.provider,
    required this.model,
    required this.mode,
    required this.modes,
    required this.conversation,
    required this.connected,
  });

  factory ReadyMessage.fromJson(Map<String, dynamic> j) => ReadyMessage(
    protocol: _int(j, 'protocol'),
    version: _str(j, 'version'),
    cwd: _str(j, 'cwd'),
    project: _str(j, 'project'),
    provider: _optStr(j, 'provider'),
    model: _optStr(j, 'model'),
    mode: _str(j, 'mode', 'ask'),
    modes: j['modes'] is List
        ? [for (final m in j['modes'] as List) m.toString()]
        : const ['plan', 'ask', 'auto', 'bypass'],
    conversation: _optStr(j, 'conversation'),
    connected: _bool(j, 'connected'),
  );

  final int protocol;
  final String version, cwd, project, mode;
  final String? provider, model, conversation;
  final List<String> modes;
  final bool connected;
}

/// The engine's current settings and whether it is busy.
final class StateMessage extends EngineMessage {
  const StateMessage({
    this.provider,
    this.model,
    required this.mode,
    this.conversation,
    required this.busy,
    this.connected,
  });

  factory StateMessage.fromJson(Map<String, dynamic> j) => StateMessage(
    provider: _optStr(j, 'provider'),
    model: _optStr(j, 'model'),
    mode: _str(j, 'mode', 'ask'),
    conversation: _optStr(j, 'conversation'),
    busy: _bool(j, 'busy'),
    connected: j['connected'] is bool ? j['connected'] as bool : null,
  );

  final String? provider, model, conversation;
  final String mode;
  final bool busy;

  /// Whether a provider with a model is set up (absent from older engines).
  final bool? connected;
}

/// A queued or new request begins.
final class RequestStarted extends EngineMessage {
  const RequestStarted({required this.conversation, required this.text});
  final String conversation, text;
}

/// A piece of the answer.
final class TextMessage extends EngineMessage {
  const TextMessage(this.text);
  final String text;
}

/// A tool step begins.
final class ToolStart extends EngineMessage {
  const ToolStart({required this.id, required this.tool, required this.subject});
  final String id, tool, subject;
}

/// A tool step ends.
final class ToolEnd extends EngineMessage {
  const ToolEnd({required this.id, required this.tool, required this.ok, required this.output});
  final String id, tool, output;
  final bool ok;
}

/// One entry of the agent's task list.
final class Todo {
  const Todo({required this.content, required this.status});
  factory Todo.fromJson(Map<String, dynamic> j) =>
      Todo(content: _str(j, 'content'), status: _str(j, 'status', 'pending'));
  final String content;

  /// `pending`, `in_progress` or `completed`.
  final String status;
}

/// The task list changed.
final class TodosMessage extends EngineMessage {
  const TodosMessage(this.todos);
  final List<Todo> todos;
}

/// Tokens used in this conversation so far.
final class UsageMessage extends EngineMessage {
  const UsageMessage({required this.inputTokens, required this.outputTokens});
  final int inputTokens, outputTokens;
}

/// A rate-limit or network retry.
final class RetryMessage extends EngineMessage {
  const RetryMessage({required this.attempt, required this.waitSecs, required this.error});
  final int attempt, waitSecs;
  final String error;
}

/// The engine waits for an `approve` with this id.
final class ApprovalMessage extends EngineMessage {
  const ApprovalMessage({required this.id, required this.tool, required this.subject, required this.reason});
  final String id, tool, subject, reason;
}

/// A request ended.
final class RequestFinished extends EngineMessage {
  const RequestFinished({
    required this.outcome,
    this.error,
    required this.inputTokens,
    required this.outputTokens,
    required this.ms,
  });

  /// `completed`, `max_turns`, `repeated_failure`, `failed` or `stopped`.
  final String outcome;
  final String? error;
  final int inputTokens, outputTokens, ms;
}

/// A saved conversation.
final class ConversationInfo {
  const ConversationInfo({required this.id, required this.title, required this.updatedUnix, required this.requests});
  factory ConversationInfo.fromJson(Map<String, dynamic> j) => ConversationInfo(
    id: _str(j, 'id'),
    title: _str(j, 'title'),
    updatedUnix: _int(j, 'updated_unix'),
    requests: _int(j, 'requests'),
  );
  final String id, title;
  final int updatedUnix, requests;
}

/// Reply to `list_conversations`.
final class ConversationsMessage extends EngineMessage {
  const ConversationsMessage({this.req, required this.items});
  @override
  final String? req;
  final List<ConversationInfo> items;
}

/// A tool step inside a resumed message.
final class HistoryTool {
  const HistoryTool({required this.tool, required this.subject, required this.ok});
  final String tool, subject;
  final bool ok;
}

/// One message of a resumed conversation.
final class HistoryEntry {
  const HistoryEntry({required this.role, required this.text, required this.tools});
  factory HistoryEntry.fromJson(Map<String, dynamic> j) => HistoryEntry(
    role: _str(j, 'role', 'assistant'),
    text: _str(j, 'text'),
    tools: [
      for (final t in _objects(j, 'tools'))
        HistoryTool(tool: _str(t, 'tool'), subject: _str(t, 'subject'), ok: t['ok'] != false),
    ],
  );
  final String role, text;
  final List<HistoryTool> tools;
}

/// Sent after `resume`: the conversation so far.
final class HistoryMessage extends EngineMessage {
  const HistoryMessage({required this.conversation, required this.messages});
  final String conversation;
  final List<HistoryEntry> messages;
}

/// A connected model provider.
final class ProviderInfo {
  const ProviderInfo({required this.name, required this.kind, this.defaultModel, required this.isDefault});
  factory ProviderInfo.fromJson(Map<String, dynamic> j) => ProviderInfo(
    name: _str(j, 'name'),
    kind: _str(j, 'kind'),
    defaultModel: _optStr(j, 'default_model'),
    isDefault: _bool(j, 'is_default'),
  );
  final String name, kind;
  final String? defaultModel;
  final bool isDefault;
}

/// Reply to `list_providers`.
final class ProvidersMessage extends EngineMessage {
  const ProvidersMessage({this.req, required this.items});
  @override
  final String? req;
  final List<ProviderInfo> items;
}

/// Reply to `list_models`.
final class ModelsMessage extends EngineMessage {
  const ModelsMessage({this.req, this.provider, required this.items});
  @override
  final String? req;
  final String? provider;
  final List<String> items;
}

/// A skill the engine can use.
final class SkillInfo {
  const SkillInfo({required this.name, required this.hirfa, required this.description, required this.source});
  factory SkillInfo.fromJson(Map<String, dynamic> j) => SkillInfo(
    name: _str(j, 'name'),
    hirfa: _str(j, 'hirfa'),
    description: _str(j, 'description'),
    source: _str(j, 'source'),
  );
  final String name, hirfa, description, source;
}

/// The two layers of settings and rule files: your defaults for every project, and one project's own.
const scopeDefault = 'default', scopeProjectLayer = 'project';

/// One rule file: `instructions` (NASAQ.md, AGENTS.md, CLAUDE.md, read by the agent), `policy`
/// (permission rules) or `project` (the project file), in [scope] `default` (your defaults, beside
/// `config.json`) or `project` (this project's).
final class RuleFile {
  const RuleFile({
    this.scope = scopeProjectLayer,
    required this.kind,
    required this.name,
    required this.path,
    required this.exists,
    this.truncated = false,
    this.starter = false,
    this.inherit,
  });
  factory RuleFile.fromJson(Map<String, dynamic> j) => RuleFile(
    scope: _str(j, 'scope', scopeProjectLayer),
    kind: _str(j, 'kind'),
    name: _str(j, 'name'),
    path: _str(j, 'path'),
    exists: _bool(j, 'exists'),
    truncated: _bool(j, 'truncated'),
    starter: _bool(j, 'starter'),
    inherit: j['inherit'] is bool ? j['inherit'] as bool : null,
  );

  /// `default` or `project`.
  final String scope;
  final String kind, name, path;
  final bool exists;

  /// Longer than the agent reads.
  final bool truncated;

  /// `write_rule` can create it from a starter.
  final bool starter;

  /// For a project's policy: false when it ignores your default rules.
  final bool? inherit;

  /// This file, now existing (after it was created).
  RuleFile created() =>
      RuleFile(scope: scope, kind: kind, name: name, path: path, exists: true, starter: starter, inherit: inherit);
}

/// The project's rule files.
final class RulesMessage extends EngineMessage {
  const RulesMessage({this.req, required this.items});
  @override
  final String? req;
  final List<RuleFile> items;
}

/// Reply to `list_skills`.
final class SkillsMessage extends EngineMessage {
  const SkillsMessage({this.req, required this.items});
  @override
  final String? req;
  final List<SkillInfo> items;
}

/// One record of the event log, as `nasaq events --json` prints it.
final class EventRecord {
  const EventRecord({required this.seq, required this.tsMs, required this.kind, this.request, required this.payload});
  factory EventRecord.fromJson(Map<String, dynamic> j) => EventRecord(
    seq: _int(j, 'seq'),
    tsMs: _int(j, 'ts_ms'),
    kind: _str(j, 'kind'),
    request: _optStr(j, 'request'),
    payload: j['payload'] is Map ? (j['payload'] as Map).cast<String, dynamic>() : const {},
  );
  final int seq, tsMs;
  final String kind;
  final String? request;
  final Map<String, dynamic> payload;

  /// A placeholder for an `event` message without an item; seq 0 is never shown.
  static const empty = EventRecord(seq: 0, tsMs: 0, kind: '', payload: {});
}

/// Reply to `events`.
final class EventsMessage extends EngineMessage {
  const EventsMessage({this.req, required this.items});
  @override
  final String? req;
  final List<EventRecord> items;
}

/// One new event, pushed after `subscribe_events`.
final class EventMessage extends EngineMessage {
  const EventMessage(this.item);
  final EventRecord item;
}

/// A pipeline stage the engine knows, built or not.
final class StageInfo {
  const StageInfo({
    required this.id,
    required this.title,
    this.consumes = const [],
    this.produces = const [],
    this.gate,
    required this.available,
  });
  factory StageInfo.fromJson(Map<String, dynamic> j) => StageInfo(
    id: _str(j, 'id'),
    title: _str(j, 'title'),
    consumes: _strings(j, 'consumes'),
    produces: _strings(j, 'produces'),
    gate: _optStr(j, 'gate'),
    available: _bool(j, 'available'),
  );
  final String id, title;
  final List<String> consumes, produces;

  /// The human gate after this stage (`G1`…), if any.
  final String? gate;

  /// False for stages not built yet.
  final bool available;
}

/// Reply to `list_stages`, in pipeline order.
final class StagesMessage extends EngineMessage {
  const StagesMessage({this.req, required this.items});
  @override
  final String? req;
  final List<StageInfo> items;
}

/// A stage run begins.
final class StageStarted extends EngineMessage {
  const StageStarted({required this.run, required this.stage});
  final String run, stage;
}

/// A stage reports progress: [step] of [total].
final class StageProgress extends EngineMessage {
  const StageProgress({
    required this.run,
    required this.stage,
    required this.step,
    required this.total,
    required this.message,
  });
  final String run, stage, message;
  final int step, total;
}

/// A stage run ends.
final class StageFinished extends EngineMessage {
  const StageFinished({
    required this.run,
    required this.stage,
    required this.outcome,
    this.artifacts = const [],
    this.questions = const [],
    this.error,
  });
  final String run, stage;

  /// `done`, `needs_input`, `send_back` or `failed`.
  final String outcome;

  /// Paths relative to the project.
  final List<String> artifacts;

  /// What the stage asks, for `needs_input`.
  final List<String> questions;
  final String? error;
}

/// Reply to `read_rule`: one rule file's text.
final class RuleMessage extends EngineMessage {
  const RuleMessage({
    this.req,
    this.scope = scopeProjectLayer,
    required this.name,
    required this.path,
    required this.text,
    required this.readOnly,
  });
  @override
  final String? req;

  /// `default` or `project`.
  final String scope;
  final String name, path;

  /// Empty when the file doesn't exist.
  final String text;

  /// True for files the engine manages (`.nasaq/project.toml`).
  final bool readOnly;
}

/// One setting in two layers (`get_settings`): your default, this project's own value (null when it
/// inherits the default) and the value in force. Values are text, or a bool for `inherit_rules`.
final class SettingItem {
  const SettingItem({
    required this.key,
    this.defaultValue,
    this.projectValue,
    this.effective,
    this.choices,
    this.error,
    this.os,
    this.osReason,
  });
  factory SettingItem.fromJson(Map<String, dynamic> j) => SettingItem(
    key: _str(j, 'key'),
    defaultValue: j['default'],
    projectValue: j['project'],
    effective: j['effective'],
    choices: j['choices'] is List ? [for (final c in j['choices'] as List) c.toString()] : null,
    error: _optStr(j, 'error'),
    os: _optStr(j, 'os'),
    osReason: _optStr(j, 'os_reason'),
  );

  /// `notify` only (M11): whether this computer can show an OS notification (`available`,
  /// `unavailable`, or `off` by `NASAQ_NOTIFY=off` in the engine's environment), and why not.
  final String? os, osReason;

  /// `mode`, `inherit_rules`, `provider`, `model`, `cloud`, `pin.<capability>` or `model.<ability>`.
  final String key;
  final Object? defaultValue, projectValue, effective;

  /// The values it can take, when the engine lists them.
  final List<String>? choices;

  /// Why the value in force couldn't be worked out (a broken policy file).
  final String? error;

  /// Whether this project sets its own value. `inherit_rules` is always sent as a bool: the
  /// project sets it only when it differs from the default (`true`).
  bool get projectSets => key == 'inherit_rules' ? projectValue == false : projectValue != null;

  /// A value as text, or null.
  static String? text(Object? v) => v?.toString();
}

/// Reply to `get_settings`.
final class SettingsMessage extends EngineMessage {
  const SettingsMessage({this.req, required this.isProject, required this.items, this.files = const {}});
  factory SettingsMessage.fromJson(Map<String, dynamic> j) => SettingsMessage(
    req: _optStr(j, 'req'),
    isProject: _bool(j, 'project'),
    items: [for (final i in _objects(j, 'items')) SettingItem.fromJson(i)],
    files: {
      if (j['files'] is Map)
        for (final e in (j['files'] as Map).entries)
          if (e.value != null) e.key.toString(): e.value.toString(),
    },
  );
  @override
  final String? req;

  /// Whether the folder is a project (`.nasaq/project.toml`); project settings need one.
  final bool isProject;
  final List<SettingItem> items;

  /// Where each layer lives: `default_policy`, `default_instructions`, `project_policy`, `project`.
  final Map<String, String> files;

  /// The setting named [key], if the engine sent it.
  SettingItem? operator [](String key) => items.where((i) => i.key == key).firstOrNull;
}

/// One way to do a capability's job (`list_capabilities`).
final class CapabilityMethod {
  const CapabilityMethod({
    required this.id,
    required this.kind,
    required this.run,
    this.connection,
    this.needs,
    this.chainOnly = false,
    this.steps = const [],
    this.goodFor = const [],
  });
  factory CapabilityMethod.fromJson(Map<String, dynamic> j) => CapabilityMethod(
    id: _str(j, 'id'),
    kind: _str(j, 'kind', 'tool'),
    run: _str(j, 'run', 'local'),
    connection: _optStr(j, 'connection'),
    needs: _optStr(j, 'needs'),
    chainOnly: _bool(j, 'chain_only'),
    steps: _strings(j, 'steps'),
    goodFor: _strings(j, 'good_for'),
  );
  final String id;

  /// `tool`, `service`, `mcp`, `model`, `instructions` or `chain`.
  final String kind;

  /// Where it runs: `local`, `self` (a server you run) or `cloud`.
  final String run;

  /// The connection a `service` or `mcp` method uses.
  final String? connection;

  /// The model ability a `model` method asks for (`text`, `vision`, `image`, `embed`).
  final String? needs;

  /// Only runs inside a chain; it can't be pinned.
  final bool chainOnly;

  /// A `chain`'s methods, in order.
  final List<String> steps;
  final List<String> goodFor;
}

/// The method a capability would use now: [method], the [steps] that run and where each runs ([runs]).
final class CapabilityPick {
  const CapabilityPick({required this.method, this.steps = const [], this.runs = const []});
  factory CapabilityPick.fromJson(Map<String, dynamic> j) =>
      CapabilityPick(method: _str(j, 'method'), steps: _strings(j, 'steps'), runs: _strings(j, 'runs'));
  final String method;
  final List<String> steps, runs;
}

/// A method passed over, and why.
final class SkippedMethod {
  const SkippedMethod(this.method, this.reason);
  final String method, reason;
}

/// A job the agent can ask for (`document.read`, `image.create`…), with its methods and the one
/// it would use now.
final class CapabilityInfo {
  const CapabilityInfo({
    required this.id,
    this.tool = '',
    this.summary = '',
    this.hirfa = '',
    this.effect = 'write',
    this.methods = const [],
    this.picked,
    this.skipped = const [],
  });
  factory CapabilityInfo.fromJson(Map<String, dynamic> j) => CapabilityInfo(
    id: _str(j, 'id'),
    tool: _str(j, 'tool'),
    summary: _str(j, 'summary'),
    hirfa: _str(j, 'hirfa'),
    effect: _str(j, 'effect', 'write'),
    methods: [for (final m in _objects(j, 'methods')) CapabilityMethod.fromJson(m)],
    picked: j['picked'] is Map ? CapabilityPick.fromJson((j['picked'] as Map).cast<String, dynamic>()) : null,
    skipped: [for (final s in _objects(j, 'skipped')) SkippedMethod(_str(s, 'method'), _str(s, 'reason'))],
  );
  final String id, tool, summary, hirfa;

  /// `read` (reads documents, pages, search) or `write` (makes files).
  final String effect;
  final List<CapabilityMethod> methods;

  /// What would run now; null when no method can run here.
  final CapabilityPick? picked;

  /// The methods that wouldn't run, with the reason.
  final List<SkippedMethod> skipped;

  /// Why [method] wouldn't run now, if it was skipped.
  String? skippedReason(String method) => skipped.where((s) => s.method == method).firstOrNull?.reason;
}

/// Reply to `list_capabilities`.
final class CapabilitiesMessage extends EngineMessage {
  const CapabilitiesMessage({this.req, required this.items});
  @override
  final String? req;
  final List<CapabilityInfo> items;
}

/// One field of a connection's form. Secret values are never sent: only whether they're [set].
final class ConnectionField {
  const ConnectionField({
    required this.name,
    required this.label,
    this.secret = false,
    this.defaultValue,
    this.value,
    this.set = false,
  });
  factory ConnectionField.fromJson(Map<String, dynamic> j) => ConnectionField(
    name: _str(j, 'name'),
    label: _str(j, 'label', _str(j, 'name')),
    secret: _bool(j, 'secret'),
    defaultValue: _optStr(j, 'default'),
    // Never keep a secret's value, even if an engine sent one.
    value: _bool(j, 'secret') ? null : _optStr(j, 'value'),
    set: _bool(j, 'set'),
  );
  final String name, label;
  final bool secret;
  final String? defaultValue;

  /// The saved value of a plain field.
  final String? value;

  /// Whether a value is saved (for a secret, in the OS keychain).
  final bool set;
}

/// A service or MCP server the skills can use, and whether it is set up.
final class ConnectionInfo {
  const ConnectionInfo({
    required this.id,
    required this.name,
    this.docs = '',
    this.hirfa = '',
    this.kind = 'service',
    this.connected = false,
    this.fields = const [],
  });
  factory ConnectionInfo.fromJson(Map<String, dynamic> j) => ConnectionInfo(
    id: _str(j, 'id'),
    name: _str(j, 'name', _str(j, 'id')),
    docs: _str(j, 'docs'),
    hirfa: _str(j, 'hirfa'),
    kind: _str(j, 'kind', 'service'),
    connected: _bool(j, 'connected'),
    fields: [for (final f in _objects(j, 'fields')) ConnectionField.fromJson(f)],
  );
  final String id, name, docs, hirfa;

  /// `service` or `mcp`.
  final String kind;
  final bool connected;
  final List<ConnectionField> fields;
}

/// Reply to `list_connections`.
final class ConnectionsMessage extends EngineMessage {
  const ConnectionsMessage({this.req, required this.items});
  @override
  final String? req;
  final List<ConnectionInfo> items;
}

/// Where a Hirfa command acts: this project (`.nasaq/hiraf/`, its lock) or the library (every project).
const hirfaScopeProject = 'project', hirfaScopeLibrary = 'library';

/// One installed Hirfa (`list_hiraf`), on or off, with its versions and pin.
final class HirfaInfo {
  const HirfaInfo({
    required this.id,
    this.name = '',
    this.version = '',
    this.description = '',
    this.source = 'library',
    this.dir = '',
    this.folder = '',
    this.canPin = false,
    this.canRemove = false,
    this.enabled = true,
    this.disabledEverywhere = false,
    this.projectEnabled,
    this.versions = const [],
    this.pinned,
    this.note,
    this.skills = const [],
    this.capabilities = const [],
    this.connections = const [],
    this.env = HirfaEnv.none,
  });
  factory HirfaInfo.fromJson(Map<String, dynamic> j) => HirfaInfo(
    id: _str(j, 'id'),
    name: _str(j, 'name', _str(j, 'id')),
    version: _str(j, 'version'),
    description: _str(j, 'description'),
    source: _str(j, 'source', 'library'),
    dir: _str(j, 'dir'),
    folder: _str(j, 'folder', _str(j, 'dir')),
    canPin: _bool(j, 'can_pin'),
    canRemove: _bool(j, 'can_remove'),
    enabled: j['enabled'] != false,
    disabledEverywhere: _bool(j, 'disabled_everywhere'),
    projectEnabled: j['project_enabled'] is bool ? j['project_enabled'] as bool : null,
    versions: _strings(j, 'versions'),
    pinned: _optStr(j, 'pinned'),
    note: _optStr(j, 'note'),
    skills: _strings(j, 'skills'),
    capabilities: _strings(j, 'capabilities'),
    connections: _strings(j, 'connections'),
    env: j['env'] is Map ? HirfaEnv.fromJson((j['env'] as Map).cast<String, dynamic>()) : HirfaEnv.none,
  );
  final String id, name, version, description;

  /// `project` (`.nasaq/hiraf/`), `env` (`NASAQ_HIRAF`) or `library`.
  final String source;

  /// The folder of the version in use.
  final String dir;

  /// The folder of every installed version: what removing all of them deletes.
  final String folder;

  /// Whether the engine allows pinning it (library Hiraf) and removing it (not `NASAQ_HIRAF` ones).
  final bool canPin, canRemove;

  /// Whether it is on here; an off Hirfa provides nothing.
  final bool enabled;

  /// Turned off for every project.
  final bool disabledEverywhere;

  /// This project's own choice, which wins over [disabledEverywhere]; null when it has none.
  final bool? projectEnabled;

  /// Every installed version, newest first.
  final List<String> versions;

  /// The version this project's lock pins, if any.
  final String? pinned;

  /// Something to know, such as a pinned version that isn't installed.
  final String? note;

  /// What it provides (empty while it is off).
  final List<String> skills, capabilities, connections;

  /// Whether its Python and Node packages are prepared.
  final HirfaEnv env;
}

/// Whether a Hirfa's packages are prepared (`list_hiraf` `env`); they are installed once per user
/// and shared by every project.
final class HirfaEnv {
  const HirfaEnv({this.state = 'none', this.packages = const [], this.failed = const [], this.python});
  factory HirfaEnv.fromJson(Map<String, dynamic> j) => HirfaEnv(
    state: _str(j, 'state', 'none'),
    packages: _strings(j, 'packages'),
    failed: _strings(j, 'failed'),
    python: _optStr(j, 'python'),
  );

  /// A Hirfa that needs no packages.
  static const none = HirfaEnv();

  /// `none` (it needs no packages), `ready` or `missing` (not prepared yet).
  final String state;

  /// The Python and Node packages it needs.
  final List<String> packages;

  /// Packages that didn't install when it was prepared.
  final List<String> failed;

  /// The Python of its environment, once prepared.
  final String? python;

  bool get needsPackages => state != 'none';
  bool get ready => state == 'ready';
}

/// What preparing one package set did (`prepare_hirfa_env`): where it is, which packages failed
/// and how long it took, or the [error].
final class HirfaEnvResult {
  const HirfaEnvResult({
    required this.id,
    this.kind = 'python',
    this.ok = false,
    this.dir,
    this.failed = const [],
    this.tool,
    this.secs = 0,
    this.error,
  });
  factory HirfaEnvResult.fromJson(Map<String, dynamic> j) => HirfaEnvResult(
    id: _str(j, 'id'),
    kind: _str(j, 'kind', 'python'),
    ok: _bool(j, 'ok'),
    dir: _optStr(j, 'dir'),
    failed: _strings(j, 'failed'),
    tool: _optStr(j, 'tool'),
    secs: _int(j, 'secs'),
    error: _optStr(j, 'error'),
  );

  /// The Hirfa it belongs to.
  final String id;

  /// `python` or `node`.
  final String kind;
  final bool ok;
  final String? dir;

  /// Packages that didn't install.
  final List<String> failed;

  /// The installer used, such as `uv` or `pip`.
  final String? tool;
  final int secs;
  final String? error;
}

/// Reply to `prepare_hirfa_env`, sent when every package set is done.
final class HirfaEnvPreparedMessage extends EngineMessage {
  const HirfaEnvPreparedMessage({this.req, required this.items});
  @override
  final String? req;
  final List<HirfaEnvResult> items;
}

/// The step that fixes a setup item: a [label], the terminal [command], and for the app an engine
/// command to send ([actionCmd]) or a view to open ([view]: `settings`, `roles`, `capabilities`,
/// `projects`).
final class SetupFix {
  const SetupFix({this.label = '', this.command = '', this.actionCmd, this.view});
  factory SetupFix.fromJson(Map<String, dynamic> j) => SetupFix(
    label: _str(j, 'label'),
    command: _str(j, 'command'),
    actionCmd: j['action'] is Map ? _optStr((j['action'] as Map).cast<String, dynamic>(), 'cmd') : null,
    view: _optStr(j, 'view'),
  );
  final String label, command;
  final String? actionCmd, view;
}

/// One row of the getting-started checklist (`setup_status`). [title] and [detail] are the
/// engine's English; the app translates titles by [id].
final class SetupItem {
  const SetupItem({
    required this.id,
    this.title = '',
    this.ok = false,
    this.required = false,
    this.detail = '',
    this.fix,
  });
  factory SetupItem.fromJson(Map<String, dynamic> j) => SetupItem(
    id: _str(j, 'id'),
    title: _str(j, 'title', _str(j, 'id')),
    ok: _bool(j, 'ok'),
    required: _bool(j, 'required'),
    detail: _str(j, 'detail'),
    fix: j['fix'] is Map ? SetupFix.fromJson((j['fix'] as Map).cast<String, dynamic>()) : null,
  );

  /// `provider`, `roles`, `skills`, `search`, `tools` or `project`.
  final String id;
  final String title;
  final bool ok;

  /// Whether NASAQ can't work until it is done.
  final bool required;
  final String detail;
  final SetupFix? fix;
}

/// Reply to `setup_status`: the getting-started checklist; [ready] once every required item is done.
final class SetupStatusMessage extends EngineMessage {
  const SetupStatusMessage({this.req, required this.items, this.done = 0, this.total = 0, this.ready = false});
  @override
  final String? req;
  final List<SetupItem> items;
  final int done, total;
  final bool ready;

  /// Whether every item is done, required or not.
  bool get allDone => items.every((i) => i.ok);
}

/// Reply to `list_hiraf`.
final class HirafMessage extends EngineMessage {
  const HirafMessage({this.req, required this.items});
  @override
  final String? req;
  final List<HirfaInfo> items;
}

/// A capability a Hirfa would add, and where each of its methods runs (`local`, `self`, `cloud`).
final class HirfaCapability {
  const HirfaCapability(this.id, this.runs);
  final String id;
  final List<String> runs;
}

/// What a source would install (`inspect_hirfa`), or what was installed (`install_hirfa`).
final class HirfaPreview {
  const HirfaPreview({
    required this.id,
    this.name = '',
    this.version = '',
    this.description = '',
    this.skills = const [],
    this.capabilities = const [],
    this.connections = const [],
    this.needs = const [],
    this.imported = false,
    this.usesCloud = false,
    this.destination,
    this.exists = false,
  });
  factory HirfaPreview.fromJson(Map<String, dynamic> j) => HirfaPreview(
    id: _str(j, 'id'),
    name: _str(j, 'name', _str(j, 'id')),
    version: _str(j, 'version'),
    description: _str(j, 'description'),
    skills: _strings(j, 'skills'),
    capabilities: [for (final c in _objects(j, 'capabilities')) HirfaCapability(_str(c, 'id'), _strings(c, 'runs'))],
    connections: _strings(j, 'connections'),
    needs: _strings(j, 'needs'),
    imported: _bool(j, 'imported'),
    usesCloud: _bool(j, 'uses_cloud'),
    destination: _optStr(j, 'destination'),
    exists: _bool(j, 'exists'),
  );
  final String id, name, version, description;
  final List<String> skills;
  final List<HirfaCapability> capabilities;

  /// The connections its skills use.
  final List<String> connections;

  /// Runtimes, packages and tools it needs.
  final List<String> needs;

  /// Its manifest was made from `SKILL.md` folders.
  final bool imported;

  /// A method of one of its capabilities runs in the cloud.
  final bool usesCloud;

  /// The folder it goes to (null when the engine couldn't work it out).
  final String? destination;

  /// That version is already installed there; installing needs `replace`.
  final bool exists;
}

/// Reply to `inspect_hirfa` (`hirfa_preview`) and `install_hirfa` ([installed]).
final class HirfaPreviewMessage extends EngineMessage {
  const HirfaPreviewMessage({this.req, required this.hirfa, this.installed = false});
  @override
  final String? req;
  final HirfaPreview hirfa;

  /// Sent after `install_hirfa`: [hirfa]'s destination is where it was installed.
  final bool installed;
}

/// One pin of the project's lock checked (`verify_hiraf`).
final class PinCheck {
  const PinCheck({required this.id, required this.version, required this.state, this.detail = ''});
  factory PinCheck.fromJson(Map<String, dynamic> j) => PinCheck(
    id: _str(j, 'id'),
    version: _str(j, 'version'),
    state: _str(j, 'state', 'missing'),
    detail: _str(j, 'detail'),
  );
  final String id, version;

  /// `ok`, `missing`, `changed` or `unreadable`.
  final String state;
  final String detail;
  bool get ok => state == 'ok';
}

/// Reply to `verify_hiraf`.
final class HirafVerifiedMessage extends EngineMessage {
  const HirafVerifiedMessage({this.req, required this.items});
  @override
  final String? req;
  final List<PinCheck> items;
}

/// One server from an imported MCP config (`import_mcp`).
final class McpImport {
  const McpImport({
    required this.id,
    this.name = '',
    this.hirfa = '',
    this.capability = '',
    this.transport = 'stdio',
    this.connected = false,
    this.missing = const [],
    this.secrets = const [],
    this.notes = const [],
  });
  factory McpImport.fromJson(Map<String, dynamic> j) => McpImport(
    id: _str(j, 'id'),
    name: _str(j, 'name', _str(j, 'id')),
    hirfa: _str(j, 'hirfa'),
    capability: _str(j, 'capability'),
    transport: _str(j, 'transport', 'stdio'),
    connected: _bool(j, 'connected'),
    missing: _strings(j, 'missing'),
    secrets: _strings(j, 'secrets'),
    notes: _strings(j, 'notes'),
  );

  /// The connection id; [hirfa] is `mcp-<id>`, [capability] `mcp.<id>`.
  final String id, name, hirfa, capability;

  /// `stdio` or `http`.
  final String transport;
  final bool connected;

  /// Fields the config refers to but doesn't hold; `add_connection` fills them.
  final List<String> missing;

  /// Fields whose values went to the OS keychain.
  final List<String> secrets;
  final List<String> notes;
}

/// Reply to `import_mcp`.
final class McpImportedMessage extends EngineMessage {
  const McpImportedMessage({this.req, required this.items});
  @override
  final String? req;
  final List<McpImport> items;
}

/// A tool an MCP server offers.
final class McpTool {
  const McpTool(this.name, this.description);
  final String name, description;
}

/// What `test_connection` found: an MCP server's name, version and tools, or a service's [detail].
final class ConnectionTest {
  const ConnectionTest({
    required this.id,
    this.ok = false,
    this.kind = 'mcp',
    this.serverName,
    this.serverVersion,
    this.protocol,
    this.tools = const [],
    this.summaryUpdated = false,
    this.detail,
  });
  factory ConnectionTest.fromJson(Map<String, dynamic> j) {
    final server = j['server'] is Map ? (j['server'] as Map).cast<String, dynamic>() : const <String, dynamic>{};
    return ConnectionTest(
      id: _str(j, 'id'),
      ok: _bool(j, 'ok'),
      kind: _str(j, 'kind', 'mcp'),
      serverName: _optStr(server, 'name'),
      serverVersion: _optStr(server, 'version'),
      protocol: _optStr(server, 'protocol'),
      tools: [for (final t in _objects(j, 'tools')) McpTool(_str(t, 'name'), _str(t, 'description'))],
      summaryUpdated: _bool(j, 'summary_updated'),
      detail: _optStr(j, 'detail'),
    );
  }
  final String id;
  final bool ok;

  /// `mcp` or `service`.
  final String kind;
  final String? serverName, serverVersion, protocol;
  final List<McpTool> tools;

  /// The tools were written into the imported server's capability summary.
  final bool summaryUpdated;

  /// For a service: what was checked.
  final String? detail;
}

/// Reply to `test_connection`, sent when the test is done.
final class ConnectionTestedMessage extends EngineMessage {
  const ConnectionTestedMessage({this.req, required this.result});
  @override
  final String? req;
  final ConnectionTest result;
}

/// The pin `pin_hirfa` wrote to `.nasaq/hiraf.lock`.
final class HirfaPin {
  const HirfaPin({required this.id, required this.version, this.sha256});
  factory HirfaPin.fromJson(Map<String, dynamic> j) =>
      HirfaPin(id: _str(j, 'id'), version: _str(j, 'version'), sha256: _optStr(j, 'sha256'));
  final String id, version;
  final String? sha256;
}

/// One entry of a project folder (`list_dir`).
final class DirEntry {
  const DirEntry({
    required this.name,
    required this.path,
    required this.isDir,
    this.size,
    this.ignored = false,
    this.secret = false,
    this.link = false,
  });
  factory DirEntry.fromJson(Map<String, dynamic> j) => DirEntry(
    name: _str(j, 'name'),
    path: _str(j, 'path'),
    isDir: _str(j, 'kind') == 'dir',
    size: j['size'] is num ? (j['size'] as num).toInt() : null,
    ignored: _bool(j, 'ignored'),
    secret: _bool(j, 'secret'),
    link: _bool(j, 'link'),
  );
  final String name;

  /// Relative to the project, with `/`.
  final String path;
  final bool isDir;

  /// Bytes, for files.
  final int? size;

  /// Left out by `.gitignore`.
  final bool ignored;

  /// Never previewed (per the permission rules).
  final bool secret;

  /// A symbolic link.
  final bool link;
}

/// Reply to `list_dir`: one folder, folders first.
final class DirMessage extends EngineMessage {
  const DirMessage({this.req, required this.path, required this.items, this.truncated = false});
  @override
  final String? req;

  /// Relative to the project; empty for the project folder.
  final String path;
  final List<DirEntry> items;

  /// Over 2000 entries; the rest aren't listed.
  final bool truncated;
}

/// What `read_file` found.
enum FileKind { text, image, pdf, binary, secret, tooLarge }

/// Reply to `read_file`: a preview of one file.
final class FileMessage extends EngineMessage {
  const FileMessage({
    this.req,
    required this.path,
    required this.name,
    required this.size,
    required this.kind,
    this.text,
    this.language = 'text',
    this.lines = 0,
    this.truncated = false,
    this.mediaType,
    this.data,
  });
  factory FileMessage.fromJson(Map<String, dynamic> j) => FileMessage(
    req: _optStr(j, 'req'),
    path: _str(j, 'path'),
    name: _str(j, 'name'),
    size: _int(j, 'size'),
    kind: switch (_str(j, 'kind')) {
      'text' => FileKind.text,
      'image' => FileKind.image,
      'pdf' => FileKind.pdf,
      'secret' => FileKind.secret,
      'too_large' => FileKind.tooLarge,
      _ => FileKind.binary,
    },
    text: _optStr(j, 'text'),
    language: _str(j, 'language', 'text'),
    lines: _int(j, 'lines'),
    truncated: _bool(j, 'truncated'),
    mediaType: _optStr(j, 'media_type'),
    data: _optStr(j, 'data'),
  );
  @override
  final String? req;
  final String path, name;
  final int size;
  final FileKind kind;

  /// For `text` (and SVG images): the text, cut at the limit when [truncated].
  final String? text;

  /// For `text`: a short language name from the file name (`rust`, `json`, `markdown`, `text`…).
  final String language;
  final int lines;
  final bool truncated;

  /// For `image` and `pdf`.
  final String? mediaType;

  /// For `image` and `pdf`: the bytes, base64.
  final String? data;

  /// [data] decoded, or empty.
  List<int> get bytes {
    final d = data;
    if (d == null || d.isEmpty) return const [];
    try {
      return base64Decode(d);
    } on FormatException {
      return const [];
    }
  }
}

/// A node's place on the canvas, in canvas units.
final class NodePosition {
  const NodePosition(this.x, this.y);
  final double x, y;

  @override
  bool operator ==(Object other) => other is NodePosition && other.x == x && other.y == y;
  @override
  int get hashCode => Object.hash(x, y);
}

/// What part of the canvas is shown: the canvas origin is drawn at ([x], [y]) on screen, scaled by [zoom].
final class CanvasViewport {
  const CanvasViewport({this.x = 0, this.y = 0, this.zoom = 1});
  final double x, y, zoom;

  @override
  bool operator ==(Object other) => other is CanvasViewport && other.x == x && other.y == y && other.zoom == zoom;
  @override
  int get hashCode => Object.hash(x, y, zoom);
}

/// The canvas layout stored in `.nasaq/canvas/layout.json`: node positions and the viewport.
final class CanvasLayout {
  const CanvasLayout({this.schema = 1, this.nodes = const {}, this.viewport = const CanvasViewport()});
  factory CanvasLayout.fromJson(Map<String, dynamic> j) {
    final nodes = j['nodes'] is Map ? (j['nodes'] as Map).cast<String, dynamic>() : const <String, dynamic>{};
    final v = j['viewport'] is Map ? (j['viewport'] as Map).cast<String, dynamic>() : const <String, dynamic>{};
    final zoom = _double(v, 'zoom', 1);
    return CanvasLayout(
      schema: j.containsKey('schema') ? _int(j, 'schema') : 1,
      nodes: {
        for (final e in nodes.entries)
          if (e.value is Map)
            e.key: NodePosition(
              _double((e.value as Map).cast<String, dynamic>(), 'x'),
              _double((e.value as Map).cast<String, dynamic>(), 'y'),
            ),
      },
      viewport: CanvasViewport(x: _double(v, 'x'), y: _double(v, 'y'), zoom: zoom > 0 ? zoom : 1),
    );
  }

  final int schema;
  final Map<String, NodePosition> nodes;
  final CanvasViewport viewport;

  /// This layout with [id] at [p].
  CanvasLayout withNode(String id, NodePosition p) =>
      CanvasLayout(schema: schema, nodes: {...nodes, id: p}, viewport: viewport);

  /// This layout with another viewport.
  CanvasLayout withViewport(CanvasViewport v) => CanvasLayout(schema: schema, nodes: nodes, viewport: v);

  Map<String, Object?> toJson() => {
    'schema': schema,
    'nodes': {
      for (final e in nodes.entries) e.key: {'x': e.value.x, 'y': e.value.y},
    },
    'viewport': {'x': viewport.x, 'y': viewport.y, 'zoom': viewport.zoom},
  };
}

/// Reply to `get_layout`.
final class LayoutMessage extends EngineMessage {
  const LayoutMessage({this.req, required this.layout});
  @override
  final String? req;
  final CanvasLayout layout;
}

/// What a role's model resolves to now: [provider] and [model] through [binding] (and [route]),
/// or [error] when nothing can be used.
final class RoleResolution {
  const RoleResolution({
    this.provider = '',
    this.model = '',
    this.binding = '',
    this.source = '',
    this.route,
    this.skipped = const [],
    this.error,
  });
  factory RoleResolution.fromJson(Map<String, dynamic> j) => RoleResolution(
    provider: _str(j, 'provider'),
    model: _str(j, 'model'),
    binding: _str(j, 'binding'),
    source: _str(j, 'source'),
    route: _optStr(j, 'route'),
    skipped: _strings(j, 'skipped'),
    error: _optStr(j, 'error') ?? (j.isEmpty ? 'The engine sent no model for this role.' : null),
  );
  final String provider, model, binding;

  /// `request`, `project`, `global`, `default` or `fallback`.
  final String source;

  /// The route the model came through, if any.
  final String? route;

  /// Each choice skipped on the way, with its reason.
  final List<String> skipped;

  /// Why no model can be used; the other fields are empty then.
  final String? error;

  /// `provider:model`, or empty.
  String get id => provider.isEmpty ? model : '$provider:$model';
}

/// A role (pipeline.md §15): its names, what it is for, and which model it uses.
final class RoleInfo {
  const RoleInfo({
    required this.id,
    required this.en,
    required this.ar,
    this.purpose = '',
    required this.available,
    required this.binding,
    required this.source,
    this.defaultBinding = '',
    this.fallback = const [],
    required this.resolved,
  });
  factory RoleInfo.fromJson(Map<String, dynamic> j) {
    final display = j['display'] is Map ? (j['display'] as Map).cast<String, dynamic>() : const <String, dynamic>{};
    return RoleInfo(
      id: _str(j, 'id'),
      en: _str(display, 'en', _str(j, 'id')),
      ar: _str(display, 'ar', _str(display, 'en', _str(j, 'id'))),
      purpose: _str(j, 'purpose'),
      available: _bool(j, 'available'),
      binding: _str(j, 'binding'),
      source: _str(j, 'source', 'default'),
      defaultBinding: _str(j, 'default'),
      fallback: _strings(j, 'fallback'),
      resolved: RoleResolution.fromJson(
        j['resolved'] is Map ? (j['resolved'] as Map).cast<String, dynamic>() : const <String, dynamic>{},
      ),
    );
  }
  final String id, en, ar, purpose;

  /// False while the role's stage isn't built; its model can still be chosen.
  final bool available;

  /// What's set: `provider:model` or `route:<name>`.
  final String binding;

  /// Where [binding] is set: `project`, `global` or `default`.
  final String source;

  /// The role's own default binding, and what it falls back to.
  final String defaultBinding;
  final List<String> fallback;
  final RoleResolution resolved;

  /// The role's name in Arabic or English.
  String name(bool arabic) => arabic ? ar : en;
}

/// Reply to `list_roles`.
final class RolesMessage extends EngineMessage {
  const RolesMessage({this.req, required this.items});
  @override
  final String? req;
  final List<RoleInfo> items;
}

/// A named route (`fast`, `balanced`, `smart`…) and the model it points at.
final class RouteInfo {
  const RouteInfo({required this.route, this.model, required this.source, this.reason, this.strategy = 'quality'});
  factory RouteInfo.fromJson(Map<String, dynamic> j) => RouteInfo(
    route: _str(j, 'route'),
    model: _optStr(j, 'model'),
    source: _str(j, 'source', 'unset'),
    reason: _optStr(j, 'reason'),
    strategy: _str(j, 'strategy', 'quality'),
  );
  final String route;

  /// `provider:model`, or null when no model can fill the route.
  final String? model;

  /// `project`, `global`, `auto` (filled from the connected models) or `unset`.
  final String source;

  /// Why NASAQ chose this model, for an `auto` route.
  final String? reason;

  /// How unset routes are filled: `quality`, `cost`, `local` or `off`.
  final String strategy;
}

/// Reply to `list_routes`.
final class RoutesMessage extends EngineMessage {
  const RoutesMessage({this.req, required this.items});
  @override
  final String? req;
  final List<RouteInfo> items;
}

/// A role run begins.
final class RoleStarted extends EngineMessage {
  const RoleStarted(this.role);
  final String role;
}

/// Attempt [attempt] of [max] of a role run begins.
final class RoleAttempt extends EngineMessage {
  const RoleAttempt({required this.role, required this.attempt, required this.max});
  final String role;
  final int attempt, max;
}

/// The model's answer didn't match the role's schema; [errors] go back to the model.
final class RoleRejected extends EngineMessage {
  const RoleRejected({required this.role, required this.attempt, required this.errors});
  final String role;
  final int attempt;
  final List<String> errors;
}

/// A role run ends.
final class RoleFinished extends EngineMessage {
  const RoleFinished({
    required this.role,
    required this.outcome,
    this.provider,
    this.model,
    this.source,
    this.skipped = const [],
    this.output,
    this.attempts = 0,
    this.inputTokens = 0,
    this.outputTokens = 0,
    this.costUsd,
    this.error,
  });
  final String role;

  /// `done` or `failed`.
  final String outcome;

  /// The model used; absent when no model could be resolved.
  final String? provider, model, source;
  final List<String> skipped;

  /// For `done`: the answer, valid against the role's schema (any JSON value).
  final Object? output;
  final int attempts, inputTokens, outputTokens;

  /// What the run cost in USD; `null` when the model's price is unknown.
  final double? costUsd;
  final String? error;
}

/// A command without a list reply succeeded.
final class OkMessage extends EngineMessage {
  const OkMessage(
    this.req, {
    this.run,
    this.from,
    this.removed = const [],
    this.pin,
    this.stopping,
    this.mode,
    this.host,
    this.queued = false,
  });
  @override
  final String? req;

  /// The stage run id, in the reply to `run_stage`.
  final String? run;

  /// The previous value, in the reply to `set_role` and `set_route`.
  final String? from;

  /// The folders `remove_hirfa` deleted.
  final List<String> removed;

  /// The pin `pin_hirfa` wrote.
  final HirfaPin? pin;

  /// In the reply to `run_stop`: whether the run was running.
  final bool? stopping;

  /// In the reply to `run_start` and `run_resume` of a waves run: its mode and the process hosting it.
  final String? mode;
  final RunHost? host;

  /// A command for a waves run is in its host's inbox; the host's answer arrives as a live message.
  final bool queued;
}

/// A command failed; the engine keeps running.
final class ErrorMessage extends EngineMessage {
  const ErrorMessage({this.req, this.code = 'failed', required this.message});
  @override
  final String? req;

  /// `busy`, `bad_json`, `unknown_command`, `warning`, `startup` or `failed`.
  final String code;
  final String message;
}

/// A message type this app doesn't know yet (such as the reply to `sound`); its `req` still
/// answers the request that sent it.
final class UnknownMessage extends EngineMessage {
  const UnknownMessage(this.type, this.raw);
  final String type;
  final Map<String, dynamic> raw;

  @override
  String? get req => raw['req'] is String ? raw['req'] as String : null;
}

/// How to answer an approval.
enum ApprovalDecision { once, always, deny }

/// A command to the engine.
final class EngineCommand {
  const EngineCommand(this.cmd, [this.fields = const {}]);

  /// Start a request (queued if busy), with files on disk ([paths]) and content without a file
  /// ([blobs]: name → bytes, such as a pasted image). The engine copies files from outside the
  /// project into it and lists them for the agent.
  factory EngineCommand.send(String text, {List<String> paths = const [], Map<String, List<int>> blobs = const {}}) =>
      EngineCommand('send', {
        'text': text,
        if (paths.isNotEmpty || blobs.isNotEmpty) 'attachments': _attachments(paths, blobs),
      });

  /// Start intake (Istilam) for a new request, with its files ([paths], [blobs], as in [send]) and
  /// [preferences] → `stage_*` messages for the intake stage, then `task`; `source_gate` when a
  /// page needs a model and the project asks first.
  factory EngineCommand.submitTask(
    String text, {
    List<String> paths = const [],
    Map<String, List<int>> blobs = const {},
    TaskPreferences? preferences,
  }) => EngineCommand('submit_task', {
    'text': text,
    if (paths.isNotEmpty || blobs.isNotEmpty) 'attachments': _attachments(paths, blobs),
    if (preferences != null) 'preferences': preferences.toJson(),
  });

  /// Ask for the requests → `tasks`.
  factory EngineCommand.listTasks() => const EngineCommand('list_tasks');

  /// Ask for one request in full → `task`.
  factory EngineCommand.getTask(String id) => EngineCommand('get_task', {'id': id});

  /// Ask for the sources, of one [request] or all → `sources`.
  factory EngineCommand.listSources({String? request}) => EngineCommand('list_sources', {'request': ?request});

  /// Read a source's extracted text, [pages] (`"4-6"`) or all of it, up to [maxChars] → `source_text`.
  factory EngineCommand.readSource(String id, {String? pages, int? maxChars}) =>
      EngineCommand('read_source', {'id': id, 'pages': ?pages, 'max_chars': ?maxChars});

  /// Search the sources' text, or one source's ([id]) → `source_hits`.
  factory EngineCommand.searchSources(String query, {String? id, int? limit}) =>
      EngineCommand('search_sources', {'query': query, 'id': ?id, 'limit': ?limit});

  /// Approve gate G0: read [pages] of a source with a model → `source_updated`, then `ok`; `error`
  /// with code `not_allowed` when the project never sends sources to the cloud.
  factory EngineCommand.approveSourceRead(String id, {String? pages}) =>
      EngineCommand('approve_source_read', {'id': id, if (pages != null && pages.isNotEmpty) 'pages': pages});

  /// Run the planner (Al-Mukhattit) on a request intake made ready, in [mode] (`auto`, `lamha`,
  /// `mujaz`, `mufassal`, `shamil`; default the request's) → `ok` with `run`, then `stage_*`
  /// messages for `plan` and `plan_questions`, or `plan` and `plan_gate`.
  factory EngineCommand.planRequest(String request, {String? mode, String? clarification, String? feedback}) =>
      EngineCommand('plan_request', {
        'request': request,
        'mode': ?mode,
        'clarification': ?clarification,
        if (feedback != null && feedback.trim().isNotEmpty) 'feedback': feedback.trim(),
      });

  /// Answer the planner's questions for [request] ([answers] by question id); [skip] lists the
  /// skipped ones, or with [skipAll] every one → then plans like [EngineCommand.planRequest].
  factory EngineCommand.answerPlanQuestions(
    String request, {
    Map<String, String> answers = const {},
    List<String> skip = const [],
    bool skipAll = false,
  }) => EngineCommand('answer_plan_questions', {
    'request': request,
    if (answers.isNotEmpty) 'answers': answers,
    if (skipAll) 'skip': true else if (skip.isNotEmpty) 'skip': skip,
  });

  /// Ask for revision [rev] of the plan (default the live one) → `plan`.
  factory EngineCommand.getPlan({int? rev, String? format}) =>
      EngineCommand('get_plan', {'rev': ?rev, 'format': ?format});

  /// Validate revision [rev] → `plan_validation`.
  factory EngineCommand.validatePlan({int? rev}) => EngineCommand('validate_plan', {'rev': ?rev});

  /// Ask for every revision → `plan_revisions`.
  factory EngineCommand.listPlanRevisions() => const EngineCommand('list_plan_revisions');

  /// What changes between two revisions → `plan_diff`.
  factory EngineCommand.diffPlan(int from, int to) => EngineCommand('diff_plan', {'from': from, 'to': to});

  /// Apply [patch] to the live revision → `plan_edited`; `error` with code `conflict` or `failed`.
  factory EngineCommand.editPlan(PlanPatch patch, {String? by}) =>
      EngineCommand('edit_plan', {'patch': patch.toJson(), 'by': ?by});

  /// Ask the planner for a patch doing [instruction], about [nodes] (codes; empty for the whole
  /// plan) → `ok`, then `plan_proposal`.
  factory EngineCommand.proposePlanEdit(String instruction, {List<String> nodes = const []}) =>
      EngineCommand('propose_plan_edit', {'instruction': instruction, if (nodes.isNotEmpty) 'nodes': nodes});

  /// Ask for the proposals, of one [status] or all → `plan_proposals`.
  factory EngineCommand.listPlanProposals({String? status}) =>
      EngineCommand('list_plan_proposals', {'status': ?status});

  /// Apply proposal [id] → `plan_edited`; `error` with code `conflict` when it no longer fits.
  factory EngineCommand.acceptPlanProposal(String id) => EngineCommand('accept_plan_proposal', {'id': id});

  /// Turn proposal [id] down, with an optional [comment] → `ok`.
  factory EngineCommand.rejectPlanProposal(String id, {String? comment}) => EngineCommand('reject_plan_proposal', {
    'id': id,
    if (comment != null && comment.trim().isNotEmpty) 'comment': comment.trim(),
  });

  /// Ask for gate G1 of [request] (default the live plan's) → `plan_gate`.
  factory EngineCommand.getPlanGate({String? request}) => EngineCommand('get_plan_gate', {'request': ?request});

  /// Decide gate G1: [decision] `approve`, `approve_with_edits` (with [patch]), `send_back` (with
  /// [comment]) or `cancel` → `plan_gate`; `error` with code `not_allowed` when the submitter is an
  /// agent deciding on its own request.
  factory EngineCommand.decidePlanGate(
    String decision, {
    String? request,
    String? comment,
    PlanPatch? patch,
    bool? replan,
  }) => EngineCommand('decide_plan_gate', {
    'decision': decision,
    'request': ?request,
    if (comment != null && comment.trim().isNotEmpty) 'comment': comment.trim(),
    if (patch != null) 'patch': patch.toJson(),
    'replan': ?replan,
  });

  /// Ask for the planning modes → `planning_modes`.
  factory EngineCommand.listPlanningModes() => const EngineCommand('list_planning_modes');

  /// Run the assigner (Al-Muwazzi) on the live plan, which G1 approved → `ok` with `run`, then
  /// `stage_*` messages for `assign`, then `assignment` and `assign_gate`. [review]: the `muwazzi`
  /// model reviews the scores; [dryRun]: nothing is saved and no model is called.
  factory EngineCommand.assignPlan({bool? review, bool? dryRun, bool? replan}) =>
      EngineCommand('assign_plan', {'review': ?review, 'dry_run': ?dryRun, 'replan': ?replan});

  /// Ask for assignment revision [rev] (default the current one) → `assignment`; with [brick] →
  /// `brick_assignment`.
  factory EngineCommand.getAssignment({int? rev, String? format, String? brick}) =>
      EngineCommand('get_assignment', {'rev': ?rev, 'format': ?format, 'brick': ?brick});

  /// Ask for every assignment revision → `assign_revisions`.
  factory EngineCommand.listAssignRevisions() => const EngineCommand('list_assign_revisions');

  /// What changes between two assignment revisions → `assign_diff`.
  factory EngineCommand.diffAssignment(int from, int to) => EngineCommand('diff_assignment', {'from': from, 'to': to});

  /// Pin [brick] to [binding] (`route:<name>`, `provider:model` or `human`) → `assign_edited`;
  /// `error` with code `not_allowed` outside the pool, `conflict` when [baseRev] isn't current.
  factory EngineCommand.pinAssignModel(String brick, String binding, {int? baseRev}) =>
      EngineCommand('pin_assign_model', {'brick': brick, 'binding': binding, 'base_rev': ?baseRev});

  /// Remove [brick]'s pin and assign it again by the rules → `assign_edited`.
  factory EngineCommand.unpinAssignModel(String brick, {int? baseRev}) =>
      EngineCommand('unpin_assign_model', {'brick': brick, 'base_rev': ?baseRev});

  /// Assign [brick] again (its pin stays) → `assign_edited`.
  factory EngineCommand.reassignBrick(String brick, {bool? review, int? baseRev}) =>
      EngineCommand('reassign_brick', {'brick': brick, 'review': ?review, 'base_rev': ?baseRev});

  /// Apply budget option [option] (`O1`) → `assign_edited`.
  factory EngineCommand.chooseAssignOption(String option, {int? baseRev}) =>
      EngineCommand('choose_assign_option', {'option': option, 'base_rev': ?baseRev});

  /// Ask which bricks are stale against the live plan → `assign_stale`.
  factory EngineCommand.listAssignStale() => const EngineCommand('list_assign_stale');

  /// Ask for gate G2 → `assign_gate`.
  factory EngineCommand.getAssignGate() => const EngineCommand('get_assign_gate');

  /// Decide gate G2: [decision] `approve`, `approve_with_edits` (with [edits]), `send_back` (with
  /// [comment]) or `cancel` → `assign_gate`; `error` with code `not_allowed` when the submitter is
  /// an agent deciding on its own request.
  factory EngineCommand.decideAssignGate(String decision, {String? comment, AssignGateEdits? edits, bool? replan}) =>
      EngineCommand('decide_assign_gate', {
        'decision': decision,
        if (comment != null && comment.trim().isNotEmpty) 'comment': comment.trim(),
        if (edits != null) 'edits': edits.toJson(),
        'replan': ?replan,
      });

  /// Detect what is installed (nothing is changed) → `env_detection` (also while busy).
  factory EngineCommand.envDetect() => const EngineCommand('env_detect');

  /// Detect and plan the environment → `env_plan`, then `env_gate`; [dryRun]: nothing saved, no
  /// gate. `error` (`failed`) when G2 hasn't approved MIMAR+.
  factory EngineCommand.envPlan({bool? dryRun}) => EngineCommand('env_plan', {'dry_run': ?dryRun});

  /// Ask for environment plan [id] (default the current one) with each step's journal state → `env_plan`.
  factory EngineCommand.getEnvPlan({int? id}) => EngineCommand('get_env_plan', {'id': ?id});

  /// Ask for gate G3 → `env_gate`.
  factory EngineCommand.getEnvGate() => const EngineCommand('get_env_gate');

  /// Decide gate G3: [decision] `approve`, `approve_with_edits` (with [edits]: steps left out),
  /// `send_back` (with [comment]) or `cancel` → `env_gate`; `error` with code `not_allowed` while the
  /// plan is blocked or when an agent decides on its own request, `conflict` when [plan] isn't current.
  factory EngineCommand.decideEnvGate(String decision, {String? comment, EnvGateEdits? edits, int? plan}) =>
      EngineCommand('decide_env_gate', {
        'decision': decision,
        if (comment != null && comment.trim().isNotEmpty) 'comment': comment.trim(),
        if (edits != null) 'edits': edits.toJson(),
        'plan': ?plan,
      });

  /// Run the stage `init` → `ok` with `run`, then `stage_*`, `env_step` for each step, `env_applied`
  /// (and `readiness` once done). [diagnose]: ask the `muassis` role about a failure (default on).
  factory EngineCommand.envApply({bool? diagnose}) => EngineCommand('env_apply', {'diagnose': ?diagnose});

  /// Asks a running apply to stop after the step it is on → `ok` with `stopping`.
  factory EngineCommand.envStop() => const EngineCommand('env_stop');

  /// Set [step] back to `pending` and apply again from there (same messages as `env_apply`).
  factory EngineCommand.retryEnvStep(String step, {bool? diagnose}) =>
      EngineCommand('retry_env_step', {'step': step, 'diagnose': ?diagnose});

  /// Mark [step] `skipped` with [reason] → `env_plan`; `not_allowed` for a done step, `readiness` and `lock`.
  factory EngineCommand.skipEnvStep(String step, String reason) =>
      EngineCommand('skip_env_step', {'step': step, 'reason': reason.trim()});

  /// Ask for readiness report [n] (default the newest) → `readiness`.
  factory EngineCommand.getReadiness({int? n}) => EngineCommand('get_readiness', {'n': ?n});

  /// Ask for `env.toml`, `env.lock` and the container definition → `env_files`.
  factory EngineCommand.getEnv() => const EngineCommand('get_env');

  /// Set the project's isolation [tier] (`host`, `container`) → `ok` with `from`. Lowering below
  /// what MIMAR+ requires needs [confirm], else `not_allowed`: NASAQ never lowers it on its own.
  factory EngineCommand.setIsolation(String tier, {bool? confirm}) =>
      EngineCommand('set_isolation', {'tier': tier, 'confirm': ?confirm});

  /// Compare `env.lock` with what is found now → `env_drift`.
  factory EngineCommand.envDrift() => const EngineCommand('env_drift');

  /// Look at the project as it is now (Git, plan, bricks in flight, assignment, environment) →
  /// `reconcile`; read-only apart from the code map with [codemap] (also while busy).
  factory EngineCommand.reconcile({bool? codemap}) => EngineCommand('reconcile', {'codemap': ?codemap});

  /// Classify [text] by the rules without saving anything or calling a model → `classification`.
  factory EngineCommand.classifyTask(String text, {List<String> attachments = const []}) =>
      EngineCommand('classify_task', {'text': text, if (attachments.isNotEmpty) 'attachments': attachments});

  /// What [request] touches and its conflicts with bricks in flight → `impact`.
  factory EngineCommand.getImpact(String request) => EngineCommand('get_impact', {'request': request});

  /// Take [request] (or a new request from [text]) as far as policy lets it: intake, plan, assign,
  /// environment → `ok` with `run`, then the stages' messages, a `flow_step` after each and `flow`.
  /// [review]: the `muwazzi` score review (off in the flow by default).
  factory EngineCommand.runFlow({
    String? request,
    String? text,
    TaskPreferences? preferences,
    bool? review,
    bool? diagnose,
  }) => EngineCommand('run_flow', {
    'request': ?request,
    'text': ?text,
    if (preferences != null) 'preferences': preferences.toJson(),
    'review': ?review,
    'diagnose': ?diagnose,
  });

  /// Discover what the folder holds and propose its adoption → `ok`, then `adopt_proposal`; writes
  /// nothing in the repository. [refresh]: discover again even when a proposal exists.
  factory EngineCommand.adoptDiscover({bool? refresh}) => EngineCommand('adopt_discover', {'refresh': ?refresh});

  /// Ask for the adoption proposal → `adopt_proposal` (`proposal: null` when there is none).
  factory EngineCommand.getAdoptProposal() => const EngineCommand('get_adopt_proposal');

  /// Decide the adoption at G1: [decision] `approve`, `approve_with_edits` (with [nasaqMd], the
  /// draft as edited) or `cancel` → `ok`, then `adopted` after an approval; `error` with code
  /// `conflict` when the repository changed since discovery, `not_allowed` for an agent's own.
  factory EngineCommand.decideAdopt(String decision, {String? nasaqMd, String? comment, String? by}) =>
      EngineCommand('decide_adopt', {
        'decision': decision,
        'nasaq_md': ?nasaqMd,
        if (comment != null && comment.trim().isNotEmpty) 'comment': comment.trim(),
        'by': ?by,
      });

  /// The project's timeline, oldest first, of [kinds] (default all) → `timeline`.
  factory EngineCommand.timeline({List<String>? kinds, String? request, int? since, int? until}) =>
      EngineCommand('timeline', {'kinds': ?kinds, 'request': ?request, 'since': ?since, 'until': ?until});

  /// What was current at [at] (unix seconds) → `timeline_state`.
  factory EngineCommand.historyAt(int at) => EngineCommand('timeline_at', {'at': at});

  /// What changes between any two revisions of [kind] (`plan`, `assign`, `env`) → `revision_compare`.
  factory EngineCommand.compareRevisions(String kind, int from, int to) =>
      EngineCommand('compare_revisions', {'kind': kind, 'from': from, 'to': to});

  /// The plan's bricks by facet (state, pillar, risk, wave, route, model, role), of revision [rev]
  /// (default the live plan) → `plan_facets`.
  factory EngineCommand.planFacets({int? rev}) => EngineCommand('plan_facets', {'rev': ?rev});

  /// Stop the running request.
  factory EngineCommand.stop() => const EngineCommand('stop');

  /// Play the interaction sound [name] → a reply saying `played`, `off` or `unavailable`; it
  /// honours the `sound` setting and `NASAQ_SOUND=off`. An older engine answers `error`.
  factory EngineCommand.sound(String name) => EngineCommand('sound', {'name': name});

  /// Answer an approval; [feedback] only goes with [ApprovalDecision.deny].
  factory EngineCommand.approve(String id, ApprovalDecision decision, {String? feedback}) => EngineCommand('approve', {
    'id': id,
    'decision': decision.name,
    if (decision == ApprovalDecision.deny && feedback != null && feedback.trim().isNotEmpty)
      'feedback': feedback.trim(),
  });

  /// Change the permission mode.
  factory EngineCommand.setMode(String mode) => EngineCommand('set_mode', {'mode': mode});

  /// Switch model, keeping the conversation.
  factory EngineCommand.setModel(String model, {String? provider}) =>
      EngineCommand('set_model', {'model': model, 'provider': ?provider});

  /// Start a fresh conversation.
  factory EngineCommand.newConversation() => const EngineCommand('new_conversation');

  /// Ask for saved conversations.
  factory EngineCommand.listConversations() => const EngineCommand('list_conversations');

  /// Resume a saved conversation.
  factory EngineCommand.resume(String id) => EngineCommand('resume', {'id': id});

  /// Ask for connected providers.
  factory EngineCommand.listProviders() => const EngineCommand('list_providers');

  /// Ask for a provider's models.
  factory EngineCommand.listModels({String? provider}) => EngineCommand('list_models', {'provider': ?provider});

  /// Save a key in the OS keychain and check it.
  factory EngineCommand.addProvider(String key, {String? provider, String? model}) =>
      EngineCommand('add_provider', {'key': key, 'provider': ?provider, 'model': ?model});

  /// Ask for skills.
  factory EngineCommand.listSkills() => const EngineCommand('list_skills');

  /// Ask for the project's rule files.
  factory EngineCommand.listRules() => const EngineCommand('list_rules');

  /// Read one rule file (a `name` and `scope` from `rules`) → `rule`.
  factory EngineCommand.readRule(String name, {String scope = scopeProjectLayer}) =>
      EngineCommand('read_rule', {'name': name, 'scope': scope});

  /// Write a rule file; the engine checks permission rules first. With [create], the engine writes
  /// its starter instead of [text], or with [fromDefault] a copy of your default file.
  factory EngineCommand.writeRule(
    String name, {
    String scope = scopeProjectLayer,
    String text = '',
    bool create = false,
    bool fromDefault = false,
  }) => EngineCommand('write_rule', {
    'name': name,
    'scope': scope,
    if (create) 'create': true else 'text': text,
    if (create && fromDefault) 'from': 'default',
  });

  /// Delete a project's rule file, so the project inherits the default again.
  factory EngineCommand.deleteRule(String name, {String scope = scopeProjectLayer}) =>
      EngineCommand('delete_rule', {'name': name, 'scope': scope});

  /// Ask for the settings in both layers → `settings`.
  factory EngineCommand.getSettings() => const EngineCommand('get_settings');

  /// Change a setting in [scope] (`default` or `project`); a null [value] removes it, so a project
  /// inherits the default → `ok` with `from`.
  factory EngineCommand.setSetting(String key, {required String scope, required String? value}) =>
      EngineCommand('set_setting', {'key': key, 'scope': scope, 'value': value});

  /// Remove a provider and its keychain entry.
  factory EngineCommand.removeProvider(String name) => EngineCommand('remove_provider', {'name': name});

  /// Ask for the capabilities and what each would use now → `capabilities`.
  factory EngineCommand.listCapabilities() => const EngineCommand('list_capabilities');

  /// Ask for the connections the skills define → `connections`.
  factory EngineCommand.listConnections() => const EngineCommand('list_connections');

  /// Save a connection: plain values go to `config.json`, secrets to the OS keychain → `ok`.
  factory EngineCommand.addConnection(String id, Map<String, String> values) =>
      EngineCommand('add_connection', {'id': id, 'values': values});

  /// Remove a connection and its secrets → `ok`.
  factory EngineCommand.removeConnection(String id) => EngineCommand('remove_connection', {'id': id});

  /// Check a connection works (an MCP server: connect and list its tools) → `connection_tested`,
  /// sent when the test is done.
  factory EngineCommand.testConnection(String id) => EngineCommand('test_connection', {'id': id});

  /// Ask for every installed Hirfa, on or off → `hiraf`.
  factory EngineCommand.listHiraf() => const EngineCommand('list_hiraf');

  /// Read what [source] (a folder, a `.zip` or a Git URL) would install in [scope] → `hirfa_preview`.
  factory EngineCommand.inspectHirfa(String source, {required String scope}) =>
      EngineCommand('inspect_hirfa', {'source': source, 'scope': scope});

  /// Install [source] in [scope]; an installed version needs [replace] → `hirfa_installed`.
  factory EngineCommand.installHirfa(String source, {required String scope, bool replace = false}) =>
      EngineCommand('install_hirfa', {'source': source, 'scope': scope, 'replace': replace});

  /// Turn a Hirfa on or off for this project or (library scope) every project → `ok`.
  factory EngineCommand.setHirfaEnabled(String id, bool enabled, {required String scope}) =>
      EngineCommand('set_hirfa_enabled', {'id': id, 'enabled': enabled, 'scope': scope});

  /// Delete [version] of a Hirfa (every version when null) from [scope] → `ok` with `removed`.
  factory EngineCommand.removeHirfa(String id, {String? version, required String scope}) =>
      EngineCommand('remove_hirfa', {'id': id, 'version': ?version, 'scope': scope});

  /// Pin this project to [version] of a library Hirfa (the newest when null) → `ok` with `pin`.
  factory EngineCommand.pinHirfa(String id, {String? version}) =>
      EngineCommand('pin_hirfa', {'id': id, 'version': ?version});

  /// Remove this project's pin on a Hirfa → `ok`.
  factory EngineCommand.unpinHirfa(String id) => EngineCommand('unpin_hirfa', {'id': id});

  /// Ask for the getting-started checklist → `setup_status`, with details in [lang] (`en`, `ar`).
  factory EngineCommand.setupStatus({String? lang}) => EngineCommand('setup_status', {'lang': ?lang});

  /// Install the packages of Hirfa [id] (every enabled Hirfa when null), once per user →
  /// `hirfa_env_prepared` when done; it can take minutes.
  factory EngineCommand.prepareHirfaEnv({String? id}) => EngineCommand('prepare_hirfa_env', {'id': ?id});

  /// Check the project's pins → `hiraf_verified`.
  factory EngineCommand.verifyHiraf() => const EngineCommand('verify_hiraf');

  /// Import every server in an MCP config's JSON [text] into [scope] → `mcp_imported`.
  factory EngineCommand.importMcp(String text, {required String scope}) =>
      EngineCommand('import_mcp', {'text': text, 'scope': scope});

  /// List one project folder ([path] relative; empty for the project) → `dir`.
  factory EngineCommand.listDir(String path) => EngineCommand('list_dir', {'path': path});

  /// Preview one project file → `file`; [maxBytes] raises the text limit (up to 4 MB).
  factory EngineCommand.readFile(String path, {int? maxBytes}) =>
      EngineCommand('read_file', {'path': path, 'max_bytes': ?maxBytes});

  /// Open a project file or folder in the system's app, or with [reveal] show it in the file manager.
  factory EngineCommand.openPath(String path, {bool reveal = false}) =>
      EngineCommand('open_path', {'path': path, if (reveal) 'reveal': true});

  /// Push each new event (`event`) until [EngineCommand.unsubscribeEvents]; [after] replays from a seq.
  factory EngineCommand.subscribeEvents({int? after}) => EngineCommand('subscribe_events', {'after': ?after});

  /// Stop pushing events.
  factory EngineCommand.unsubscribeEvents() => const EngineCommand('unsubscribe_events');

  /// Ask for the pipeline stages → `stages`.
  factory EngineCommand.listStages() => const EngineCommand('list_stages');

  /// Run a stage (`dummy` for now) → `ok` with `run`, then `stage_*` messages.
  factory EngineCommand.runStage(String stage, {Map<String, Object?>? input}) =>
      EngineCommand('run_stage', {'stage': stage, 'input': ?input});

  /// Ask for the roles and the model each uses → `roles`.
  factory EngineCommand.listRoles() => const EngineCommand('list_roles');

  /// Ask for the routes → `routes`.
  factory EngineCommand.listRoutes() => const EngineCommand('list_routes');

  /// Choose a role's model ([binding]: `provider:model` or `route:<name>`; null goes back to the
  /// default) in [scope] (`project` or `global`) → `ok` with `from`.
  factory EngineCommand.setRole(String role, String? binding, {required String scope}) =>
      EngineCommand('set_role', {'role': role, 'binding': binding, 'scope': scope});

  /// Point a route at a model (`provider:model`; null unsets it) in [scope] → `ok` with `from`.
  factory EngineCommand.setRoute(String route, String? binding, {required String scope}) =>
      EngineCommand('set_route', {'route': route, 'binding': binding, 'scope': scope});

  /// How unset routes are filled (`quality`, `cost`, `local`, `off`; null removes the setting) → `ok`.
  factory EngineCommand.setRouteStrategy(String? strategy, {required String scope}) =>
      EngineCommand('set_route_strategy', {'strategy': strategy, 'scope': scope});

  /// Run a role on [input] → `ok`, then `role_*` messages. [model]: a binding for this run only.
  factory EngineCommand.runRole(String role, String input, {String? model}) =>
      EngineCommand('run_role', {'role': role, 'input': input, 'model': ?model});

  /// Ask for the canvas layout → `layout`.
  factory EngineCommand.getLayout() => const EngineCommand('get_layout');

  /// Save the canvas layout.
  factory EngineCommand.saveLayout(CanvasLayout layout) => EngineCommand('save_layout', {'layout': layout.toJson()});

  // ---- Execution (Al-Banna, Al-Mudaqqiq) ----

  /// Build [brick] in a run of its own (M8: one brick) → `ok` with `run`, then `run`,
  /// `brick_state`, `build_step`, `budget`, `check_result`, `verdict` and `brick_gate` as it goes;
  /// [dryRun] → `run_preflight` only, nothing written.
  factory EngineCommand.runStart(String brick, {bool dryRun = false, String? by}) =>
      EngineCommand('run_start', {'brick': brick, if (dryRun) 'dry_run': true, 'by': ?by});

  /// Ask for [run] (the newest when null) → `run` (`run: null` when there is none).
  factory EngineCommand.getRun({String? run}) => EngineCommand('get_run', {'run': ?run});

  /// The runs, newest first → `runs`.
  factory EngineCommand.listRuns() => const EngineCommand('list_runs');

  /// Stop [run] after the builder's current step → `ok` with `stopping`; the brick is `blocked`.
  factory EngineCommand.runStop({String? run}) => EngineCommand('run_stop', {'run': ?run});

  /// Ask for [brick]'s run, contract, assignment, checks, review and report → `brick_run`.
  factory EngineCommand.getBrickRun(String brick, {String? run}) =>
      EngineCommand('get_brick_run', {'brick': brick, 'run': ?run});

  /// Decide [brick]'s B-gate [gate] (`approve_before`, `review`, `approve_after`): `approve`,
  /// `send_back` (with a [comment]) or `cancel` → `brick_gate`; with [continueRun] false a
  /// send-back doesn't start the next attempt at once. [minutes] (1 to 600) is what the person says
  /// the review took; without it the engine measures it or takes the estimate.
  factory EngineCommand.decideBrickGate(
    String brick, {
    required String gate,
    required String decision,
    String? comment,
    String? by,
    String? run,
    bool? continueRun,
    int? minutes,
  }) => EngineCommand('decide_brick_gate', {
    'brick': brick,
    'gate': gate,
    'decision': decision,
    if (comment != null && comment.trim().isNotEmpty) 'comment': comment.trim(),
    'by': ?by,
    'run': ?run,
    'continue': ?continueRun,
    'minutes': ?minutes,
  });

  /// Send [brick] (in review or blocked) back to the builder with [note] → `ok`, then the next
  /// attempt's messages.
  factory EngineCommand.sendBackBrick(String brick, String note, {String? run, bool? continueRun}) =>
      EngineCommand('send_back_brick', {'brick': brick, 'note': note.trim(), 'run': ?run, 'continue': ?continueRun});

  /// Start a new attempt of a blocked brick (or one in rework), with an optional [note] → `ok`.
  factory EngineCommand.retryBrick(String brick, {String? note, String? run}) => EngineCommand('retry_brick', {
    'brick': brick,
    if (note != null && note.trim().isNotEmpty) 'note': note.trim(),
    'run': ?run,
  });

  /// Take [brick] out of the run for [reason] → `ok` and `brick_state` `skipped`.
  factory EngineCommand.skipBrick(String brick, String reason, {String? run}) =>
      EngineCommand('skip_brick', {'brick': brick, 'reason': reason.trim(), 'run': ?run});

  /// Answer the builder's approval step [id] (autonomy 2) → `ok`.
  factory EngineCommand.approveBuildStep({
    required String run,
    required String brick,
    required String id,
    required ApprovalDecision decision,
    String? feedback,
  }) => EngineCommand('approve_build_step', {
    'run': run,
    'brick': brick,
    'id': id,
    'decision': decision.name,
    if (feedback != null && feedback.trim().isNotEmpty) 'feedback': feedback.trim(),
  });

  /// Ask for [brick]'s evidence pack, with the patch when [diff] → `evidence`.
  factory EngineCommand.getEvidence(String brick, {bool diff = false}) =>
      EngineCommand('get_evidence', {'brick': brick, if (diff) 'diff': true});

  /// The bricks waiting for a person → `review_queue`.
  factory EngineCommand.listReviewQueue() => const EngineCommand('list_review_queue');

  // ---- Waves (Al-Munassiq) ----

  /// Start a waves run of the whole live plan ([plan]) or of [bricks] (two or more), with up to
  /// [maxParallel] builders at once → `ok` with `run`, `mode` and `host`, then `run_attached` and
  /// the run's live messages; [dryRun] → `run_preflight` with the waves, budget and review capacity.
  factory EngineCommand.runStartWaves({
    bool plan = false,
    List<String>? bricks,
    int? maxParallel,
    bool dryRun = false,
    String? by,
  }) => EngineCommand('run_start', {
    if (plan) 'plan': true,
    if (!plan && bricks != null) 'bricks': bricks,
    'max_parallel': ?maxParallel,
    if (dryRun) 'dry_run': true,
    'by': ?by,
  });

  /// No new brick of [run] starts; bricks in flight finish their pulse → `ok`, then `run`
  /// (`change: "paused"`).
  factory EngineCommand.runPause({String? run, String? note, String? by}) => EngineCommand('run_pause', {
    'run': ?run,
    if (note != null && note.trim().isNotEmpty) 'note': note.trim(),
    'by': ?by,
  });

  /// A paused or stopped [run] continues, or gets a host → `ok` with `host`, then `run`
  /// (`change: "resumed"`). A 100 % budget pause needs [EngineCommand.decideRunBudget].
  factory EngineCommand.runResume({String? run, String? by}) => EngineCommand('run_resume', {'run': ?run, 'by': ?by});

  /// A person's decision at a budget pause: [option] `raise_cap` (with [capUsd]), `cheap_only` or
  /// `stop` → `ok`, `run_budget`, then `run`.
  factory EngineCommand.decideRunBudget(String option, {String? run, double? capUsd, String? by}) =>
      EngineCommand('decide_run_budget', {'run': ?run, 'option': option, 'cap_usd': ?capUsd, 'by': ?by});

  /// See [run] live (the newest unfinished waves run when null), replaying the messages after
  /// [after] → `run_attached`, then its live messages.
  factory EngineCommand.attachRun({String? run, int? after}) =>
      EngineCommand('attach_run', {'run': ?run, 'after': ?after});

  /// Stop seeing [run] live (every attached run when null); the run goes on → `ok`.
  factory EngineCommand.detachRun({String? run}) => EngineCommand('detach_run', {'run': ?run});

  /// Ask for [run]'s journal records after [after] → `run_journal`.
  factory EngineCommand.getRunJournal({String? run, int? after, int? limit}) =>
      EngineCommand('get_run_journal', {'run': ?run, 'after': ?after, 'limit': ?limit});

  /// Ask for [run]'s branches and merges, for a Git graph → `run_graph`.
  factory EngineCommand.getRunGraph({String? run}) => EngineCommand('get_run_graph', {'run': ?run});

  // ---- Delivery, review at scale and Reflection (M10) ----

  /// Ask for [run]'s G4 (the newest run when null) → `delivery`.
  factory EngineCommand.getDelivery({String? run}) => EngineCommand('get_delivery', {'run': ?run});

  /// A person's decision at G4: [decision] `pr` (with an optional [title] and [draft]), `merge` or
  /// `hold` → `ok`, then `delivery` messages until it is delivered, conflicts or fails.
  factory EngineCommand.decideDelivery(
    String decision, {
    String? run,
    String? title,
    bool? draft,
    String? comment,
    String? by,
  }) => EngineCommand('decide_delivery', {
    'run': ?run,
    'decision': decision,
    if (title != null && title.trim().isNotEmpty) 'title': title.trim(),
    if (decision == 'pr') 'draft': ?draft,
    if (comment != null && comment.trim().isNotEmpty) 'comment': comment.trim(),
    'by': ?by,
  });

  /// Ask for [run]'s metrics and `report.md` → `run_report`.
  factory EngineCommand.getRunReport({String? run}) => EngineCommand('get_run_report', {'run': ?run});

  /// Open [brick]'s review: its gate, contract, evidence, diff and today's capacity → `review`. The
  /// engine records when this gate's review was first opened, to measure its minutes.
  factory EngineCommand.getReview(String brick, {String? run}) =>
      EngineCommand('get_review', {'brick': brick, 'run': ?run});

  /// The B-gate decisions of [day] (`YYYY-MM-DD`, UTC; every day when null), newest first → `reviews`.
  factory EngineCommand.listReviews({String? day, int? limit}) =>
      EngineCommand('list_reviews', {'day': ?day, 'limit': ?limit});

  /// Ask for events after [after].
  factory EngineCommand.events({int after = 0, int limit = 200}) =>
      EngineCommand('events', {'after': after, 'limit': limit});

  /// Save and exit.
  factory EngineCommand.shutdown() => const EngineCommand('shutdown');

  final String cmd;
  final Map<String, Object?> fields;

  /// The JSON line for this command, with [req] if given.
  String encode({String? req}) => jsonEncode({'cmd': cmd, ...fields, 'req': ?req});
}
