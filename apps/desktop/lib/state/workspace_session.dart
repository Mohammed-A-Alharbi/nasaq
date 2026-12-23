import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';

import '../engine/engine_link.dart';
import '../engine/protocol.dart';
import 'chat_items.dart';
import 'intake_model.dart';
import 'assign_model.dart';
import 'env_model.dart';
import 'execution_model.dart';
import 'existing_model.dart';
import 'history_model.dart';
import 'notifications_model.dart';
import 'plan_model.dart';
import 'setup_model.dart';
import 'sounds.dart';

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

/// Whether [key] is a capability setting: `cloud`, `pin.<capability>` or `model.<ability>`.
bool isCapabilitySetting(String key) => key == 'cloud' || key.startsWith('pin.') || key.startsWith('model.');

/// What a stage node shows.
enum StageStatus { idle, running, done, needsInput, sendBack, failed }

/// The status a `stage_finished` outcome stands for.
StageStatus stageStatusOf(String outcome) => switch (outcome) {
  'done' => StageStatus.done,
  'needs_input' => StageStatus.needsInput,
  'send_back' => StageStatus.sendBack,
  _ => StageStatus.failed,
};

/// The latest run of one stage, folded from `stage_started`, `stage_progress` and `stage_finished`.
class StageRun {
  StageRun({required this.run, required this.stage, DateTime? startedAt}) : startedAt = startedAt ?? DateTime.now();
  final String run, stage;
  final DateTime startedAt;
  StageStatus status = StageStatus.running;
  int step = 0, total = 0;
  String message = '';
  List<String> artifacts = const [], questions = const [];
  String? error;
  DateTime? finishedAt;
}

/// Where a role run is.
enum RoleRunStatus { running, done, failed }

/// The latest run of one role, folded from `role_started`, `role_attempt`, `role_rejected` and
/// `role_finished`.
class RoleRun {
  RoleRun({required this.role, this.input = ''});
  final String role;

  /// The text the run was started with.
  String input;
  RoleRunStatus status = RoleRunStatus.running;

  /// The attempt in progress, of [max] (0 before the first `role_attempt`).
  int attempt = 0, max = 0;

  /// Each answer that didn't match the schema, in order.
  final rejections = <RoleRejected>[];

  /// The `role_finished` message, once the run ends.
  RoleFinished? result;

  /// Why the run failed: the result's error, or the engine stopping.
  String? error;
}

/// Something that happened while the owner may be looking at another tab.
sealed class WorkspaceAlert {
  const WorkspaceAlert();
}

/// The engine waits for an approval.
final class ApprovalAlert extends WorkspaceAlert {
  const ApprovalAlert(this.tool, this.subject);
  final String tool, subject;
}

/// A chat request ended.
final class RequestAlert extends WorkspaceAlert {
  const RequestAlert(this.outcome, this.error);
  final String outcome;
  final String? error;
}

/// A stage run ended.
final class StageAlert extends WorkspaceAlert {
  const StageAlert(this.stage, this.title, this.status, this.error);
  final String stage, title;
  final StageStatus status;
  final String? error;
}

/// Gate G0: intake waits for approval to read a source's pages with a model.
final class GateAlert extends WorkspaceAlert {
  const GateAlert(this.gate);
  final SourceGate gate;
}

/// Gate G1: the plan waits for a decision.
final class PlanGateAlert extends WorkspaceAlert {
  const PlanGateAlert(this.gate);
  final PlanGate gate;
}

/// Gate G2: the assignment waits for a decision.
final class AssignGateAlert extends WorkspaceAlert {
  const AssignGateAlert(this.gate);
  final AssignGate gate;
}

/// Gate G3: the environment plan waits for a decision.
final class EnvGateAlert extends WorkspaceAlert {
  const EnvGateAlert(this.gate);
  final EnvGate gate;
}

/// A B-gate of brick [brick] waits for a person (a review, or approval before it is built).
final class BrickGateAlert extends WorkspaceAlert {
  const BrickGateAlert(this.brick, this.gate);
  final String brick;
  final BrickGate gate;
}

/// A run ended `done` and its G4 Delivery waits for a person (M10).
final class DeliveryAlert extends WorkspaceAlert {
  const DeliveryAlert(this.run, this.delivery);
  final String run;
  final RunDelivery delivery;
}

/// A run needs a person (M11, `run_notice`) for a reason no other alert covers: a builder's
/// question, the budget, a blocked brick, a pause, the day's review minutes, or its end.
final class NoticeAlert extends WorkspaceAlert {
  const NoticeAlert(this.notice);
  final RunNotice notice;
}

/// One open project: its engine, conversation and lists. Messages go through [apply].
class WorkspaceSession extends ChangeNotifier {
  WorkspaceSession({required this.projectName, required this.projectPath, required this._connect, Sounds? sounds})
    : sounds = sounds ?? Sounds();

