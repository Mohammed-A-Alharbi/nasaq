import 'dart:async';
import 'dart:math' as math;
import 'dart:ui';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../app.dart';
import '../../brand/nasaq_theme.dart';
import '../../engine/engine_process.dart';
import '../../engine/projects_cli.dart';
import '../../engine/protocol.dart';
import '../../state/draft.dart';
import '../../state/editor_tabs.dart';
import '../../state/file_tree.dart';
import '../../state/assign_model.dart' show assignStageId;
import '../../state/env_model.dart' show envStageId;
import '../../state/execution_model.dart' show runReportKey;
import '../../state/notifications_model.dart' show noticeTarget;
import '../../state/plan_model.dart' show planStageId;
import '../../state/settings.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../preview/file_preview.dart';
import '../preview/media_view.dart' show PdfViewerBuilder;
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'activity_view.dart';
import 'assign_view.dart';
import 'board_view.dart';
import 'capabilities_view.dart';
import 'chat_panel.dart';
import 'composer.dart';
import 'editor_area.dart';
import 'engine_down.dart';
import 'adopt_view.dart';
import 'env_view.dart';
import 'file_explorer.dart';
import 'notifications_view.dart' show noticeHeadline, noticeTone;
import 'onboarding.dart';
import 'plan_view.dart';
import 'request_detail.dart';
import 'requests_view.dart';
import 'roles_view.dart';
import 'run_view.dart';
import 'rules_view.dart';
import 'settings_view.dart';
import 'skills_view.dart';
import 'source_viewer.dart';
import 'toolchain_view.dart';
import 'top_bar.dart';

/// Below this width the left sidebar shows icons only.
const narrowWorkspace = 980.0;

/// The narrowest the editor area gets beside the chat; with less room the chat fills the space.
const minEditorWidth = 320.0;

/// A view's icon and title in the sidebar and its tab.
ViewLabel viewLabel(BuildContext context, WorkspaceView v) {
  final s = context.s;
  return switch (v) {
    WorkspaceView.board => ('route', s.board),
    WorkspaceView.adopt => ('repo', s.adoptShort),
    WorkspaceView.requests => ('tasks', s.requests),
    WorkspaceView.plan => ('branch', s.plan),
    WorkspaceView.assign => ('agent', s.assignment),
    WorkspaceView.env => ('terminal', s.environment),
    WorkspaceView.run => ('play', s.runView),
    WorkspaceView.roles => ('users', s.roles),
    WorkspaceView.activity => ('runs', s.activity),
    WorkspaceView.skills => ('sparkle', s.skills),
    WorkspaceView.capabilities => ('link', s.capabilities),
    WorkspaceView.toolchain => ('sandbox', s.toolchain),
    WorkspaceView.rules => ('shield', s.rules),
    WorkspaceView.settings => ('settings', s.settings),
  };
}

/// The workspace view a checklist fix names (`settings`, `roles`, `capabilities`), or null.
WorkspaceView? setupWorkspaceView(String view) => switch (view) {
  'settings' => WorkspaceView.settings,
  'roles' => WorkspaceView.roles,
  'capabilities' => WorkspaceView.capabilities,
  'toolchain' => WorkspaceView.toolchain,
  _ => null,
};

/// [rel] (a project path with `/`) under the project folder [root], in the folder's own separators.
String absolutePath(String root, String rel) {
  final sep = root.contains('\\') ? '\\' : '/';
  final base = root.endsWith(sep) ? root.substring(0, root.length - 1) : root;
  return rel.isEmpty ? base : '$base$sep${rel.replaceAll('/', sep)}';
}

/// Where an alert's action goes.
enum _AlertTarget { chat, board, request, plan, assign, env, run }

/// One open project: starts `nasaq serve --stdio -C <folder>` and owns its session. Laid out like
/// an editor: the sidebar (views and the project's files) at the start, tabs of files and views
/// in the middle, and the chat (with the inspector) at the end.
class WorkspaceScreen extends StatefulWidget {
  const WorkspaceScreen({
    super.key,
    required this.project,
    this.session,
    this.clipboard,
    this.pdfViewer,
    this.initialView,
  });
  final Project project;

  /// A view to open beside the Board once the engine is ready (a fix on the home checklist).
  final WorkspaceView? initialView;

  /// Reads the clipboard for pastes; tests replace it.
  final ClipboardReader? clipboard;

  /// A ready-made session (tests); otherwise one with a real engine process.
  final WorkspaceSession? session;

  /// Draws PDF pages; tests replace PDFium.
  final PdfViewerBuilder? pdfViewer;

  @override
  State<WorkspaceScreen> createState() => _WorkspaceScreenState();
}

class _WorkspaceScreenState extends State<WorkspaceScreen> {
  late final WorkspaceSession session =
      widget.session ??
      WorkspaceSession(
        projectName: widget.project.name,
        projectPath: widget.project.path,
        connect: () => EngineProcess.start(resolveEngine(_settings?.enginePath), widget.project.path),
        sounds: SoundsScope.maybeOf(context),
      );
  final composerFocus = FocusNode(debugLabel: 'composer');
  final draft = Draft();

