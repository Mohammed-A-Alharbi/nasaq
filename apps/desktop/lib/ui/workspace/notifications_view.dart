import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../l10n/strings.dart';
import '../../state/notifications_model.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'existing_widgets.dart' show startAlign;
import 'intake_widgets.dart' show agoUnix;

// The notices runs send when they need a person (M11, `run_notice`): a bell in the top bar with
// the unread count, and the list under it. Each notice leads to its item in the Run view. Whether
// the OS showed it is the engine's word (`os`); the list shows every notice either way.

/// [n]'s headline in the app's language, from its kind, source, run and brick (never its English
/// title).
String noticeHeadline(S s, RunNotice n) =>
    n.kind == 'failed' && n.ofDelivery ? s.deliveryNoticeFailed(n.run) : s.noticeHeadline(n.kind, n.run, n.brick);

/// The icon of a notice of [kind].
String noticeIcon(String kind) => switch (kind) {
  'gate' || 'approval' => 'help',
  'review' => 'eye',
  'budget' => 'wallet',
  'blocked' || 'failed' => 'error',
  'paused' => 'pause',
  'review_day' => 'clock',
  'delivery' => 'share',
  'finished' => 'success',
  _ => 'bell',
};

/// The tone of a notice of [kind].
Color noticeTone(BuildContext context, String kind) {
  final t = context.tokens;
  return switch (kind) {
    'blocked' || 'failed' => t.danger,
    'finished' => t.success,
    'review_day' || 'paused' || 'budget' => t.warning,
    _ => t.info,
  };
}

/// The bell with the unread count; opens the list.
class NotificationsButton extends StatefulWidget {
  const NotificationsButton({super.key, required this.model, required this.onOpen, this.onOpenSettings});
  final NotificationsModel model;

  /// Goes to the notice's item.
  final ValueChanged<RunNotice> onOpen;

  /// Opens the notification settings.
  final VoidCallback? onOpenSettings;

  @override
  State<NotificationsButton> createState() => _NotificationsButtonState();
}