  final String projectName, projectPath;
  final EngineConnector _connect;

  /// The interaction sounds, shared by the app's sessions (one `app_open`, one 300 ms rule).
  final Sounds sounds;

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

  /// The settings in both layers from `get_settings`, and why they couldn't be read.
  SettingsMessage? settings;
  String? settingsError;

  /// The capabilities from `list_capabilities` and the connections from `list_connections`, with
  /// why each list couldn't be read.
  List<CapabilityInfo>? capabilities;
  String? capabilitiesError;
  List<ConnectionInfo>? connections;
  String? connectionsError;

  /// The installed Hiraf from `list_hiraf`, and why the list couldn't be read.
  List<HirfaInfo>? hiraf;
  String? hirafError;

  /// The getting-started checklist and preparing skill packages, over this engine.
  late final setup = SetupModel(_request, onPrepared: refreshHiraf);

  /// Requests and their sources (Istilam), over this engine; its changes notify this session too.
  late final intake = IntakeModel(_request, onGate: (g) => _alert(GateAlert(g)))..addListener(_notify);

  /// The project's plan (Al-Mukhattit): revisions, questions, proposals and G1, over this engine;
  /// its changes notify this session too.
  late final plan = PlanModel(_request, onGate: (g) => _alert(PlanGateAlert(g)))..addListener(_notify);

  /// The project's MIMAR+ (Al-Muwazzi): assignments, waves, budget, stale bricks and G2, over this
  /// engine; its changes notify this session too. A send-back at G2 is followed in the Plan view.
  late final assign = AssignModel(
    _request,
    onGate: (g) => _alert(AssignGateAlert(g)),
    onReplan: (request, req) => plan.expectRun(request, req),
  )..addListener(_notify);

  /// The project's environment (Al-Muassis): detection, the environment plan and its journal, G3,
  /// apply runs and readiness, over this engine; its changes notify this session too.
  late final env = EnvModel(_request, onGate: (g) => _alert(EnvGateAlert(g)))..addListener(_notify);

  /// The project as it is now (reconcile), each request's impact, `run_flow` runs and the adoption
  /// of a folder that isn't a NASAQ project yet, over this engine; its changes notify this session.
  late final existing = ExistingModel(_request, onAdopted: (_) => _afterAdopt(), onFlowEnded: _afterFlow)
    ..addListener(_notify);

  /// Execution (Al-Banna, Al-Mudaqqiq): the run, each brick's live build and checks, the review
  /// queue, B-gates and evidence, over this engine; its changes notify this session too. A brick
  /// that moves has a new status in the plan, so the plan is read again.
  late final ExecutionModel execution = ExecutionModel(
    _request,
    onGate: (brick, g) => _alert(BrickGateAlert(brick, g)),
    onBrickMoved: (_, to) {
      if (to == 'dispatched' || to == 'done' || to == 'skipped' || to == 'ready') plan.load();
    },
    // A blocked brick sent back to the planner is an open plan proposal now.
    onSendBack: (_, _) => plan.refreshProposals(),
    onDelivery: (run, d) {
      _deliveryAlerted.add(run);
      _alert(DeliveryAlert(run, d));
    },
    onNotice: (n) {
      final g4 = _deliveryAlerted.contains(n.run) || (execution.deliveries[n.run]?.decidable ?? false);
      if (notifications.add(n) && toastsNotice(n, deliveryAlerted: g4)) _alert(NoticeAlert(n));
    },
  )..addListener(_notify);

  /// The runs whose G4 raised its alert, so their `finished` notice isn't toasted a second time.
  final _deliveryAlerted = <String>{};

  /// The notices runs sent (M11): the list behind the top bar's bell, with what is unread; its
  /// changes notify this session too.
  late final notifications = NotificationsModel()..addListener(_notify);

  /// Canvas C7: the history, the time scrubber, revision compare and the facet filters, over this
  /// engine; its changes notify this session too.
  late final history = HistoryModel(_request)..addListener(_notify);

  /// After an adoption the folder is a project: read its plan, assignment and environment.
  void _afterAdopt() {
    plan
      ..load()
      ..refreshRevisions();
    intake.refreshTasks();
    env
      ..load()
      ..loadGate()
      ..loadReadiness();
    refreshStages();
  }

  /// After a flow every stage it ran has a new state: read the gates and the request again.
  void _afterFlow(FlowRun flow) {
    plan
      ..load()
      ..loadGate(request: flow.request);
    assign
      ..load()
      ..loadGate();
    env
      ..load()
      ..loadGate()
      ..loadReadiness();
    intake.loadTask(flow.request);
  }