  /// The new request's attachments, and whether its composer is open in the Requests view.
  final intakeDraft = Draft();
  final intakeOpen = ValueNotifier<bool>(false);
  late final tabs = EditorTabs(read: session.readFile, onSwitch: _onSwitch, onClose: _onClose);
  late final tree = FileTree(session.listDir);
  SidePanel panel = SidePanel.chat;
  bool _dragging = false;

  /// The `ready` the views were last loaded for; a new one (engine restart) loads them again.
  ReadyMessage? _readySeen;

  /// Whether the chat shows now (open, and with room for it).
  bool _chatShown = false;

  /// The tool step last selected; selecting another shows it in the inspector.
  Object? _toolSeen;

  /// Whether the inspector shows the selected stage (last picked on the Board) or the tool step.
  bool _inspectStage = false;

  /// Sidebar sizes live in the app settings; tests without them use these defaults.
  late final AppSettings _layout = _settings ?? AppSettings();
  StreamSubscription<String>? _notices;
  StreamSubscription<WorkspaceAlert>? _alerts;

  /// The alert toast on screen, and where its action goes.
  ScaffoldFeatureController<SnackBar, SnackBarClosedReason>? _alertToast;
  _AlertTarget? _alertTarget;
  bool _alertIsApproval = false;
  late final AppLifecycleListener _lifecycle;
  AppSettings? _settings;

