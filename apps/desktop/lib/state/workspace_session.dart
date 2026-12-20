import 'dart:async';

import 'package:flutter/foundation.dart';

import '../engine/engine_link.dart';
import '../engine/protocol.dart';
import 'chat_items.dart';

/// Where the engine process is.
enum EngineStatus { starting, running, exited }

/// What the top-bar dot shows.
enum WorkState { idle, working, needsYou, failed }

/// The permission modes Shift+Tab cycles through; bypass is only chosen explicitly.
const cycleModes = ['ask', 'auto', 'plan'];

/// The mode after [mode] for Shift+Tab: ask → auto → plan → ask; bypass goes back to ask.
String nextMode(String mode) {
  final i = cycleModes.indexOf(mode);
  return cycleModes[(i + 1) % cycleModes.length];
}

/// One open project: its engine, conversation and lists. Messages go through [apply].
class WorkspaceSession extends ChangeNotifier {
  WorkspaceSession({required this.projectName, required this.projectPath, required this._connect});

  final String projectName, projectPath;
  final EngineConnector _connect;

  EngineLink? _link;
  StreamSubscription<EngineMessage>? _sub;
  bool _disposed = false;

  EngineStatus status = EngineStatus.starting;
  EngineExit? exit;
  ReadyMessage? ready;
  bool connected = false;

  /// After a key was added during onboarding: the model step is showing.
  bool _choosingModel = false;
  bool get choosingModel => _choosingModel;
  set choosingModel(bool v) {
    _choosingModel = v;
    _notify();
  }

  /// Whether the onboarding screen replaces the chat.
  bool get needsOnboarding => !connected || _choosingModel;

  /// Leaves onboarding after the model step.
  void finishOnboarding() {
    _choosingModel = false;
    connected = true;
    refreshConversations();
    _notify();
  }

  String? provider, model, conversation;
  String mode = 'ask';
  List<String> modes = const ['plan', 'ask', 'auto', 'bypass'];
  bool busy = false;

  final items = <ChatItem>[];

  /// Messages sent while busy, waiting for their `request_started`.
  final queued = <String>[];
  int inputTokens = 0, outputTokens = 0;
  DateTime? requestStartedAt;

  /// What the running request is doing now, e.g. "shell_run cargo test".
  String? activity;
  String? lastOutcome;
  TodosItem? _todos;

  List<ConversationInfo> conversations = const [];
  List<ProviderInfo> providers = const [];
  List<String> models = const [];
  String? modelsProvider;
  List<SkillInfo>? skills;
  List<RuleFile>? rules;
  final events = <EventRecord>[];
  int _lastSeq = 0;
  bool _eventsInFlight = false;

  /// The tool step shown in the inspector.
  ToolItem? selectedTool;

  final _notices = StreamController<String>.broadcast();

  /// Errors to show as toasts.
  Stream<String> get notices => _notices.stream;

  /// The approval the engine is waiting for, if any.
  ApprovalItem? get pendingApproval {
    for (final i in items.reversed) {
      if (i is ApprovalItem && i.pending) return i;
    }
    return null;
  }

  WorkState get workState {
    if (pendingApproval != null) return WorkState.needsYou;
    if (busy) return WorkState.working;
    if (status == EngineStatus.exited) return WorkState.failed;
    if (lastOutcome != null && lastOutcome != 'completed' && lastOutcome != 'stopped') return WorkState.failed;
    return WorkState.idle;
  }

  /// Starts (or restarts) the engine.
  Future<void> start() async {
    await _detach();
    status = EngineStatus.starting;
    exit = null;
    _notify();
    try {
      final link = await _connect();
      if (_disposed) {
        await link.close();
        return;
      }
      _link = link;
      _sub = link.messages.listen(_onMessage);
      link.exited.then((e) {
        if (_link != link || _disposed) return;
        status = EngineStatus.exited;
        exit = e;
        busy = false;
        _notify();
      });
    } on EngineStartFailure catch (e) {
      status = EngineStatus.exited;
      exit = e.exit;
      _notify();
    }
  }

