import 'dart:async';
import 'dart:ui';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../app.dart';
import '../../brand/nasaq_theme.dart';
import '../../engine/engine_process.dart';
import '../../engine/projects_cli.dart';
import '../../state/settings.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'activity_view.dart';
import 'chat_view.dart';
import 'composer.dart';
import 'engine_down.dart';
import 'inspector.dart';
import 'onboarding.dart';
import 'settings_view.dart';
import 'skills_view.dart';
import 'top_bar.dart';

/// The workspace's left-rail destinations.
enum WorkspaceTab { chat, activity, skills, settings }

/// One open project: starts `nasaq serve --stdio -C <folder>` and owns its session.
class WorkspaceScreen extends StatefulWidget {
  const WorkspaceScreen({super.key, required this.project, this.session});
  final Project project;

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
  WorkspaceTab tab = WorkspaceTab.chat;
  bool inspectorOpen = true;
  Timer? _poll;
  StreamSubscription<String>? _notices;
  late final AppLifecycleListener _lifecycle;
  AppSettings? _settings;

  @override
  void initState() {
    super.initState();
    _notices = session.notices.listen((m) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(m)));
    });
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
    _poll?.cancel();
    _notices?.cancel();
    _lifecycle.dispose();
    composerFocus.dispose();
    session.dispose();
    super.dispose();
  }

  void _select(WorkspaceTab t) {
    setState(() => tab = t);
    _poll?.cancel();
    _poll = null;
    switch (t) {
      case WorkspaceTab.activity:
        session.pollEvents();
        _poll = Timer.periodic(const Duration(seconds: 1), (_) => session.pollEvents());
      case WorkspaceTab.skills:
        session.refreshSkills();
      case WorkspaceTab.settings:
        session.refreshProviders();
      case WorkspaceTab.chat:
        session.refreshConversations();
    }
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
            listenable: session,
            builder: (context, _) => Column(
              children: [
                TopBar(
                  session: session,
                  inspectorOpen: inspectorOpen,
                  onToggleInspector: () => setState(() => inspectorOpen = !inspectorOpen),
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
                  Composer(session: session, focusNode: composerFocus),
                ],
              )
            : Onboarding(session: session),
      WorkspaceTab.activity => ActivityView(session: session),
      WorkspaceTab.skills => SkillsView(session: session),
      WorkspaceTab.settings => SettingsView(session: session),
    };
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Rail(selected: tab, onSelect: _select),
        Expanded(
          child: ColoredBox(color: t.bg, child: main),
        ),
        if (inspectorOpen && tab == WorkspaceTab.chat && !session.needsOnboarding)
          Inspector(session: session, onClose: () => setState(() => inspectorOpen = false)),
      ],
    );
  }
}

class _Rail extends StatelessWidget {
  const _Rail({required this.selected, required this.onSelect});
  final WorkspaceTab selected;
  final ValueChanged<WorkspaceTab> onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final items = [
      (WorkspaceTab.chat, 'agent', s.chat),
      (WorkspaceTab.activity, 'runs', s.activity),
      (WorkspaceTab.skills, 'sparkle', s.skills),
      (WorkspaceTab.settings, 'settings', s.settings),
    ];
    return Container(
      width: 200,
      decoration: BoxDecoration(
        color: t.surface,
        border: BorderDirectional(end: BorderSide(color: t.border)),
      ),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      child: Column(
        children: [
          for (final (tab, icon, label) in items)
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
              child: _RailItem(icon: icon, label: label, selected: tab == selected, onTap: () => onSelect(tab)),
            ),
        ],
      ),
    );
  }
}

class _RailItem extends StatelessWidget {
  const _RailItem({required this.icon, required this.label, required this.selected, required this.onTap});
  final String icon, label;
  final bool selected;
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
        child: Container(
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