  @override
  void initState() {
    super.initState();
    _notices = session.notices.listen((m) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(m)));
    });
    _alerts = session.alerts.listen(_onAlert);
    session.addListener(_onSession);
    _lifecycle = AppLifecycleListener(
      onExitRequested: () async {
        session.dispose();
        return AppExitResponse.exit;
      },
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final first = _settings == null;
    _settings = SettingsScope.of(context);
    if (first && widget.session == null) session.start();
  }

  @override
  void dispose() {
    session.removeListener(_onSession);
    _notices?.cancel();
    _alerts?.cancel();
    _lifecycle.dispose();
    composerFocus.dispose();
    draft.dispose();
    intakeDraft.dispose();
    intakeOpen.dispose();
    tabs.dispose();
    tree.dispose();
    session.dispose();
    super.dispose();
  }

  void _onSession() {
    _closeAnsweredApproval();
    final tool = session.selectedTool;
    if (!identical(tool, _toolSeen)) {
      _toolSeen = tool;
      if (tool != null && mounted) {
        setState(() {
          panel = SidePanel.inspector;
          _inspectStage = false;
        });
      }
    }
    final r = session.ready;
    if (r != null && !identical(r, _readySeen) && session.status == EngineStatus.running) {
      _readySeen = r;
      // A new engine: list the files and load what the tabs show (the first time, open the Board).
      tree.refresh();
      if (tabs.tabs.isEmpty) {
        tabs.openView(WorkspaceView.board);
        final v = widget.initialView;
        if (v != null && v != WorkspaceView.board) tabs.openView(v);
      } else {
        final v = tabs.activeView;
        if (v != null) _load(v);
        for (final t in tabs.tabs) {
          if (t is FileTab) tabs.load(t);
        }
      }
    }
  }

  /// Asks the engine for what [v] shows.
  void _load(WorkspaceView v) {
    switch (v) {
      case WorkspaceView.board:
        session.refreshStages();
        // The newest run and its bricks (canvas C8, first form).
        session.execution.load();
        session.loadLayout();
        // Request and source nodes (canvas C2), kept live from intake events.
        session.intake.refreshTasks();
        session.intake.refreshSources();
        session.plan.load();
        session.assign.load();
        session.env
          ..load()
          ..loadGate()
          ..loadReadiness();
        // The project as it is now (case B), or the offer to adopt it (case C).
        session.existing.refresh();
        session.watchEvents(who: 'board');
      case WorkspaceView.adopt:
        session.existing
          ..loadProposal()
          ..refresh();
        session.watchEvents(who: 'adopt');
      case WorkspaceView.requests:
        session.intake.refreshTasks();
        session.refreshSettings();
        session.watchEvents(who: 'requests');
      case WorkspaceView.plan:
        session.plan
          ..load()
          ..refreshRevisions()
          ..refreshProposals()
          ..loadModes();
        // Canvas C7: the history for the scrubber and compare, the facets for the filters.
        session.history
          ..load()
          ..loadFacets();
        session.intake.refreshTasks();
        session.loadLayout();
        session.watchEvents(who: 'plan');
      case WorkspaceView.assign:
        session.assign.loadAll();
        session.plan.load();
        session.history.loadFacets();
        session.loadLayout();
        session.watchEvents(who: 'assign');
      case WorkspaceView.env:
        session.env.loadAll();
        session.assign.load();
        session.refreshStages();
        session.refreshConnections();
        session.loadLayout();
        session.watchEvents(who: 'env');
      case WorkspaceView.run:
        session.execution.load();
        session.plan.load();
        session.assign.load();
        session.watchEvents(who: 'run');
      case WorkspaceView.roles:
        session.refreshRoles();
        session.loadReachableModels();
      case WorkspaceView.activity:
        session.watchEvents();
      case WorkspaceView.skills:
        session.refreshSkills();
      case WorkspaceView.capabilities:
        session.refreshSettings();
        session.refreshCapabilities();
        session.refreshConnections();
        session.loadReachableModels();
      case WorkspaceView.toolchain:
        session.refreshHiraf();
        session.refreshConnections();
      case WorkspaceView.rules:
        session.refreshRules();
      case WorkspaceView.settings:
        session.refreshProviders();
        session.refreshSettings();
        session.setup.refresh();
    }
  }

  void _onSwitch(EditorTab? from, EditorTab? to) {
    if (from is ViewTab && from.view == WorkspaceView.board) session.saveLayoutNow();
    if (to is ViewTab) {
      if (to.view == WorkspaceView.board && _alertTarget == _AlertTarget.board) _closeAlertToast();
      if (to.view == WorkspaceView.plan && _alertTarget == _AlertTarget.plan) _closeAlertToast();
      if (to.view == WorkspaceView.assign && _alertTarget == _AlertTarget.assign) _closeAlertToast();
      if (to.view == WorkspaceView.env && _alertTarget == _AlertTarget.env) _closeAlertToast();
      if (to.view == WorkspaceView.run && _alertTarget == _AlertTarget.run) _closeAlertToast();
      // Live events keep coming while the Activity tab is open, so it isn't asked again.
      if (to.view != WorkspaceView.activity || !session.eventsLive) _load(to.view);
    }
    if (mounted) setState(() {});
  }

  void _onClose(EditorTab tab) {
    if (tab is! ViewTab) return;
    switch (tab.view) {
      case WorkspaceView.activity:
        session.unwatchEvents();
      case WorkspaceView.board:
        session.saveLayoutNow();
        session.unwatchEvents(who: 'board');
      case WorkspaceView.requests:
        session.unwatchEvents(who: 'requests');
      case WorkspaceView.plan:
        session.saveLayoutNow();
        session.unwatchEvents(who: 'plan');
      case WorkspaceView.assign:
        session.saveLayoutNow();
        session.unwatchEvents(who: 'assign');
      case WorkspaceView.env:
        session.saveLayoutNow();
        session.unwatchEvents(who: 'env');
      case WorkspaceView.adopt:
        session.unwatchEvents(who: 'adopt');
      case WorkspaceView.run:
        session.unwatchEvents(who: 'run');
      default:
    }
  }

  /// Whether the new request's composer is on screen, so dropped files go to it.
  bool get _intakeComposerShown =>
      tabs.activeView == WorkspaceView.requests && (intakeOpen.value || session.intake.tasks?.isEmpty == true);

  void _openSource(String id, {String name = '', int? page}) => tabs.openSource(id, name: name, page: page);

  void _showChat({SidePanel to = SidePanel.chat}) {
    setState(() => panel = to);
    if (!_layout.chatOpen) _layout.chatOpen = true;
    if (to == SidePanel.chat && _alertTarget == _AlertTarget.chat) _closeAlertToast();
  }

  void _toggleChat() => _layout.chatOpen = !_layout.chatOpen;

  /// A toast for an approval or a finished request or stage run, when it isn't on screen.
  void _onAlert(WorkspaceAlert a) {
    if (!mounted) return;
    final s = context.s;
    final t = context.tokens;
    final (target, text, lasting, tone) = switch (a) {
      ApprovalAlert(:final tool, :final subject) => (
        _AlertTarget.chat,
        s.alertApproval(tool, subject),
        true,
        t.warning,
      ),
      RequestAlert(outcome: 'completed') => (_AlertTarget.chat, s.alertRequestDone, false, t.success),
      RequestAlert(outcome: 'stopped') => (_AlertTarget.chat, s.alertRequestStopped, false, t.textMuted),
      RequestAlert(:final error) => (_AlertTarget.chat, s.alertRequestFailed(error), true, t.danger),
      // The planner's runs are followed in the Plan view (questions, the plan, G1).
      StageAlert(:final stage, :final title, :final status) => (
        stage == planStageId
            ? _AlertTarget.plan
            : stage == assignStageId
            ? _AlertTarget.assign
            : stage == envStageId
            ? _AlertTarget.env
            : _AlertTarget.board,
        s.alertStage(title, stageStatusLabel(s, status)),
        status != StageStatus.done,
        status == StageStatus.done
            ? t.success
            : status == StageStatus.failed
            ? t.danger
            : t.warning,
      ),
      GateAlert(:final gate) => (
        _AlertTarget.request,
        s.alertGate(gate.name.isEmpty ? gate.source : gate.name, gate.pages, gate.model),
        true,
        t.warning,
      ),
      PlanGateAlert(:final gate) => (_AlertTarget.plan, s.alertPlanGate(gate.request, gate.rev), true, t.warning),
      AssignGateAlert(:final gate) => (_AlertTarget.assign, s.alertAssignGate(gate.request, gate.rev), true, t.warning),
      EnvGateAlert(:final gate) => (_AlertTarget.env, s.alertEnvGate(gate.request, gate.plan), true, t.warning),
      BrickGateAlert(:final brick, :final gate) => (
        _AlertTarget.run,
        s.alertBrickGate(brick, gate.gate),
        true,
        t.warning,
      ),
      DeliveryAlert(:final run) => (_AlertTarget.run, s.alertDelivery(run), true, t.warning),
      NoticeAlert(:final notice) => (
        _AlertTarget.run,
        noticeHeadline(s, notice),
        notice.kind != 'finished',
        noticeTone(context, notice.kind),
      ),
    };
    final gate = a is GateAlert ? a.gate : null;
    final brick = switch (a) {
      BrickGateAlert(:final brick) => brick,
      DeliveryAlert() => runReportKey,
      NoticeAlert(:final notice) => noticeTarget(notice).select,
      _ => null,
    };
    final active = tabs.active;
    final showing = switch (target) {
      _AlertTarget.chat => _chatShown && panel == SidePanel.chat,
      _AlertTarget.board => tabs.activeView == WorkspaceView.board,
      _AlertTarget.request => active is RequestTab && active.request == gate?.request,
      _AlertTarget.plan => tabs.activeView == WorkspaceView.plan,
      _AlertTarget.assign => tabs.activeView == WorkspaceView.assign,
      _AlertTarget.env => tabs.activeView == WorkspaceView.env,
      _AlertTarget.run => tabs.activeView == WorkspaceView.run && session.execution.selected == brick,
    };
    if (showing || session.needsOnboarding) return;
    final messenger = ScaffoldMessenger.of(context);
    // The newest alert replaces older toasts, so it is the one on screen.
    messenger.clearSnackBars();
    final c = messenger.showSnackBar(
      SnackBar(
        content: Row(
          children: [
            Container(
              width: 8,
              height: 8,
              decoration: BoxDecoration(color: tone, shape: BoxShape.circle),
            ),
            const SizedBox(width: NasaqSpace.s3),
            Expanded(child: Text(text, maxLines: 2, overflow: TextOverflow.ellipsis)),
          ],
        ),
        persist: lasting,
        duration: const Duration(seconds: 5),
        showCloseIcon: lasting,
        action: SnackBarAction(
          label: switch (target) {
            _AlertTarget.board => s.openBoard,
            _AlertTarget.request => s.reviewSource,
            _AlertTarget.chat => s.openChat,
            _AlertTarget.plan => s.reviewPlan,
            _AlertTarget.assign => s.reviewAssignment,
            _AlertTarget.env => s.reviewEnvironment,
            _AlertTarget.run =>
              a is DeliveryAlert
                  ? s.openDelivery
                  : a is NoticeAlert
                  ? s.openInRun
                  : s.reviewBrick,
          },
          onPressed: () => switch (target) {
            _AlertTarget.board => tabs.openView(WorkspaceView.board),
            _AlertTarget.request => _openGate(gate!),
            _AlertTarget.chat => _showChat(),
            _AlertTarget.plan => _openPlan(),
            _AlertTarget.assign => _openAssign(),
            _AlertTarget.env => _openEnv(),
            _AlertTarget.run => a is NoticeAlert ? _openNotice(a.notice) : _openRun(brick),
          },
        ),
      ),
    );
    _alertToast = c;
    _alertTarget = target;
    _alertIsApproval = a is ApprovalAlert;
    c.closed.then((_) {
      if (_alertToast != c) return;
      _alertToast = null;
      _alertTarget = null;
    });
  }

  /// Opens the Plan view, about [request] when given.
  void _openPlan([String? request]) {
    if (request != null) session.plan.focus(request);
    tabs.openView(WorkspaceView.plan);
    if (_alertTarget == _AlertTarget.plan) _closeAlertToast();
  }

  /// Opens the Plan view at brick [code] (the plan as a whole when null).
  void _openPlanAt(String? code) {
    if (code != null) session.plan.reveal(code);
    tabs.openView(WorkspaceView.plan);
  }

  /// Opens the view where gate [gate] (`G1`, `G2`, `G3`) is decided.
  void _openPipelineGate(String gate) {
    switch (gate) {
      case 'G2':
        _openAssign();
      case 'G3':
        _openEnv();
      default:
        _openPlan();
    }
  }

  /// Opens the Assignment view.
  void _openAssign() {
    tabs.openView(WorkspaceView.assign);
    if (_alertTarget == _AlertTarget.assign) _closeAlertToast();
  }

  /// Opens the Environment view.
  void _openEnv() {
    tabs.openView(WorkspaceView.env);
    if (_alertTarget == _AlertTarget.env) _closeAlertToast();
  }

  /// Opens the Run view, at brick [brick] when given.
  /// Opens the Run view at [brick]; an empty [brick] opens the whole waves run.
  void _openRun([String? brick]) {
    if (brick != null) session.execution.select(brick.isEmpty ? null : brick);
    tabs.openView(WorkspaceView.run);
    if (_alertTarget == _AlertTarget.run) _closeAlertToast();
  }

  /// Goes to what notice [n] is about in the Run view: its run (read first when another is on
  /// screen), then the brick, the review in the queue, the report, or the run's overview.
  Future<void> _openNotice(RunNotice n) async {
    session.notifications.markRead(n);
    final target = noticeTarget(n);
    final ex = session.execution;
    if (target.run.isNotEmpty && ex.run?.id != target.run) await ex.load(runId: target.run);
    if (!mounted) return;
    tabs.openView(WorkspaceView.run);
    ex.select(target.select);
    if (target.review != null) ex.openReview(target.review!);
    if (_alertTarget == _AlertTarget.run) _closeAlertToast();
  }

  /// Opens the request a G0 gate belongs to, at its source (the request list when the gate names none).
  void _openGate(SourceGate gate) {
    if (gate.request.isEmpty) {
      final reqs = session.intake.source(gate.source)?.requests ?? const [];
      if (reqs.isEmpty) return tabs.openView(WorkspaceView.requests);
      return tabs.openRequest(reqs.first, focus: gate.source);
    }
    tabs.openRequest(gate.request, focus: gate.source);
  }

  void _closeAlertToast() {
    final c = _alertToast;
    if (c == null) return;
    _alertToast = null;
    _alertTarget = null;
    c.close();
  }

  /// An approval answered (or gone with the engine) takes its toast with it.
  void _closeAnsweredApproval() {
    if (_alertToast != null && _alertIsApproval && session.pendingApproval == null) _closeAlertToast();
  }

  void _focusComposer() {
    _showChat();
    composerFocus.requestFocus();
  }

  String get _root => session.ready?.cwd ?? widget.project.path;

  /// The menu for a file or folder (a tab or an explorer row): open it, show it, copy its path.
  Future<void> _pathMenu(Offset at, String path, {EditorTab? tab, bool folder = false}) async {
    final s = context.s;
    final overlay = Overlay.of(context).context.findRenderObject()! as RenderBox;
    final pos = RelativeRect.fromRect(at & const Size(1, 1), Offset.zero & overlay.size);
    final choice = await showMenu<String>(
      context: context,
      position: pos,
      items: [
        if (tab != null) ...[
          PopupMenuItem(value: 'close', child: _MenuRow(s.closeTab, 'Ctrl+W')),
          PopupMenuItem(value: 'others', enabled: tabs.tabs.length > 1, child: _MenuRow(s.closeOthers)),
          if (tab is FileTab && tab.preview) PopupMenuItem(value: 'pin', child: _MenuRow(s.keepOpen)),
        ] else if (!folder)
          PopupMenuItem(value: 'open', child: _MenuRow(s.openFile)),
        if (path.isNotEmpty) ...[
          const PopupMenuDivider(),
          PopupMenuItem(value: 'system', child: _MenuRow(s.openInSystemApp)),
          PopupMenuItem(value: 'reveal', child: _MenuRow(s.showInFolder)),
          const PopupMenuDivider(),
          PopupMenuItem(value: 'copy', child: _MenuRow(s.copyPath)),
          PopupMenuItem(value: 'copy-rel', child: _MenuRow(s.copyRelativePath)),
        ],
      ],
    );
    switch (choice) {
      case 'close':
        tabs.close(tab!);
      case 'others':
        tabs.closeOthers(tab!);
      case 'pin':
        tabs.pin(tab!);
      case 'open':
        tabs.openFile(path, pin: true);
      case 'system':
        session.openPath(path);
      case 'reveal':
        session.openPath(path, reveal: true);
      case 'copy':
        Clipboard.setData(ClipboardData(text: absolutePath(_root, path)));
      case 'copy-rel':
        Clipboard.setData(ClipboardData(text: path));
    }
  }

  void _tabMenu(EditorTab tab, Offset at) => _pathMenu(at, tab is FileTab ? tab.path : '', tab: tab);

  @override
  Widget build(BuildContext context) {
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.keyS, control: true): session.stop,
        const SingleActivator(LogicalKeyboardKey.keyN, control: true): () {
          session.newConversation();
          _focusComposer();
        },
        const SingleActivator(LogicalKeyboardKey.keyK, control: true): _focusComposer,
        const SingleActivator(LogicalKeyboardKey.tab, shift: true): session.cycleMode,
        const SingleActivator(LogicalKeyboardKey.keyW, control: true): tabs.closeActive,
        const SingleActivator(LogicalKeyboardKey.tab, control: true): tabs.cycle,
        const SingleActivator(LogicalKeyboardKey.tab, control: true, shift: true): () => tabs.cycle(-1),
        const SingleActivator(LogicalKeyboardKey.keyJ, control: true): _toggleChat,
        const SingleActivator(LogicalKeyboardKey.keyB, control: true): () =>
            _layout.railCollapsed = !_layout.railCollapsed,
      },
      child: Focus(
        autofocus: true,
        child: Scaffold(
          body: ListenableBuilder(
            listenable: Listenable.merge([session, _layout, tabs]),
            builder: (context, _) => Column(
              children: [
                TopBar(
                  session: session,
                  chatOpen: _layout.chatOpen,
                  onToggleChat: _toggleChat,
                  onOpenSettings: () => tabs.openView(WorkspaceView.settings),
                  onOpenNotice: _openNotice,
                ),
                Expanded(child: _body(context)),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _view(WorkspaceView v) => switch (v) {
    WorkspaceView.board => BoardView(
      session: session,
      onStageSelected: () {
        _inspectStage = true;
        _showChat(to: SidePanel.inspector);
      },
      onOpenRequest: (id, {focus}) => tabs.openRequest(id, focus: focus),
      onOpenPlan: _openPlan,
      onOpenAssign: _openAssign,
      onOpenEnv: _openEnv,
      onOpenRun: _openRun,
      onAdopt: () => tabs.openView(WorkspaceView.adopt),
    ),
    WorkspaceView.adopt => AdoptView(
      session: session,
      onOpenBoard: () => tabs.openView(WorkspaceView.board),
      onOpenPlan: () => _openPlan(),
    ),
    WorkspaceView.requests => RequestsView(
      session: session,
      draft: intakeDraft,
      composerOpen: intakeOpen,
      clipboard: widget.clipboard,
      onOpenRequest: (id) => tabs.openRequest(id),
      onOpenSource: _openSource,
    ),
    WorkspaceView.plan => PlanView(
      session: session,
      onOpenRequest: (id) => tabs.openRequest(id),
      onOpenAssign: _openAssign,
      onOpenRun: _openRun,
    ),
    WorkspaceView.assign => AssignView(
      session: session,
      onOpenPlan: _openPlanAt,
      onOpenView: tabs.openView,
      onOpenEnv: _openEnv,
      onOpenRun: _openRun,
    ),
    WorkspaceView.env => EnvView(session: session, onOpenView: tabs.openView, onOpenAssign: _openAssign),
    WorkspaceView.run => RunView(session: session, onOpenPlan: _openPlanAt),
    WorkspaceView.roles => RolesView(session: session),
    WorkspaceView.activity => ActivityView(session: session),
    WorkspaceView.skills => SkillsView(session: session),
    WorkspaceView.capabilities => CapabilitiesView(session: session),
    WorkspaceView.toolchain => ToolchainView(session: session),
    WorkspaceView.rules => RulesView(session: session),
    WorkspaceView.settings => SettingsView(session: session, onOpenView: _openSetupView),
  };

  /// A checklist fix's view: a workspace view, or `projects` (back to the home screen).
  void _openSetupView(String view) {
    final v = setupWorkspaceView(view);
    if (v != null) {
      tabs.openView(v);
    } else if (view == 'projects') {
      Navigator.of(context).maybePop();
    }
  }

  Widget _body(BuildContext context) {
    final t = context.tokens;
    if (session.status == EngineStatus.exited) return EngineDown(session: session);
    if (session.status == EngineStatus.starting) {
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const NasaqMark(size: 48, loading: true),
            const SizedBox(height: NasaqSpace.s4),
            Text(context.s.engineStarting, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
          ],
        ),
      );
    }
    return LayoutBuilder(builder: (context, box) => _layoutFor(context, box.maxWidth));
  }

  Widget _layoutFor(BuildContext context, double width) {
    final t = context.tokens;
    final rtl = Directionality.of(context) == TextDirection.rtl;
    final onboarding = session.needsOnboarding;
    final railCollapsed = _layout.railCollapsed || width < narrowWorkspace;
    final railW = railCollapsed ? AppSettings.collapsedRailWidth : _layout.railWidth;
    const handle = 6.0;
    final room = width - railW - (railCollapsed ? 0 : handle);
    // Until a model is connected the side panel holds the provider form and stays open; every
    // tab (Toolchain, Settings, Roles, files…) works meanwhile.
    final wantChat = _layout.chatOpen || onboarding;
    var chatW = _layout.chatWidth.clamp(0.0, room - minEditorWidth - handle);
    final chatOnly = wantChat && chatW < AppSettings.minChatWidth;
    if (chatOnly) chatW = room;
    _chatShown = wantChat;

    final editor = EditorArea(
      tabs: tabs,
      viewLabel: (v) => viewLabel(context, v),
      buildView: _view,
      buildFile: (tab) => FilePreview(
        tab: tab,
        tabs: tabs,
        pdfViewer: widget.pdfViewer,
        onOpenPath: (p, {reveal = false}) => session.openPath(p, reveal: reveal),
        onOpenFile: (p) => tabs.openFile(p),
      ),
      buildRequest: (tab) => RequestDetailView(
        session: session,
        tab: tab,
        onOpenSource: _openSource,
        onOpenPlan: _openPlan,
        onOpenNode: _openPlanAt,
        onOpenGate: _openPipelineGate,
      ),
      buildSource: (tab) => SourceViewerView(session: session, tab: tab),
      onMenu: _tabMenu,
    );
    final row = Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Sidebar(
          session: session,
          tree: tree,
          active: tabs.activeView,
          activeFile: tabs.activePath,
          chatShown: _chatShown && panel == SidePanel.chat,
          collapsed: railCollapsed,
          canExpand: width >= narrowWorkspace,
          width: railW,
          onView: tabs.openView,
          onChat: _focusComposer,
          onToggle: () => _layout.railCollapsed = !_layout.railCollapsed,
          onOpenFile: (p, {pin = false}) => tabs.openFile(p, pin: pin),
          onFileMenu: (e, at) => _pathMenu(at, e.path, folder: e.isDir),
        ),
        if (!railCollapsed)
          ResizeHandle(
            // Dragging toward the main area widens the sidebar; in Arabic it is on the right.
            onDrag: (dx) => _layout.railWidth = _layout.railWidth + (rtl ? -dx : dx),
            onReset: () => _layout.railWidth = AppSettings.defaultRailWidth,
          ),
        if (!chatOnly) Expanded(child: editor),
        if (wantChat) ...[
          if (!chatOnly)
            ResizeHandle(
              onDrag: (dx) => _layout.chatWidth = _layout.chatWidth + (rtl ? dx : -dx),
              onReset: () => _layout.chatWidth = AppSettings.defaultChatWidth,
            ),
          _sized(
            chatOnly ? null : chatW,
            onboarding
                ? ColoredBox(
                    color: t.bg,
                    child: Onboarding(session: session),
                  )
                : ChatPanel(
                    session: session,
                    draft: draft,
                    composerFocus: composerFocus,
                    clipboard: widget.clipboard,
                    panel: panel,
                    onPanel: (p) => setState(() => panel = p),
                    onClose: () => _layout.chatOpen = false,
                    stageInspector: _inspectStage && tabs.activeView == WorkspaceView.board,
                  ),
          ),
        ],
      ],
    );
    final body = row;
    if (onboarding) return body;
    return DropTarget(
      onDragEntered: (_) => setState(() => _dragging = true),
      onDragExited: (_) => setState(() => _dragging = false),
      onDragDone: (d) {
        setState(() => _dragging = false);
        final paths = [for (final f in d.files) f.path];
        // With the new request's composer on screen, files go to the request; otherwise to the chat.
        if (_intakeComposerShown) return intakeDraft.addPaths(paths);
        draft.addPaths(paths);
        _focusComposer();
      },
      child: Stack(
        children: [
          body,
          if (_dragging) const Positioned.fill(child: _DropOverlay()),
        ],
      ),
    );
  }

  /// [child] [width] wide, or filling the rest of the row when [width] is null.
  static Widget _sized(double? width, Widget child) =>
      width == null ? Expanded(child: child) : SizedBox(width: width, child: child);
}