  Future<void> _detach() async {
    await _sub?.cancel();
    _sub = null;
    final l = _link;
    _link = null;
    await l?.close();
  }

  void _onMessage(EngineMessage m) {
    final wasConversation = conversation;
    apply(m);
    switch (m) {
      case ReadyMessage():
        refreshConversations();
        if (items.isNotEmpty && wasConversation != null) _link?.send(EngineCommand.resume(wasConversation));
      case RequestFinished():
        refreshConversations();
        pollEvents();
      default:
    }
  }

  /// Folds one engine message into the state. Pure apart from [notifyListeners].
  void apply(EngineMessage m) {
    switch (m) {
      case ReadyMessage():
        ready = m;
        status = EngineStatus.running;
        if (m.protocol != protocolVersion) {
          items.add(NoticeItem('The engine speaks protocol ${m.protocol}; this app speaks $protocolVersion.'));
        }
        connected = m.connected;
        provider = m.provider;
        model = m.model;
        mode = m.mode;
        modes = m.modes;
        conversation = m.conversation;
        busy = false;
      case StateMessage():
        provider = m.provider;
        model = m.model;
        mode = m.mode;
        conversation = m.conversation;
        busy = m.busy;
        if (m.connected != null) {
          connected = m.connected!;
        } else if (m.model != null && m.model!.isNotEmpty) {
          connected = true;
        }
      case RequestStarted():
        // The engine runs requests in the order they were sent; its text may carry an
        // `<attachments>` block that the queued copy doesn't.
        if (queued.isNotEmpty) queued.removeAt(0);
        items.add(UserItem(m.text));
        conversation = m.conversation.isEmpty ? conversation : m.conversation;
        busy = true;
        lastOutcome = null;
        activity = null;
        _todos = null;
        requestStartedAt = DateTime.now();
      case TextMessage():
        final last = items.isEmpty ? null : items.last;
        if (last is AnswerItem) {
          last.buffer.write(m.text);
        } else {
          items.add(AnswerItem(m.text));
        }
      case ToolStart():
        items.add(ToolItem(id: m.id, tool: m.tool, subject: m.subject));
        activity = m.subject.isEmpty ? m.tool : '${m.tool} ${m.subject}';
      case ToolEnd():
        final t = _tool(m.id);
        if (t == null) {
          items.add(ToolItem(id: m.id, tool: m.tool, subject: '', ok: m.ok, output: m.output));
        } else {
          t.ok = m.ok;
          t.output = m.output;
        }
        activity = null;
      case TodosMessage():
        final t = _todos;
        if (t != null && items.contains(t)) {
          t.todos = m.todos;
        } else {
          items.add(_todos = TodosItem(m.todos));
        }
      case UsageMessage():
        inputTokens = m.inputTokens;
        outputTokens = m.outputTokens;
      case RetryMessage():
        items.add(RetryItem(attempt: m.attempt, waitSecs: m.waitSecs, error: m.error));
      case ApprovalMessage():
        items.add(ApprovalItem(id: m.id, tool: m.tool, subject: m.subject, reason: m.reason));
      case RequestFinished():
        items.add(FooterItem(m));
        busy = false;
        lastOutcome = m.outcome;
        activity = null;
        requestStartedAt = null;
        for (final i in items) {
          if (i is ToolItem && i.running) i.ok = false;
        }
      case ConversationsMessage():
        conversations = m.items;
      case HistoryMessage():
        items.clear();
        _todos = null;
        selectedTool = null;
        conversation = m.conversation;
        for (final h in m.messages) {
          if (h.role == 'user') {
            items.add(UserItem(h.text));
            continue;
          }
          var n = 0;
          for (final t in h.tools) {
            items.add(ToolItem(id: 'h${items.length}-${n++}', tool: t.tool, subject: t.subject, ok: t.ok));
          }
          if (h.text.isNotEmpty) items.add(AnswerItem(h.text));
        }
      case ProvidersMessage():
        providers = m.items;
      case ModelsMessage():
        models = m.items;
        modelsProvider = m.provider;
      case SkillsMessage():
        skills = m.items;
      case RulesMessage():
        rules = m.items;
      case EventsMessage():
        for (final e in m.items) {
          if (e.seq > _lastSeq) {
            events.add(e);
            _lastSeq = e.seq;
          }
        }
      case ErrorMessage(req: null, :final message):
        items.add(NoticeItem(message));
      case ErrorMessage() || OkMessage() || UnknownMessage():
        break;
    }
    _notify();
  }