  final events = <EventRecord>[];
  int _lastSeq = 0;

  /// Whether a view wants live events, and whether the current engine is pushing them.
  bool _wantLive = false, _live = false;

  /// Whether `event` messages are arriving from the current engine.
  bool get eventsLive => _live;

  /// The pipeline stages from `list_stages`, in order.
  List<StageInfo>? stages;

  /// The latest run of each stage, by stage id.
  final stageRuns = <String, StageRun>{};

  /// The stage selected on the board.
  String? selectedStage;

  /// The roles from `list_roles`, in order, and the routes from `list_routes`.
  List<RoleInfo>? roles;
  List<RouteInfo>? routes;

  /// The latest run of each role, by role id.
  final roleRuns = <String, RoleRun>{};

  /// Every provider's models from `list_models`, by provider name.
  final modelsByProvider = <String, List<String>>{};

  /// The board layout from `get_layout`, with the owner's unsaved moves.
  CanvasLayout? layout;
  Timer? _layoutSave;

  /// How long the board waits after the last move before `save_layout`.
  static const layoutSaveDelay = Duration(milliseconds: 600);

  /// The tool step shown in the inspector.
  ToolItem? selectedTool;

  final _notices = StreamController<String>.broadcast();

  /// Errors to show as toasts.
  Stream<String> get notices => _notices.stream;

  final _alerts = StreamController<WorkspaceAlert>.broadcast();