/// A popup menu row: the action and its key, if any.
class _MenuRow extends StatelessWidget {
  const _MenuRow(this.label, [this.keys]);
  final String label;
  final String? keys;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: 220,
    child: Row(
      children: [
        Expanded(child: Text(label)),
        if (keys != null) MonoText(keys!, color: context.tokens.textSubtle, size: 12),
      ],
    ),
  );
}

/// The left sidebar: Chat and the workspace views, then the project's files. Collapses to icons.
class _Sidebar extends StatelessWidget {
  const _Sidebar({
    required this.session,
    required this.tree,
    required this.active,
    required this.activeFile,
    required this.chatShown,
    required this.collapsed,
    required this.canExpand,
    required this.width,
    required this.onView,
    required this.onChat,
    required this.onToggle,
    required this.onOpenFile,
    required this.onFileMenu,
  });
  final WorkspaceSession session;
  final FileTree tree;
  final WorkspaceView? active;
  final String? activeFile;
  final bool chatShown, collapsed, canExpand;
  final double width;
  final ValueChanged<WorkspaceView> onView;
  final VoidCallback onChat, onToggle;
  final void Function(String path, {bool pin}) onOpenFile;
  final void Function(DirEntry entry, Offset at) onFileMenu;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Container(
      width: width,
      decoration: BoxDecoration(
        color: t.surface,
        border: BorderDirectional(end: BorderSide(color: t.border)),
      ),
      padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
      child: LayoutBuilder(
        builder: (context, box) {
          final railMax = box.maxHeight.isFinite ? math.max(box.maxHeight / 2, box.maxHeight - 300) : double.infinity;
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2),
                child: Align(
                  alignment: collapsed ? Alignment.center : AlignmentDirectional.centerEnd,
                  child: IconButton(
                    key: const ValueKey('toggle-sidebar'),
                    tooltip: collapsed ? s.expandSidebar : s.collapseSidebar,
                    onPressed: canExpand || !collapsed ? onToggle : null,
                    icon: Transform.flip(
                      flipX: Directionality.of(context) == TextDirection.rtl,
                      child: NasaqIcon('sidebar', size: 18, color: canExpand ? t.textMuted : t.textSubtle),
                    ),
                  ),
                ),
              ),
              // The views scroll on their own when the window is short, so the files keep at least
              // half of the sidebar.
              Flexible(
                flex: collapsed ? 1 : 0,
                child: ConstrainedBox(
                  constraints: BoxConstraints(maxHeight: collapsed ? double.infinity : railMax),
                  child: SingleChildScrollView(
                    key: const ValueKey('rail-views'),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Padding(
                          padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2),
                          child: _RailItem(
                            key: const ValueKey('rail-chat'),
                            icon: 'agent',
                            label: s.chat,
                            selected: false,
                            open: chatShown,
                            compact: collapsed,
                            onTap: onChat,
                          ),
                        ),
                        for (final v in WorkspaceView.values)
                          if (v != WorkspaceView.adopt || session.existing.needsAdoption || active == v)
                            Padding(
                              padding: const EdgeInsets.only(left: NasaqSpace.s2, right: NasaqSpace.s2, top: 2),
                              child: Builder(
                                builder: (context) {
                                  final (icon, label) = viewLabel(context, v);
                                  return _RailItem(
                                    key: ValueKey('rail-${v.name}'),
                                    icon: icon,
                                    label: label,
                                    selected: active == v,
                                    compact: collapsed,
                                    onTap: () => onView(v),
                                  );
                                },
                              ),
                            ),
                      ],
                    ),
                  ),
                ),
              ),
              const SizedBox(height: NasaqSpace.s3),
              if (collapsed)
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2),
                  child: _RailItem(
                    key: const ValueKey('rail-files'),
                    icon: 'folder',
                    label: s.files,
                    selected: false,
                    compact: true,
                    onTap: canExpand ? onToggle : () {},
                  ),
                )
              else ...[
                Divider(height: 1, color: t.border),
                Padding(
                  padding: const EdgeInsetsDirectional.only(
                    start: NasaqSpace.s4,
                    end: NasaqSpace.s1,
                    top: NasaqSpace.s1,
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          s.files.toUpperCase(),
                          style: context.text.labelSmall?.copyWith(color: t.textSubtle, letterSpacing: 0.6),
                        ),
                      ),
                      IconButton(
                        key: const ValueKey('files-refresh'),
                        tooltip: s.refreshFiles,
                        visualDensity: VisualDensity.compact,
                        onPressed: tree.refresh,
                        icon: NasaqIcon('runs', size: 15, color: t.textMuted),
                      ),
                      IconButton(
                        key: const ValueKey('files-collapse'),
                        tooltip: s.collapseAll,
                        visualDensity: VisualDensity.compact,
                        onPressed: tree.collapseAll,
                        icon: NasaqIcon('minus', size: 15, color: t.textMuted),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  child: FileExplorer(tree: tree, selected: activeFile, onOpen: onOpenFile, onContextMenu: onFileMenu),
                ),
              ],
            ],
          );
        },
      ),
    );
  }
}

