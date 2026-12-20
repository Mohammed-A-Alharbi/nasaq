import 'dart:async';
import 'dart:ui';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../app.dart';
import '../../brand/nasaq_theme.dart';
import '../../engine/engine_process.dart';
import '../../engine/projects_cli.dart';
import '../../state/draft.dart';
import '../../state/settings.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart';
import '../widgets/nasaq_icon.dart';
import 'activity_view.dart';
import 'board_view.dart';
import 'chat_view.dart';
import 'composer.dart';
import 'engine_down.dart';
import 'inspector.dart';
import 'onboarding.dart';
import 'roles_view.dart';
import 'rules_view.dart';
import 'settings_view.dart';
import 'skills_view.dart';
import 'top_bar.dart';

/// The workspace's left-rail destinations.
enum WorkspaceTab { chat, board, roles, activity, skills, rules, settings }

/// One open project: starts `nasaq serve --stdio -C <folder>` and owns its session.
class WorkspaceScreen extends StatefulWidget {
  const WorkspaceScreen({super.key, required this.project, this.session, this.clipboard});
  final Project project;

  /// Reads the clipboard for pastes; tests replace it.
  final ClipboardReader? clipboard;

  /// A ready-made session (tests); otherwise one with a real engine process.
  final WorkspaceSession? session;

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
      );
  final composerFocus = FocusNode(debugLabel: 'composer');
  final draft = Draft();
  WorkspaceTab tab = WorkspaceTab.chat;
  bool _dragging = false;

  /// Sidebar sizes live in the app settings; tests without them use these defaults.
  late final AppSettings _layout = _settings ?? AppSettings();
  bool get inspectorOpen => _layout.inspectorOpen;
  StreamSubscription<String>? _notices;
  StreamSubscription<WorkspaceAlert>? _alerts;

  /// The alert toast on screen, and the tab its action opens.
  ScaffoldFeatureController<SnackBar, SnackBarClosedReason>? _alertToast;
  WorkspaceTab? _alertTarget;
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
    session.addListener(_closeAnsweredApproval);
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
    session.removeListener(_closeAnsweredApproval);
    _notices?.cancel();
    _alerts?.cancel();
    _lifecycle.dispose();
    composerFocus.dispose();
    draft.dispose();
    session.dispose();
    super.dispose();
  }

  void _select(WorkspaceTab t) {
    final was = tab;
    setState(() => tab = t);
    if (t == _alertTarget) _closeAlertToast();
    if (was == WorkspaceTab.activity && t != WorkspaceTab.activity) session.unwatchEvents();
    if (was == WorkspaceTab.board && t != WorkspaceTab.board) session.saveLayoutNow();
    switch (t) {
      case WorkspaceTab.board:
        session.refreshStages();
        session.loadLayout();
      case WorkspaceTab.roles:
        session.refreshRoles();
        session.loadReachableModels();
      case WorkspaceTab.activity:
        if (was != WorkspaceTab.activity) session.watchEvents();
      case WorkspaceTab.skills:
        session.refreshSkills();
      case WorkspaceTab.rules:
        session.refreshRules();
      case WorkspaceTab.settings:
        session.refreshProviders();
      case WorkspaceTab.chat:
        session.refreshConversations();
    }
  }

  /// A toast for an approval or a finished request or stage run, when its tab isn't showing.
  void _onAlert(WorkspaceAlert a) {
    if (!mounted) return;
    final s = context.s;
    final t = context.tokens;
    final (target, text, lasting, tone) = switch (a) {
      ApprovalAlert(:final tool, :final subject) => (
        WorkspaceTab.chat,
        s.alertApproval(tool, subject),
        true,
        t.warning,
      ),
      RequestAlert(outcome: 'completed') => (WorkspaceTab.chat, s.alertRequestDone, false, t.success),
      RequestAlert(outcome: 'stopped') => (WorkspaceTab.chat, s.alertRequestStopped, false, t.textMuted),
      RequestAlert(:final error) => (WorkspaceTab.chat, s.alertRequestFailed(error), true, t.danger),
      StageAlert(:final title, :final status) => (
        WorkspaceTab.board,
        s.alertStage(title, stageStatusLabel(s, status)),
        status != StageStatus.done,
        status == StageStatus.done
            ? t.success
            : status == StageStatus.failed
            ? t.danger
            : t.warning,
      ),
    };
    if (tab == target || session.needsOnboarding) return;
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
          label: target == WorkspaceTab.board ? s.openBoard : s.openChat,
          onPressed: () => _select(target),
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
    if (tab != WorkspaceTab.chat) _select(WorkspaceTab.chat);
    composerFocus.requestFocus();
  }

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
      },
      child: Focus(
        autofocus: true,
        child: Scaffold(
          body: ListenableBuilder(
            listenable: Listenable.merge([session, _layout]),
            builder: (context, _) => Column(
              children: [
                TopBar(
                  session: session,
                  inspectorOpen: inspectorOpen,
                  onToggleInspector: () => _layout.inspectorOpen = !inspectorOpen,
                  onOpenSettings: () => _select(WorkspaceTab.settings),
                ),
                Expanded(child: _body(context)),
              ],
            ),
          ),
        ),
      ),
    );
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
    final main = switch (tab) {
      WorkspaceTab.chat =>
        !session.needsOnboarding
            ? Column(
                children: [
                  Expanded(
                    child: ChatView(session: session, onSuggest: _focusComposer),
                  ),
                  Composer(session: session, draft: draft, focusNode: composerFocus, clipboard: widget.clipboard),
                ],
              )
            : Onboarding(session: session),
      WorkspaceTab.board => BoardView(session: session, onStageSelected: () => _layout.inspectorOpen = true),
      WorkspaceTab.roles => RolesView(session: session),
      WorkspaceTab.activity => ActivityView(session: session),
      WorkspaceTab.skills => SkillsView(session: session),
      WorkspaceTab.rules => RulesView(session: session),
      WorkspaceTab.settings => SettingsView(session: session),
    };
    final rtl = Directionality.of(context) == TextDirection.rtl;
    final showInspector =
        inspectorOpen && (tab == WorkspaceTab.chat || tab == WorkspaceTab.board) && !session.needsOnboarding;
    final row = Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Rail(
          session: session,
          selected: tab,
          onSelect: _select,
          collapsed: _layout.railCollapsed,
          width: _layout.railWidth,
          onToggle: () => _layout.railCollapsed = !_layout.railCollapsed,
          onResume: (id) {
            if (tab != WorkspaceTab.chat) _select(WorkspaceTab.chat);
            session.resume(id);
          },
        ),
        if (!_layout.railCollapsed)
          ResizeHandle(
            // Dragging toward the main area widens the rail; in Arabic the rail is on the right.
            onDrag: (dx) => _layout.railWidth = _layout.railWidth + (rtl ? -dx : dx),
            onReset: () => _layout.railWidth = AppSettings.defaultRailWidth,
          ),
        Expanded(
          child: ColoredBox(color: t.bg, child: main),
        ),
        if (showInspector) ...[
          ResizeHandle(
            onDrag: (dx) => _layout.inspectorWidth = _layout.inspectorWidth + (rtl ? dx : -dx),
            onReset: () => _layout.inspectorWidth = AppSettings.defaultInspectorWidth,
          ),
          if (tab == WorkspaceTab.board)
            StageInspector(
              session: session,
              width: _layout.inspectorWidth,
              onClose: () => _layout.inspectorOpen = false,
            )
          else
            Inspector(session: session, width: _layout.inspectorWidth, onClose: () => _layout.inspectorOpen = false),
        ],
      ],
    );
    if (session.needsOnboarding) return row;
    return DropTarget(
      onDragEntered: (_) => setState(() => _dragging = true),
      onDragExited: (_) => setState(() => _dragging = false),
      onDragDone: (d) {
        setState(() => _dragging = false);
        draft.addPaths([for (final f in d.files) f.path]);
        _focusComposer();
      },
      child: Stack(
        children: [
          row,
          if (_dragging) const Positioned.fill(child: _DropOverlay()),
        ],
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

class _Rail extends StatelessWidget {
  const _Rail({
    required this.session,
    required this.selected,
    required this.onSelect,
    required this.collapsed,
    required this.width,
    required this.onToggle,
    required this.onResume,
  });
  final WorkspaceSession session;
  final WorkspaceTab selected;
  final ValueChanged<WorkspaceTab> onSelect;
  final bool collapsed;
  final double width;
  final VoidCallback onToggle;
  final ValueChanged<String> onResume;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final items = [
      (WorkspaceTab.chat, 'agent', s.chat),
      (WorkspaceTab.board, 'route', s.board),
      (WorkspaceTab.roles, 'users', s.roles),
      (WorkspaceTab.activity, 'runs', s.activity),
      (WorkspaceTab.skills, 'sparkle', s.skills),
      (WorkspaceTab.rules, 'shield', s.rules),
      (WorkspaceTab.settings, 'settings', s.settings),
    ];
    final recent = session.conversations.take(12).toList();
    return Container(
      width: collapsed ? AppSettings.collapsedRailWidth : width,
      decoration: BoxDecoration(
        color: t.surface,
        border: BorderDirectional(end: BorderSide(color: t.border)),
      ),
      padding: const EdgeInsets.all(NasaqSpace.s2),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Align(
            alignment: collapsed ? Alignment.center : AlignmentDirectional.centerEnd,
            child: IconButton(
              tooltip: collapsed ? s.expandSidebar : s.collapseSidebar,
              onPressed: onToggle,
              icon: Transform.flip(
                flipX: Directionality.of(context) == TextDirection.rtl,
                child: NasaqIcon('sidebar', size: 18, color: t.textMuted),
              ),
            ),
          ),
          const SizedBox(height: NasaqSpace.s1),
          for (final (tab, icon, label) in items)
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
              child: _RailItem(
                icon: icon,
                label: label,
                selected: tab == selected,
                compact: collapsed,
                onTap: () => onSelect(tab),
              ),
            ),
          if (!collapsed) ...[
            const SizedBox(height: NasaqSpace.s4),
            Padding(
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s3, end: NasaqSpace.s1),
              child: Row(
                children: [
                  Expanded(
                    child: Text(s.recent, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
                  ),
                  IconButton(
                    tooltip: s.newConversation,
                    onPressed: () {
                      session.newConversation();
                      onSelect(WorkspaceTab.chat);
                    },
                    icon: NasaqIcon('plus', size: 16, color: t.textMuted),
                  ),
                ],
              ),
            ),
            Expanded(
              child: recent.isEmpty
                  ? Padding(
                      padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s3),
                      child: Text(s.noConversations, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
                    )
                  : ListView(
                      children: [
                        for (final c in recent)
                          _RecentItem(
                            title: c.title.isEmpty ? c.id : c.title,
                            selected: c.id == session.conversation,
                            onTap: () => onResume(c.id),
                          ),
                      ],
                    ),
            ),
          ],
        ],
      ),
    );
  }
}

class _RecentItem extends StatelessWidget {
  const _RecentItem({required this.title, required this.selected, required this.onTap});
  final String title;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Material(
      color: selected ? t.raised : Colors.transparent,
      borderRadius: BorderRadius.circular(NasaqRadius.sm),
      child: InkWell(
        borderRadius: BorderRadius.circular(NasaqRadius.sm),
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
          child: Text(
            title,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            textDirection: directionOf(title, Directionality.of(context)),
            style: context.text.bodySmall?.copyWith(color: selected ? t.text : t.textMuted),
          ),
        ),
      ),
    );
  }
}

class _RailItem extends StatelessWidget {
  const _RailItem({
    required this.icon,
    required this.label,
    required this.selected,
    required this.onTap,
    this.compact = false,
  });
  final String icon, label;
  final bool selected, compact;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final color = selected ? t.onPrimarySoft : t.textMuted;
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
                  height: 40,
                  child: Center(child: NasaqIcon(icon, color: color)),
                ),
              )
            : Container(
                height: 40,
                padding: const EdgeInsetsDirectional.symmetric(horizontal: NasaqSpace.s3),
                child: Row(
                  children: [
                    NasaqIcon(icon, color: color),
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