  /// Approvals and finished requests and stage runs, for toasts on other tabs.
  Stream<WorkspaceAlert> get alerts => _alerts.stream;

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
    if (_live) _link?.send(EngineCommand.unsubscribeEvents());
    _live = false;
    _failRunningStages('The engine restarted.');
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
        _live = false;
        _failRunningStages('The engine stopped.');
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
        sounds.appOpened(_link);
        refreshConversations();
        if (items.isNotEmpty && wasConversation != null) _link?.send(EngineCommand.resume(wasConversation));
        if (_wantLive) _goLive();
      case ApprovalMessage():
        playSound('approval_needed');
        _alert(ApprovalAlert(m.tool, m.subject));
      case RequestFinished():
        playSound(soundForFinished(m));
        refreshConversations();
        _alert(RequestAlert(m.outcome, m.error));
      case StageFinished():
        final title = stages?.where((s) => s.id == m.stage).firstOrNull?.title ?? m.stage;
        _alert(StageAlert(m.stage, title.isEmpty ? m.stage : title, stageStatusOf(m.outcome), m.error));
      default:
    }
  }

  void _alert(WorkspaceAlert a) {
    if (!_disposed) _alerts.add(a);
  }

  void _failRunningStages(String why) {
    for (final r in stageRuns.values) {
      if (r.status != StageStatus.running) continue;
      r
        ..status = StageStatus.failed
        ..error = why
        ..finishedAt = DateTime.now();
    }
    for (final r in roleRuns.values) {
      if (r.status != RoleRunStatus.running) continue;
      r
        ..status = RoleRunStatus.failed
        ..error = why;
    }
  }

  /// The running run of [role], or a new one.
  RoleRun _roleRunFor(String role) {
    final r = roleRuns[role];
    if (r != null && r.status == RoleRunStatus.running) return r;
    return roleRuns[role] = RoleRun(role: role);
  }

  StageRun _runFor(String run, String stage) {
    final r = stageRuns[stage];
    if (r != null && r.run == run) return r;
    return stageRuns[stage] = StageRun(run: run, stage: stage);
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
        if (m.provider != null) modelsByProvider[m.provider!] = m.items;
        // The model menus list the active provider's models; the Roles view asks for every provider's.
        if (m.provider == null || provider == null || m.provider == provider) {
          models = m.items;
          modelsProvider = m.provider;
        }
      case SkillsMessage():
        skills = m.items;
      case RulesMessage():
        rules = m.items;
      case EventsMessage():
        m.items.forEach(_addEvent);
      case EventMessage():
        if (_addEvent(m.item)) {
          intake.onEvent(m.item);
          plan.onEvent(m.item);
          assign.onEvent(m.item);
          env.onEvent(m.item);
          existing.onEvent(m.item);
          execution.onEvent(m.item);
          history.onEvent(m.item);
        }
      case StagesMessage():
        stages = m.items;
      case StageStarted():
        _runFor(m.run, m.stage);
      case StageProgress():
        _runFor(m.run, m.stage)
          ..step = m.step
          ..total = m.total
          ..message = m.message;
      case StageFinished():
        _runFor(m.run, m.stage)
          ..status = stageStatusOf(m.outcome)
          ..artifacts = m.artifacts
          ..questions = m.questions
          ..error = m.error
          ..finishedAt = DateTime.now();
        plan.apply(m);
        assign.apply(m);
        env.apply(m);
      case RolesMessage():
        roles = m.items;
      case RoutesMessage():
        routes = m.items;
      case RoleStarted():
        _roleRunFor(m.role);
      case RoleAttempt():
        _roleRunFor(m.role)
          ..attempt = m.attempt
          ..max = m.max;
      case RoleRejected():
        _roleRunFor(m.role).rejections.add(m);
      case RoleFinished():
        _roleRunFor(m.role)
          ..status = m.outcome == 'done' ? RoleRunStatus.done : RoleRunStatus.failed
          ..result = m
          ..error = m.outcome == 'done' ? null : (m.error ?? 'The role run failed.');
      case LayoutMessage():
        // A move not saved yet wins over what the engine has on disk.
        if (!(_layoutSave?.isActive ?? false)) layout = m.layout;
      case SettingsMessage():
        settings = m;
        settingsError = null;
      case CapabilitiesMessage():
        capabilities = m.items;
        capabilitiesError = null;
      case ConnectionsMessage():
        connections = m.items;
        connectionsError = null;
      case HirafMessage():
        hiraf = m.items;
        hirafError = null;
      case RuleMessage() || DirMessage() || FileMessage():
        break;
      case HirfaPreviewMessage() || HirafVerifiedMessage() || McpImportedMessage() || ConnectionTestedMessage():
        break;
      case SetupStatusMessage() || HirfaEnvPreparedMessage():
        break;
      case TaskMessage() || TasksMessage() || SourcesMessage() || SourceUpdatedMessage() || SourceGateMessage():
        intake.apply(m);
      case SourceTextMessage() || SourceHitsMessage():
        break;
      case PlanMessage() ||
          PlanQuestionsMessage() ||
          PlanRevisionsMessage() ||
          PlanGateMessage() ||
          PlanProposalMessage() ||
          PlanProposalsMessage() ||
          PlanningModesMessage():
        plan.apply(m);
      case PlanValidationMessage() || PlanDiffMessage() || PlanEditedMessage():
        break;
      case AssignmentMessage() || AssignRevisionsMessage() || AssignGateMessage() || AssignStaleMessage():
        assign.apply(m);
      case BrickAssignmentMessage() || AssignDiffMessage() || AssignEditedMessage():
        break;
      case EnvDetectionMessage() ||
          EnvPlanMessage() ||
          EnvGateMessage() ||
          EnvStepMessage() ||
          EnvAppliedMessage() ||
          ReadinessMessage() ||
          EnvFilesMessage() ||
          EnvDriftMessage():
        env.apply(m);
      case ReconcileMessage() ||
          ClassificationMessage() ||
          ImpactMessage() ||
          FlowStepMessage() ||
          FlowMessage() ||
          AdoptProposalMessage() ||
          AdoptedMessage():
        existing.apply(m);
      case RunMessage() ||
          RunsMessage() ||
          RunPreflightMessage() ||
          BrickStateMessage() ||
          BuildStepMessage() ||
          BudgetMessage() ||
          CheckResultMessage() ||
          VerdictMessage() ||
          BrickGateMessage() ||
          BrickRunMessage() ||
          EvidenceMessage() ||
          ReviewQueueMessage() ||
          RunAttachedMessage() ||
          RunWaveMessage() ||
          RunLanesMessage() ||
          RunBudgetMessage() ||
          RunIntegrationMessage() ||
          RunFailureMessage() ||
          RunDecisionMessage() ||
          RunRecoveredMessage() ||
          RunSendBackMessage() ||
          RunJournalMessage() ||
          RunGraphMessage() ||
          DeliveryMessage() ||
          BrickIsolationMessage() ||
          RunNoticeMessage() ||
          RunReportMessage() ||
          ReviewMessage() ||
          ReviewsMessage():
        execution.apply(m);
      case TimelineMessage() || HistoryStateMessage() || RevisionCompareMessage() || PlanFacetsMessage():
        history.apply(m);
      case ErrorMessage(req: null, :final message):
        items.add(NoticeItem(message));
      case ErrorMessage():
        plan.apply(m);
        assign.apply(m);
        env.apply(m);
        existing.apply(m);
        execution.apply(m);
      case OkMessage() || UnknownMessage():
        break;
    }
    _notify();
  }

  /// Keeps [e] if it is new; returns whether it was.
  bool _addEvent(EventRecord e) {
    if (e.seq <= _lastSeq) return false;
    events.add(e);
    _lastSeq = e.seq;
    return true;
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
    final c = EngineCommand.send(t, paths: paths, blobs: blobs);
    playSound(soundForCommand(c));
    _link!.send(c);
    _notify();
  }

  void stop() {
    if (busy) _link?.send(EngineCommand.stop());
  }

  void answer(ApprovalItem item, ApprovalDecision decision, {String? feedback}) {
    if (!item.pending) return;
    item.decision = decision;
    item.feedback = feedback;
    final c = EngineCommand.approve(item.id, decision, feedback: feedback);
    playSound(soundForCommand(c));
    _link?.send(c);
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
    playSound('rewind');
    _link?.send(EngineCommand.resume(id));
  }

  void refreshConversations() => _link?.send(EngineCommand.listConversations());
  void refreshProviders() => _link?.send(EngineCommand.listProviders());
  void refreshSkills() => _link?.send(EngineCommand.listSkills());

  void refreshRules() => _link?.send(EngineCommand.listRules());

  /// Asks this engine to play the interaction sound [name] (see [Sounds]); null plays nothing.
  void playSound(String? name) => sounds.play(_link, name);

  /// Sends [c] and completes with its reply, or an error when the engine isn't running. A gate,
  /// review or request the person decides or sends plays its sound as it goes.
  Future<EngineMessage> _request(EngineCommand c, Duration timeout) async {
    playSound(soundForCommand(c));
    return await _link?.request(c, timeout: timeout) ?? const ErrorMessage(message: 'The engine is not running.');
  }

  /// Sends [c] and completes with its reply of type [T], or with the error.
  Future<(T?, String?)> _ask<T extends EngineMessage>(
    EngineCommand c,
    String what, {
    Duration timeout = const Duration(seconds: 30),
  }) async {
    final link = _link;
    if (link == null) return (null, 'The engine is not running.');
    final reply = await link.request(c, timeout: timeout);
    return switch (reply) {
      T() => (reply, null),
      ErrorMessage(:final message) => (null, message),
      _ => (null, 'The engine sent ${reply.runtimeType} instead of $what.'),
    };
  }

  /// Reads one rule file ([scope] `project` or `default`); completes with its text, or with the error.
  Future<(RuleMessage?, String?)> readRule(String name, {String scope = scopeProjectLayer}) =>
      _ask<RuleMessage>(EngineCommand.readRule(name, scope: scope), 'the file');

  /// Writes one rule file through the engine (which checks permission rules first), or its starter
  /// with [create] (a copy of your default with [fromDefault]); completes with the problem, or null
  /// when it was saved.
  Future<String?> writeRule(
    String name, {
    String scope = scopeProjectLayer,
    String text = '',
    bool create = false,
    bool fromDefault = false,
  }) async {
    final err = await _command(
      EngineCommand.writeRule(name, scope: scope, text: text, create: create, fromDefault: fromDefault),
      toast: false,
    );
    if (err == null) {
      refreshRules();
      refreshSettings();
    }
    return err;
  }

  /// Deletes a project's rule file so the project inherits the default; completes with the problem or null.
  Future<String?> deleteRule(String name, {String scope = scopeProjectLayer}) async {
    final err = await _command(EngineCommand.deleteRule(name, scope: scope), toast: false);
    if (err == null) {
      refreshRules();
      refreshSettings();
    }
    return err;
  }

  /// Asks for the settings in both layers.
  Future<void> refreshSettings() async {
    final (m, err) = await _ask<SettingsMessage>(EngineCommand.getSettings(), 'the settings');
    if (m != null) settings = m;
    settingsError = err;
    _notify();
  }

  /// Changes a setting in [scope] (`default` or `project`; a null [value] goes back to the default),
  /// then reads the settings again; completes with the engine's error, or null.
  Future<String?> setSetting(String key, {required String scope, required String? value}) async {
    final err = await _command(EngineCommand.setSetting(key, scope: scope, value: value), toast: false);
    await refreshSettings();
    if (key == 'provider' && scope == scopeDefault) refreshProviders();
    // What each capability would use depends on privacy, pins and the model for each ability.
    if (isCapabilitySetting(key)) await refreshCapabilities();
    return err;
  }

  /// Asks for the capabilities and what each would use now.
  Future<void> refreshCapabilities() async {
    final (m, err) = await _ask<CapabilitiesMessage>(EngineCommand.listCapabilities(), 'the capabilities');
    if (m != null) capabilities = m.items;
    capabilitiesError = err;
    _notify();
  }

  /// Asks for the connections the skills define.
  Future<void> refreshConnections() async {
    final (m, err) = await _ask<ConnectionsMessage>(EngineCommand.listConnections(), 'the connections');
    if (m != null) connections = m.items;
    connectionsError = err;
    _notify();
  }

  /// Saves a connection's [values] (secrets go to the OS keychain), then lists connections and
  /// capabilities again, since which methods can run depends on them; completes with the engine's
  /// error, or null.
  Future<String?> addConnection(String id, Map<String, String> values) async {
    final err = await _command(EngineCommand.addConnection(id, values), toast: false);
    await Future.wait([refreshConnections(), refreshCapabilities(), setup.refreshIfShown()]);
    return err;
  }

  /// Removes a connection and its secrets, then lists connections and capabilities again.
  Future<String?> removeConnection(String id) async {
    final err = await _command(EngineCommand.removeConnection(id), toast: false);
    await Future.wait([refreshConnections(), refreshCapabilities(), setup.refreshIfShown()]);
    return err;
  }

  /// How long `test_connection` may take: the engine gives an MCP server 60 s to start and answer.
  static const connectionTestTimeout = Duration(seconds: 90);

  /// Tests a connection (an MCP server: connects and lists its tools); completes with what the
  /// engine found, or with the error. The reply comes when the test is done, matched by `req`.
  /// An imported server's capability summary may change, so the capabilities are read again.
  Future<(ConnectionTest?, String?)> testConnection(String id) async {
    final (m, err) = await _ask<ConnectionTestedMessage>(
      EngineCommand.testConnection(id),
      'the test result',
      timeout: connectionTestTimeout,
    );
    if (m?.result.summaryUpdated == true && capabilities != null) await refreshCapabilities();
    return (m?.result, err);
  }

  // ---- Hiraf ----

  /// Asks for the installed Hiraf.
  Future<void> refreshHiraf() async {
    final (m, err) = await _ask<HirafMessage>(EngineCommand.listHiraf(), 'the Hiraf');
    if (m != null) hiraf = m.items;
    hirafError = err;
    _notify();
  }

  /// What a Hirfa provides depends on which are installed and on: lists them all again.
  Future<void> _afterHirafChange() async {
    if (skills != null) refreshSkills();
    await Future.wait([
      refreshHiraf(),
      refreshConnections(),
      if (capabilities != null) refreshCapabilities(),
      setup.refreshIfShown(),
    ]);
  }

  /// Reads what [source] (a folder, a `.zip` or a Git URL) would install in [scope]; nothing is
  /// installed. Completes with the preview, or with the error.
  Future<(HirfaPreview?, String?)> inspectHirfa(String source, {required String scope}) async {
    final (m, err) = await _ask<HirfaPreviewMessage>(
      EngineCommand.inspectHirfa(source, scope: scope),
      'the preview',
      timeout: const Duration(minutes: 2),
    );
    return (m?.hirfa, err);
  }

  /// Installs [source] in [scope] ([replace] an installed version), then lists everything again;
  /// completes with what was installed, or with the error.
  Future<(HirfaPreview?, String?)> installHirfa(String source, {required String scope, bool replace = false}) async {
    final (m, err) = await _ask<HirfaPreviewMessage>(
      EngineCommand.installHirfa(source, scope: scope, replace: replace),
      'the installed Hirfa',
      timeout: const Duration(minutes: 2),
    );
    if (m != null) await _afterHirafChange();
    return (m?.hirfa, err);
  }

  /// Turns a Hirfa on or off for this project or every project ([hirfaScopeLibrary]); completes
  /// with the engine's error, or null.
  Future<String?> setHirfaEnabled(String id, bool enabled, {required String scope}) async {
    final err = await _command(EngineCommand.setHirfaEnabled(id, enabled, scope: scope), toast: false);
    await _afterHirafChange();
    return err;
  }

  /// Deletes [version] of a Hirfa (every version when null); completes with the folders removed,
  /// or with the error.
  Future<(List<String>?, String?)> removeHirfa(String id, {String? version, required String scope}) async {
    final (m, err) = await _ask<OkMessage>(EngineCommand.removeHirfa(id, version: version, scope: scope), 'ok');
    await _afterHirafChange();
    return (m?.removed, err);
  }

  /// Pins this project to [version] of a Hirfa (the newest when null); completes with the error, or null.
  Future<String?> pinHirfa(String id, {String? version}) async {
    final err = await _command(EngineCommand.pinHirfa(id, version: version), toast: false);
    await _afterHirafChange();
    return err;
  }

  /// Removes this project's pin on a Hirfa; completes with the error, or null.
  Future<String?> unpinHirfa(String id) async {
    final err = await _command(EngineCommand.unpinHirfa(id), toast: false);
    await _afterHirafChange();
    return err;
  }

  /// Checks the project's pins; completes with each one, or with the error.
  Future<(List<PinCheck>?, String?)> verifyHiraf() async {
    final (m, err) = await _ask<HirafVerifiedMessage>(EngineCommand.verifyHiraf(), 'the pins');
    return (m?.items, err);
  }

  /// Imports every server in an MCP config (its JSON [text]; the engine parses it) into [scope],
  /// then lists everything again; completes with each server, or with the error.
  Future<(List<McpImport>?, String?)> importMcp(String text, {required String scope}) async {
    final (m, err) = await _ask<McpImportedMessage>(EngineCommand.importMcp(text, scope: scope), 'the servers');
    if (m != null) await _afterHirafChange();
    return (m?.items, err);
  }

  /// Removes a provider and its key; completes with the engine's error, or null.
  Future<String?> removeProvider(String name) async {
    final err = await _command(EngineCommand.removeProvider(name), toast: false);
    modelsByProvider.remove(name);
    refreshProviders();
    await Future.wait([refreshSettings(), setup.refreshIfShown()]);
    return err;
  }

  /// Lists one project folder; completes with its entries, or with the error.
  Future<(DirMessage?, String?)> listDir(String path) => _ask<DirMessage>(EngineCommand.listDir(path), 'the folder');

  /// Reads one project file for preview; completes with it, or with the error.
  Future<(FileMessage?, String?)> readFile(String path, {int? maxBytes}) =>
      _ask<FileMessage>(EngineCommand.readFile(path, maxBytes: maxBytes), 'the file');

  /// Opens a project file in the system's app, or shows it in the file manager with [reveal];
  /// completes with the engine's error, or null.
  Future<String?> openPath(String path, {bool reveal = false}) =>
      _command(EngineCommand.openPath(path, reveal: reveal));

  /// Asks for the pipeline stages.
  void refreshStages() => _link?.send(EngineCommand.listStages());

  /// Asks for the board layout, unless a move is waiting to be saved.
  void loadLayout() {
    if (_layoutSave?.isActive ?? false) return;
    _link?.send(EngineCommand.getLayout());
  }

  /// Whether a stage run is in progress (the engine runs one at a time).
  bool get stageRunning => stageRuns.values.any((r) => r.status == StageStatus.running);

  /// Starts a stage run; completes with an error message or null.
  Future<String?> runStage(String stage) async {
    final link = _link;
    if (link == null) return 'The engine is not running.';
    final reply = await link.request(EngineCommand.runStage(stage));
    if (reply is ErrorMessage) {
      _notices.add(reply.message);
      return reply.message;
    }
    if (reply is OkMessage && reply.run != null && !stageRuns.containsKey(stage)) {
      _runFor(reply.run!, stage);
      _notify();
    }
    return null;
  }

  void selectStage(String? id) {
    selectedStage = id;
    _notify();
  }

  /// Moves a node on the board; saved after [layoutSaveDelay].
  void moveNode(String id, NodePosition p) {
    layout = (layout ?? const CanvasLayout()).withNode(id, p);
    _scheduleLayoutSave();
    _notify();
  }

  /// Records the board's pan and zoom; saved after [layoutSaveDelay].
  void setViewport(CanvasViewport v) {
    final l = layout ?? const CanvasLayout();
    if (l.viewport == v) return;
    layout = l.withViewport(v);
    _scheduleLayoutSave();
  }

  void _scheduleLayoutSave() {
    _layoutSave?.cancel();
    _layoutSave = Timer(layoutSaveDelay, saveLayoutNow);
  }

  /// Saves the layout now if a save is waiting.
  void saveLayoutNow() {
    final pending = _layoutSave != null;
    _layoutSave?.cancel();
    _layoutSave = null;
    final l = layout;
    if (pending && l != null) _link?.send(EngineCommand.saveLayout(l));
  }

  /// Asks for the roles and the routes.
  void refreshRoles() {
    _link?.send(EngineCommand.listRoles());
    _link?.send(EngineCommand.listRoutes());
  }

  /// Lists every connected provider's models into [modelsByProvider], for choosing a role's or a
  /// route's model. A provider whose models can't be listed keeps its default model only.
  Future<void> loadReachableModels() async {
    final link = _link;
    if (link == null) return;
    final r = await link.request(EngineCommand.listProviders());
    if (r is! ProvidersMessage || link != _link) return;
    await Future.wait([for (final p in r.items) link.request(EngineCommand.listModels(provider: p.name))]);
  }

  /// The models a role or route can be pointed at, as `provider:model`, by provider: each
  /// connected provider's listed models, or its default model when they weren't listed.
  Map<String, List<String>> get reachableModels => {
    for (final p in providers)
      p.name: [
        for (final m in modelsByProvider[p.name] ?? [?p.defaultModel]) '${p.name}:$m',
      ],
  };

  /// Sets a role's model ([binding] null: back to the default) in [scope] (`project` or `global`),
  /// then lists roles and routes again; completes with the engine's error, or null.
  Future<String?> setRole(String role, String? binding, {required String scope}) async {
    final err = await _command(EngineCommand.setRole(role, binding, scope: scope), toast: false);
    refreshRoles();
    setup.refreshIfShown();
    return err;
  }

  /// Points a route at a model ([binding] null: unset) in [scope], then lists roles and routes again.
  Future<String?> setRoute(String route, String? binding, {required String scope}) async {
    final err = await _command(EngineCommand.setRoute(route, binding, scope: scope), toast: false);
    refreshRoles();
    setup.refreshIfShown();
    return err;
  }

  /// Sets how unset routes are filled; completes with the engine's error, or null.
  Future<String?> setRouteStrategy(String? strategy, {required String scope}) async {
    final err = await _command(EngineCommand.setRouteStrategy(strategy, scope: scope), toast: false);
    refreshRoles();
    setup.refreshIfShown();
    return err;
  }

  /// Whether a role run is in progress (the engine runs one at a time).
  bool get roleRunning => roleRuns.values.any((r) => r.status == RoleRunStatus.running);

  /// Runs [role] on [input]; completes with the engine's error (such as `busy`), or null once it started.
  Future<String?> runRole(String role, String input, {String? model}) async {
    final link = _link;
    if (link == null) return 'The engine is not running.';
    final before = roleRuns[role];
    final reply = await link.request(EngineCommand.runRole(role, input, model: model));
    if (reply is ErrorMessage) return reply.message;
    // The engine replies `ok` before `role_started`, but the messages after it may be folded in
    // before this line runs: a run that appeared since the command went out is this one.
    final now = roleRuns[role];
    if (now != null && !identical(now, before)) {
      now.input = input;
    } else {
      roleRuns[role] = RoleRun(role: role, input: input);
    }
    _notify();
    return null;
  }

  /// Fetches a provider's models; completes with an error message or null.
  Future<String?> refreshModels({String? provider}) => _command(EngineCommand.listModels(provider: provider));

  /// Saves an API key; completes with an error message or null.
  Future<String?> addProvider(String key, {String? provider}) async {
    final err = await _command(EngineCommand.addProvider(key.trim(), provider: provider), toast: false);
    if (err == null) {
      playSound('key_connected');
      connected = true;
      refreshProviders();
      setup.refreshIfShown();
      _notify();
    }
    return err;
  }

  static const _eventPage = 200;

  /// The views that want live events (`activity`, `board`, `requests`).
  final _watchers = <String>{};

  /// Shows events live for [who]: fetches the history after the last one seen with `events`, then
  /// `subscribe_events` from there. Kept across engine restarts until every view that asked calls
  /// [unwatchEvents].
  Future<void> watchEvents({String who = 'activity'}) async {
    _watchers.add(who);
    _wantLive = true;
    await _goLive();
  }

  /// [who] no longer needs live events; they stop once no view does.
  void unwatchEvents({String who = 'activity'}) {
    _watchers.remove(who);
    if (_watchers.isNotEmpty) return;
    _wantLive = false;
    if (_live) _link?.send(EngineCommand.unsubscribeEvents());
    _live = false;
  }

  /// The `events` / `subscribe_events` exchange in progress, shared by views that ask meanwhile.
  Future<void>? _going;

  Future<void> _goLive() {
    final going = _going;
    if (going != null) return going;
    final f = _goLiveOnce();
    _going = f;
    return f.whenComplete(() {
      if (identical(_going, f)) _going = null;
    });
  }

  Future<void> _goLiveOnce() async {
    final link = _link;
    if (link == null || _live) return;
    var after = _lastSeq;
    while (true) {
      final r = await link.request(EngineCommand.events(after: after, limit: _eventPage));
      if (r is! EventsMessage) break;
      apply(r);
      final last = r.items.isEmpty ? after : r.items.map((e) => e.seq).reduce(math.max);
      if (r.items.length < _eventPage || last <= after) break;
      after = last;
    }
    if (!_wantLive || _live || link != _link) return;
    final r = await link.request(EngineCommand.subscribeEvents(after: _lastSeq));
    if (r is OkMessage && _wantLive && link == _link) {
      _live = true;
      _notify();
    }
  }

  void select(ToolItem? t) {
    selectedTool = t;
    _notify();
  }

  @override
  void dispose() {
    saveLayoutNow();
    _disposed = true;
    _detach();
    _notices.close();
    _alerts.close();
    setup.dispose();
    intake
      ..removeListener(_notify)
      ..dispose();
    plan
      ..removeListener(_notify)
      ..dispose();
    assign
      ..removeListener(_notify)
      ..dispose();
    env
      ..removeListener(_notify)
      ..dispose();
    existing
      ..removeListener(_notify)
      ..dispose();
    execution
      ..removeListener(_notify)
      ..dispose();
    history
      ..removeListener(_notify)
      ..dispose();
    notifications
      ..removeListener(_notify)
      ..dispose();
    super.dispose();
  }
}
