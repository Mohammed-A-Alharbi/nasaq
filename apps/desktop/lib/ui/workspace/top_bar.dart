import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart' show RunNotice;
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'mode.dart';
import 'notifications_view.dart';

/// Logo · project ▾ · mode badge · model ▾ · notifications · state dot · chat toggle.
class TopBar extends StatelessWidget {
  const TopBar({
    super.key,
    required this.session,
    required this.chatOpen,
    required this.onToggleChat,
    required this.onOpenSettings,
    this.onOpenNotice,
  });
  final WorkspaceSession session;
  final bool chatOpen;
  final VoidCallback onToggleChat, onOpenSettings;

  /// Goes to what a run's notice is about (M11).
  final ValueChanged<RunNotice>? onOpenNotice;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final running = session.status == EngineStatus.running;
    return Container(
      height: 60,
      padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s4, end: NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.bg,
        border: Border(bottom: BorderSide(color: t.border)),
      ),
      child: Row(
        children: [
          Tooltip(
            message: s.allProjects,
            child: InkWell(
              borderRadius: BorderRadius.circular(NasaqRadius.sm),
              onTap: () => Navigator.of(context).maybePop(),
              child: const Padding(padding: EdgeInsets.all(NasaqSpace.s1), child: NasaqMark(size: 30)),
            ),
          ),
          const SizedBox(width: NasaqSpace.s2),
          // The project, mode and model give way (ellipsis) in a narrow window.
          Expanded(
            child: Row(
              children: [
                Flexible(
                  child: _Menu<String>(
                    label: Flexible(
                      child: Text(
                        session.projectName,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: context.text.titleSmall,
                      ),
                    ),
                    items: [(s.allProjects, 'back')],
                    onSelected: (_) => Navigator.of(context).maybePop(),
                  ),
                ),
                if (running) ...[
                  const SizedBox(width: NasaqSpace.s2),
                  _ModeBadge(session: session),
                  const SizedBox(width: NasaqSpace.s1),
                  Flexible(
                    child: _ModelMenu(session: session, onOpenSettings: onOpenSettings),
                  ),
                ],
              ],
            ),
          ),
          if (onOpenNotice != null) ...[
            NotificationsButton(model: session.notifications, onOpen: onOpenNotice!, onOpenSettings: onOpenSettings),
            const SizedBox(width: NasaqSpace.s1),
          ],
          StateIndicator(state: session.workState),
          const SizedBox(width: NasaqSpace.s2),
          IconButton(
            key: const ValueKey('toggle-chat'),
            tooltip: chatOpen ? s.hideChat : s.showChat,
            onPressed: onToggleChat,
            icon: Transform.flip(
              flipX: Directionality.of(context) == TextDirection.ltr,
              child: NasaqIcon('sidebar', color: chatOpen ? t.text : t.textMuted),
            ),
          ),
        ],
      ),
    );
  }
}

/// The state dot and word: idle, working (the live dot), needs you, failed.
class StateIndicator extends StatelessWidget {
  const StateIndicator({super.key, required this.state});
  final WorkState state;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final (color, label) = switch (state) {
      WorkState.idle => (t.textSubtle, s.stateIdle),
      WorkState.working => (t.dot, s.stateWorking),
      WorkState.needsYou => (t.warning, s.stateNeedsYou),
      WorkState.failed => (t.danger, s.stateFailed),
    };
    return Container(
      padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s1, end: NasaqSpace.s3, top: 2, bottom: 2),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.pill),
        border: Border.all(color: t.border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          LiveDot(size: 8, color: color, live: state == WorkState.working),
          Text(label, style: context.text.labelMedium?.copyWith(color: state == WorkState.idle ? t.textMuted : color)),
        ],
      ),
    );
  }
}

class _ModeBadge extends StatelessWidget {
  const _ModeBadge({required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final color = modeColor(context, session.mode);
    return PopupMenuButton<String>(
      tooltip: context.s.permissionMode,
      onSelected: (m) => chooseMode(context, session, m),
      itemBuilder: (context) => [
        for (final m in session.modes)
          PopupMenuItem(
            value: m,
            child: SizedBox(
              width: 300,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  MonoText(m, color: modeColor(context, m), weight: FontWeight.w500),
                  Text(context.s.modeExplain(m), style: context.text.bodySmall),
                ],
              ),
            ),
          ),
      ],
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s1),
        decoration: BoxDecoration(
          color: session.mode == 'bypass' ? t.dangerSoft : t.primarySoft,
          borderRadius: BorderRadius.circular(NasaqRadius.pill),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (session.mode == 'bypass') ...[NasaqIcon('warning', size: 14, color: color), const SizedBox(width: 4)],
            MonoText(session.mode, color: color, size: 12, weight: FontWeight.w500),
            const SizedBox(width: 2),
            NasaqIcon('chevron-down', size: 14, color: color),
          ],
        ),
      ),
    );
  }
}

class _ModelMenu extends StatelessWidget {
  const _ModelMenu({required this.session, required this.onOpenSettings});
  final WorkspaceSession session;
  final VoidCallback onOpenSettings;

  Future<void> _open(BuildContext context) async {
    final box = context.findRenderObject() as RenderBox;
    final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
    final at = box.localToGlobal(Offset(0, box.size.height), ancestor: overlay);
    if (session.models.isEmpty) await session.refreshModels(provider: session.provider);
    if (!context.mounted) return;
    final s = context.s;
    final choice = await showMenu<String>(
      context: context,
      position: RelativeRect.fromLTRB(at.dx, at.dy, overlay.size.width - at.dx, 0),
      constraints: const BoxConstraints(maxHeight: 420, minWidth: 260),
      items: [
        for (final m in session.models)
          PopupMenuItem(
            value: m,
            height: 36,
            child: Row(
              children: [
                Expanded(
                  child: MonoText(
                    m,
                    maxLines: 1,
                    color: m == session.model ? context.tokens.text : context.tokens.textMuted,
                  ),
                ),
                if (m == session.model) NasaqIcon('check', size: 16, color: context.tokens.success),
              ],
            ),
          ),
        PopupMenuItem(value: '\u0000settings', child: Text(s.settings)),
      ],
    );
    if (choice == null) return;
    if (choice == '\u0000settings') return onOpenSettings();
    await session.setModel(choice, provider: session.modelsProvider ?? session.provider);
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Builder(
      builder: (context) => TextButton(
        style: TextButton.styleFrom(
          minimumSize: const Size(0, 32),
          padding: const EdgeInsets.symmetric(horizontal: 10),
        ),
        onPressed: () => _open(context),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Flexible(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 240),
                child: MonoText(session.model ?? context.s.noModel, color: t.textMuted, size: 12, maxLines: 1),
              ),
            ),
            const SizedBox(width: 2),
            NasaqIcon('chevron-down', size: 14, color: t.textMuted),
          ],
        ),
      ),
    );
  }
}

class _Menu<T> extends StatelessWidget {
  const _Menu({required this.label, required this.items, required this.onSelected});
  final Widget label;
  final List<(String, T)> items;
  final ValueChanged<T> onSelected;

  @override
  Widget build(BuildContext context) => PopupMenuButton<T>(
    tooltip: '',
    onSelected: onSelected,
    itemBuilder: (_) => [for (final (l, v) in items) PopupMenuItem(value: v, child: Text(l))],
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: NasaqSpace.s1),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          label,
          const SizedBox(width: 4),
          NasaqIcon('chevron-down', size: 16, color: context.tokens.textMuted),
        ],
      ),
    ),
  );
}