  ToolItem? _tool(String id) {
    for (final i in items.reversed) {
      if (i is ToolItem && i.id == id) return i;
    }
    return null;
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  // ---- Actions ----

  /// Sends a request; it is queued by the engine while another one runs.
  /// Sends a request with optional attachments (see [EngineCommand.send]).
  void sendText(String text, {List<String> paths = const [], Map<String, List<int>> blobs = const {}}) {
    final t = text.trim();
    if ((t.isEmpty && paths.isEmpty && blobs.isEmpty) || _link == null) return;
    if (busy) queued.add(t);
    _link!.send(EngineCommand.send(t, paths: paths, blobs: blobs));
    _notify();
  }

  void stop() {
    if (busy) _link?.send(EngineCommand.stop());
  }

  void answer(ApprovalItem item, ApprovalDecision decision, {String? feedback}) {
    if (!item.pending) return;
    item.decision = decision;
    item.feedback = feedback;
    _link?.send(EngineCommand.approve(item.id, decision, feedback: feedback));
    _notify();
  }

  /// Sends [c] and waits for its reply; an error is returned and, with [toast], shown as a toast.
  Future<String?> _command(EngineCommand c, {bool toast = true}) async {
    final link = _link;
    if (link == null) return 'The engine is not running.';
    final reply = await link.request(c);
    if (reply is ErrorMessage) {
      if (toast) _notices.add(reply.message);
      return reply.message;
    }
    return null;
  }

  Future<String?> setMode(String m) => _command(EngineCommand.setMode(m));

  Future<String?> setModel(String m, {String? provider}) => _command(EngineCommand.setModel(m, provider: provider));

  void cycleMode() => setMode(nextMode(mode));

  void newConversation() {
    if (_link == null) return;
    items.clear();
    queued.clear();
    _todos = null;
    selectedTool = null;
    inputTokens = outputTokens = 0;
    lastOutcome = null;
    _link!.send(EngineCommand.newConversation());
    _notify();
  }

  void resume(String id) {
    inputTokens = outputTokens = 0;
    _link?.send(EngineCommand.resume(id));
  }

  void refreshConversations() => _link?.send(EngineCommand.listConversations());
  void refreshProviders() => _link?.send(EngineCommand.listProviders());
  void refreshSkills() => _link?.send(EngineCommand.listSkills());

  void refreshRules() => _link?.send(EngineCommand.listRules());

  /// Checks permission rules; completes with the problem, or null when they're valid.
  Future<String?> checkPolicy(String text) => _command(EngineCommand.checkPolicy(text), toast: false);

  /// Fetches a provider's models; completes with an error message or null.
  Future<String?> refreshModels({String? provider}) => _command(EngineCommand.listModels(provider: provider));

  /// Saves an API key; completes with an error message or null.
  Future<String?> addProvider(String key, {String? provider}) async {
    final err = await _command(EngineCommand.addProvider(key.trim(), provider: provider), toast: false);
    if (err == null) {
      connected = true;
      refreshProviders();
      _notify();
    }
    return err;
  }

  /// Fetches events newer than the last one seen.
  Future<void> pollEvents() async {
    final link = _link;
    if (link == null || _eventsInFlight) return;
    _eventsInFlight = true;
    try {
      await link.request(EngineCommand.events(after: _lastSeq), timeout: const Duration(seconds: 10));
    } finally {
      _eventsInFlight = false;
    }
  }

  void select(ToolItem? t) {
    selectedTool = t;
    _notify();
  }

  @override
  void dispose() {
    _disposed = true;
    _detach();
    _notices.close();
    super.dispose();
  }
}
