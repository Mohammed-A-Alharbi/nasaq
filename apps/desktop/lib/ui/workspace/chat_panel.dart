import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/draft.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'board_view.dart' show StageInspector;
import 'chat_view.dart';
import 'composer.dart';
import 'inspector.dart';

/// What the right sidebar shows.
enum SidePanel { chat, inspector }

/// The right sidebar: the chat with its composer, or the inspector (the selected tool step, or on
/// the Board the selected stage). Saved conversations and *New conversation* are in its header.
class ChatPanel extends StatelessWidget {
  const ChatPanel({
    super.key,
    required this.session,
    required this.draft,
    required this.composerFocus,
    required this.panel,
    required this.onPanel,
    required this.onClose,
    required this.stageInspector,
    this.clipboard,
  });
  final WorkspaceSession session;
  final Draft draft;
  final FocusNode composerFocus;
  final SidePanel panel;
  final ValueChanged<SidePanel> onPanel;
  final VoidCallback onClose;

  /// Whether the inspector shows the selected stage (the Board is showing) rather than a tool step.
  final bool stageInspector;
  final ClipboardReader? clipboard;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    return Container(
      decoration: BoxDecoration(
        color: t.surface,
        border: BorderDirectional(start: BorderSide(color: t.border)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 40,
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, end: NasaqSpace.s1),
            decoration: BoxDecoration(
              border: Border(bottom: BorderSide(color: t.border)),
            ),
            child: Row(
              children: [
                // The tabs take what they need; they shrink (ellipsis) only when the sidebar is narrow.
                Expanded(
                  child: Row(
                    children: [
                      Flexible(
                        child: _PanelTab(
                          key: const ValueKey('panel-chat'),
                          label: s.chat,
                          icon: 'agent',
                          selected: panel == SidePanel.chat,
                          onTap: () => onPanel(SidePanel.chat),
                        ),
                      ),
                      Flexible(
                        child: _PanelTab(
                          key: const ValueKey('panel-inspector'),
                          label: s.inspector,
                          icon: 'eye',
                          selected: panel == SidePanel.inspector,
                          onTap: () => onPanel(SidePanel.inspector),
                        ),
                      ),
                    ],
                  ),
                ),
                _ConversationsMenu(session: session, onPick: () => onPanel(SidePanel.chat)),
                IconButton(
                  tooltip: s.newConversation,
                  visualDensity: VisualDensity.compact,
                  onPressed: () {
                    session.newConversation();
                    onPanel(SidePanel.chat);
                    composerFocus.requestFocus();
                  },
                  icon: NasaqIcon('plus', size: 16, color: t.textMuted),
                ),
                IconButton(
                  tooltip: s.hideChat,
                  visualDensity: VisualDensity.compact,
                  onPressed: onClose,
                  icon: NasaqIcon('close', size: 16, color: t.textMuted),
                ),
              ],
            ),
          ),
          Expanded(
            child: switch (panel) {
              SidePanel.chat => ColoredBox(
                color: t.bg,
                child: Column(
                  children: [
                    Expanded(
                      child: ChatView(session: session, onSuggest: composerFocus.requestFocus),
                    ),
                    Composer(session: session, draft: draft, focusNode: composerFocus, clipboard: clipboard),
                  ],
                ),
              ),
              SidePanel.inspector => stageInspector ? StageInspector(session: session) : Inspector(session: session),
            },
          ),
        ],
      ),
    );
  }
}

class _PanelTab extends StatelessWidget {
  const _PanelTab({super.key, required this.label, required this.icon, required this.selected, required this.onTap});
  final String label, icon;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Padding(
      padding: const EdgeInsetsDirectional.only(end: NasaqSpace.s1),
      child: Material(
        color: selected ? t.primarySoft : Colors.transparent,
        borderRadius: BorderRadius.circular(NasaqRadius.pill),
        child: InkWell(
          borderRadius: BorderRadius.circular(NasaqRadius.pill),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s1),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                NasaqIcon(icon, size: 14, color: selected ? t.onPrimarySoft : t.textMuted),
                const SizedBox(width: NasaqSpace.s1),
                Flexible(
                  child: Text(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: context.text.labelMedium?.copyWith(color: selected ? t.text : t.textMuted),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Saved conversations to resume.
class _ConversationsMenu extends StatelessWidget {
  const _ConversationsMenu({required this.session, required this.onPick});
  final WorkspaceSession session;
  final VoidCallback onPick;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final recent = session.conversations.take(30).toList();
    return PopupMenuButton<String>(
      tooltip: s.conversations,
      onOpened: session.refreshConversations,
      onSelected: (id) {
        onPick();
        session.resume(id);
      },
      itemBuilder: (context) => [
        if (recent.isEmpty) PopupMenuItem(enabled: false, child: Text(s.noConversations)),
        for (final c in recent)
          PopupMenuItem(
            value: c.id,
            child: SizedBox(
              width: 320,
              child: Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          c.title.isEmpty ? c.id : c.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          textDirection: directionOf(c.title, Directionality.of(context)),
                          style: context.text.bodyMedium?.copyWith(
                            fontWeight: c.id == session.conversation ? FontWeight.w500 : null,
                          ),
                        ),
                        Row(
                          children: [
                            MonoText(c.id, color: t.textSubtle, size: 11),
                            const SizedBox(width: NasaqSpace.s2),
                            Text(s.requestsCount(c.requests), style: context.text.bodySmall),
                          ],
                        ),
                      ],
                    ),
                  ),
                  if (c.id == session.conversation) NasaqIcon('check', size: 14, color: t.onPrimarySoft),
                ],
              ),
            ),
          ),
      ],
      icon: NasaqIcon('clock', size: 16, color: t.textMuted),
    );
  }
}