class _NotificationsButtonState extends State<NotificationsButton> {
  final _menu = MenuController();

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return ListenableBuilder(
      listenable: widget.model,
      builder: (context, _) {
        final unread = widget.model.unreadCount;
        return MenuAnchor(
          controller: _menu,
          alignmentOffset: const Offset(0, NasaqSpace.s1),
          style: MenuStyle(
            padding: const WidgetStatePropertyAll(EdgeInsets.zero),
            backgroundColor: WidgetStatePropertyAll(t.surface),
            shape: WidgetStatePropertyAll(
              RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(NasaqRadius.lg),
                side: BorderSide(color: t.border),
              ),
            ),
          ),
          menuChildren: [
            NotificationsPanel(
              model: widget.model,
              onOpen: (n) {
                _menu.close();
                widget.onOpen(n);
              },
              onOpenSettings: widget.onOpenSettings == null
                  ? null
                  : () {
                      _menu.close();
                      widget.onOpenSettings!();
                    },
            ),
          ],
          builder: (context, controller, _) => IconButton(
            key: const ValueKey('notifications-bell'),
            tooltip: s.notificationsTooltip(unread),
            onPressed: () => controller.isOpen ? controller.close() : controller.open(),
            icon: Stack(
              clipBehavior: Clip.none,
              children: [
                NasaqIcon('bell', color: unread > 0 ? t.text : t.textMuted),
                if (unread > 0)
                  PositionedDirectional(
                    top: -6,
                    end: -8,
                    child: Container(
                      key: const ValueKey('notifications-badge'),
                      constraints: const BoxConstraints(minWidth: 16),
                      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
                      decoration: BoxDecoration(
                        color: t.warning,
                        borderRadius: BorderRadius.circular(NasaqRadius.pill),
                      ),
                      child: Text(
                        unread > 99 ? '99+' : '$unread',
                        textAlign: TextAlign.center,
                        style: context.text.labelSmall?.copyWith(color: t.bg, fontWeight: FontWeight.w600),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        );
      },
    );
  }
}

/// The notices, newest first: what needs you (in your language), the run's own words, when, and
/// whether your desktop showed it. Unread ones are marked; opening one marks it read.
class NotificationsPanel extends StatelessWidget {
  const NotificationsPanel({super.key, required this.model, required this.onOpen, this.onOpenSettings});
  final NotificationsModel model;
  final ValueChanged<RunNotice> onOpen;
  final VoidCallback? onOpenSettings;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return ListenableBuilder(
      listenable: model,
      builder: (context, _) {
        final items = model.items;
        return SizedBox(
          key: const ValueKey('notifications-panel'),
          width: 400,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(
                  NasaqSpace.s4,
                  NasaqSpace.s3,
                  NasaqSpace.s2,
                  NasaqSpace.s2,
                ),
                child: Row(
                  children: [
                    Expanded(child: Text(s.notificationsTitle, style: context.text.titleSmall)),
                    if (model.unreadCount > 0)
                      TextButton(
                        key: const ValueKey('notifications-read-all'),
                        onPressed: model.markAllRead,
                        child: Text(s.markAllRead),
                      ),
                  ],
                ),
              ),
              Divider(height: 1, color: t.border),
              if (items.isEmpty)
                Padding(
                  key: const ValueKey('notifications-empty'),
                  padding: const EdgeInsets.all(NasaqSpace.s4),
                  child: Text(s.noNotifications, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                )
              else
                ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 420),
                  child: SingleChildScrollView(
                    primary: false,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        for (final (i, n) in items.indexed)
                          NoticeRow(
                            key: ValueKey('notice-$i'),
                            notice: n,
                            unread: model.isUnread(n),
                            onTap: () {
                              model.markRead(n);
                              onOpen(n);
                            },
                          ),
                      ],
                    ),
                  ),
                ),
              Divider(height: 1, color: t.border),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: NasaqSpace.s1),
                child: Wrap(
                  alignment: WrapAlignment.spaceBetween,
                  children: [
                    if (onOpenSettings != null)
                      TextButton.icon(
                        key: const ValueKey('notifications-settings'),
                        onPressed: onOpenSettings,
                        icon: NasaqIcon('settings', size: 14, color: t.text),
                        label: Text(s.notificationSettings),
                      ),
                    if (items.isNotEmpty)
                      TextButton(
                        key: const ValueKey('notifications-clear'),
                        onPressed: model.clear,
                        child: Text(s.clearNotifications),
                      ),
                  ],
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

/// One notice: its kind's icon, a headline in your language, the run's words (plain text, as the
/// engine wrote them), when, and the OS notification's fate.
class NoticeRow extends StatelessWidget {
  const NoticeRow({super.key, required this.notice, this.unread = false, this.onTap});
  final RunNotice notice;
  final bool unread;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final n = notice;
    final tone = noticeTone(context, n.kind);
    final os = s.noticeOs(n.os);
    final when = agoUnix(context, n.unix);
    return Material(
      color: unread ? t.raised : Colors.transparent,
      child: InkWell(
        onTap: onTap,
        child: Container(
          padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s3, NasaqSpace.s2, NasaqSpace.s4, NasaqSpace.s2),
          decoration: BoxDecoration(
            border: BorderDirectional(start: BorderSide(color: unread ? tone : Colors.transparent, width: 3)),
          ),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.only(top: 2),
                child: NasaqIcon(noticeIcon(n.kind), size: 16, color: tone),
              ),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      noticeHeadline(s, n),
                      key: const ValueKey('notice-headline'),
                      style: context.text.labelLarge?.copyWith(fontWeight: unread ? FontWeight.w600 : null),
                    ),
                    if (n.body.isNotEmpty)
                      Text(
                        n.body,
                        key: const ValueKey('notice-body'),
                        maxLines: 3,
                        overflow: TextOverflow.ellipsis,
                        textDirection: directionOf(n.body, Directionality.of(context)),
                        textAlign: startAlign(context),
                        style: context.text.bodySmall?.copyWith(color: t.textMuted),
                      ),
                    const SizedBox(height: 2),
                    Text(
                      [s.noticeKind(n.kind), if (when.isNotEmpty) when, if (os.isNotEmpty) os].join(' · '),
                      key: ValueKey('notice-os-${n.os}'),
                      style: context.text.labelSmall?.copyWith(color: t.textSubtle),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