class _RailItem extends StatelessWidget {
  const _RailItem({
    super.key,
    required this.icon,
    required this.label,
    required this.selected,
    required this.onTap,
    this.compact = false,
    this.open = false,
  });
  final String icon, label;
  final bool selected, compact;

  /// Shown elsewhere (the chat in its sidebar): the icon is tinted, without the selected fill,
  /// so only the tab in front looks selected.
  final bool open;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final color = selected || open ? t.onPrimarySoft : t.textMuted;
    return Material(
      color: selected ? t.primarySoft : Colors.transparent,
      borderRadius: BorderRadius.circular(NasaqRadius.sm),
      child: InkWell(
        borderRadius: BorderRadius.circular(NasaqRadius.sm),
        onTap: onTap,
        child: compact
            ? Tooltip(
                message: label,
                child: SizedBox(
                  height: 36,
                  child: Center(child: NasaqIcon(icon, size: 18, color: color)),
                ),
              )
            : Container(
                height: 36,
                padding: const EdgeInsetsDirectional.symmetric(horizontal: NasaqSpace.s3),
                child: Row(
                  children: [
                    NasaqIcon(icon, size: 18, color: color),
                    const SizedBox(width: NasaqSpace.s3),
                    Flexible(
                      child: Text(
                        label,
                        overflow: TextOverflow.ellipsis,
                        style: context.text.labelMedium?.copyWith(color: selected ? t.text : t.textMuted),
                      ),
                    ),
                  ],
                ),
              ),
      ),
    );
  }
}

