// Typed messages and commands of the engine protocol v1 (docs/plan/engine-protocol.md).
//
// One JSON object per line. Messages from the engine have "type"; commands to it have "cmd".
// Unknown fields are ignored; unknown message types become [UnknownMessage].

import 'dart:convert';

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
      'ok' => OkMessage(_optStr(j, 'req')),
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

/// Reply to `list_skills`.
/// One of the project's rule files: `instructions` (NASAQ.md, AGENTS.md, CLAUDE.md, read by the
/// agent), `policy` (permission rules) or `project` (the project file).
final class RuleFile {
  const RuleFile({
    required this.kind,
    required this.name,
    required this.path,
    required this.exists,
    this.truncated = false,
  });
  factory RuleFile.fromJson(Map<String, dynamic> j) => RuleFile(
    kind: _str(j, 'kind'),
    name: _str(j, 'name'),
    path: _str(j, 'path'),
    exists: _bool(j, 'exists'),
    truncated: _bool(j, 'truncated'),
  );
  final String kind, name, path;
  final bool exists;

  /// Longer than the agent reads.
  final bool truncated;
}

/// The project's rule files.
final class RulesMessage extends EngineMessage {
  const RulesMessage({this.req, required this.items});
  @override
  final String? req;
  final List<RuleFile> items;
}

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
}

/// Reply to `events`.
final class EventsMessage extends EngineMessage {
  const EventsMessage({this.req, required this.items});
  @override
  final String? req;
  final List<EventRecord> items;
}

/// A command without a list reply succeeded.
final class OkMessage extends EngineMessage {
  const OkMessage(this.req);
  @override
  final String? req;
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

/// A message type this app doesn't know yet.
final class UnknownMessage extends EngineMessage {
  const UnknownMessage(this.type, this.raw);
  final String type;
  final Map<String, dynamic> raw;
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
        if (paths.isNotEmpty || blobs.isNotEmpty)
          'attachments': [
            for (final p in paths) {'path': p},
            for (final e in blobs.entries) {'name': e.key, 'data': base64Encode(e.value)},
          ],
      });

  /// Stop the running request.
  factory EngineCommand.stop() => const EngineCommand('stop');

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

  /// Check permission rules (TOML) before saving them; `ok` or an `error`.
  factory EngineCommand.checkPolicy(String text) => EngineCommand('check_policy', {'text': text});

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