/// Shown over the workspace while files are dragged in.
class _DropOverlay extends StatelessWidget {
  const _DropOverlay();

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    return IgnorePointer(
      child: Container(
        color: t.bg.withValues(alpha: 0.85),
        padding: const EdgeInsets.all(NasaqSpace.s6),
        child: Container(
          decoration: BoxDecoration(
            color: t.primarySoft.withValues(alpha: 0.5),
            borderRadius: BorderRadius.circular(NasaqRadius.lg),
            border: Border.all(color: t.focus, width: 2),
          ),
          alignment: Alignment.center,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              NasaqIcon('upload', size: 40, color: t.onPrimarySoft),
              const SizedBox(height: NasaqSpace.s3),
              Text(s.dropFiles, style: context.text.titleMedium),
              const SizedBox(height: NasaqSpace.s1),
              SizedBox(
                width: 420,
                child: Text(
                  s.dropFilesLead,
                  textAlign: TextAlign.center,
                  style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// A thin vertical bar between panels: drag to resize, double-click to reset.
class ResizeHandle extends StatefulWidget {
  const ResizeHandle({super.key, required this.onDrag, required this.onReset});
  final ValueChanged<double> onDrag;
  final VoidCallback onReset;

  @override
  State<ResizeHandle> createState() => _ResizeHandleState();
}

class _ResizeHandleState extends State<ResizeHandle> {
  bool _hot = false;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Tooltip(
      message: context.s.resizeHint,
      waitDuration: const Duration(seconds: 1),
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeColumn,
        onEnter: (_) => setState(() => _hot = true),
        onExit: (_) => setState(() => _hot = false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onHorizontalDragUpdate: (d) => widget.onDrag(d.delta.dx),
          onDoubleTap: widget.onReset,
          child: SizedBox(
            width: 6,
            child: Center(
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 120),
                // The panels draw their own border; the handle shows only while hovered.
                width: 2,
                color: _hot ? t.focus : Colors.transparent,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
