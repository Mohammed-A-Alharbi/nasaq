import 'dart:async';

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'chat_rows.dart';

/// The conversation: header with saved conversations, the items, and the working line.
class ChatView extends StatelessWidget {
  const ChatView({super.key, required this.session, required this.onSuggest});
  final WorkspaceSession session;
  final VoidCallback onSuggest;

  @override
  Widget build(BuildContext context) {
    final items = session.items;
    final extra = session.busy ? 1 : 0;
    return Column(
      children: [
        _ConversationBar(session: session),
        Expanded(
          child: items.isEmpty && !session.busy
              ? _EmptyChat(onSuggest: onSuggest)
              : ListView.builder(
                  reverse: true,
                  padding: const EdgeInsets.fromLTRB(NasaqSpace.s8, NasaqSpace.s4, NasaqSpace.s8, NasaqSpace.s4),
                  itemCount: items.length + extra,
                  itemBuilder: (context, i) {
                    if (extra == 1 && i == 0) return WorkingLine(session: session);
                    final item = items[items.length - 1 - (i - extra)];
                    return Align(
                      alignment: AlignmentDirectional.topStart,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 820),
                        child: chatRow(context, session, item),
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class _ConversationBar extends StatelessWidget {
  const _ConversationBar({required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final current = session.conversations.where((c) => c.id == session.conversation).firstOrNull;
    return Container(
      height: 48,
      padding: const EdgeInsetsDirectional.symmetric(horizontal: NasaqSpace.s6),
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: t.border)),
      ),
      child: Row(
        children: [
          PopupMenuButton<String>(
            tooltip: s.conversations,
            onOpened: session.refreshConversations,
            onSelected: session.resume,
            constraints: const BoxConstraints(minWidth: 320, maxWidth: 420, maxHeight: 480),
            itemBuilder: (context) => session.conversations.isEmpty
                ? [PopupMenuItem(enabled: false, child: Text(s.noConversations))]
                : [
                    for (final c in session.conversations)
                      PopupMenuItem(
                        value: c.id,
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              c.title.isEmpty ? c.id : c.title,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: context.text.bodyMedium,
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
                  ],
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                NasaqIcon('clock', size: 16, color: t.textMuted),
                const SizedBox(width: NasaqSpace.s2),
                ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 420),
                  child: Text(
                    current?.title.isNotEmpty == true ? current!.title : s.conversations,
                    style: context.text.labelMedium,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                const SizedBox(width: 4),
                NasaqIcon('chevron-down', size: 14, color: t.textMuted),
              ],
            ),
          ),
          const Spacer(),
          TextButton.icon(
            onPressed: session.newConversation,
            icon: const NasaqIcon('plus', size: 16),
            label: Text(s.newConversation),
          ),
        ],
      ),
    );
  }
}

class _EmptyChat extends StatelessWidget {
  const _EmptyChat({required this.onSuggest});
  final VoidCallback onSuggest;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const NasaqMark(size: 56),
          const SizedBox(height: NasaqSpace.s5),
          Text(s.emptyChatTitle, style: context.text.headlineSmall),
          const SizedBox(height: NasaqSpace.s2),
          Text(s.emptyChatLead, style: context.text.bodyMedium?.copyWith(color: context.tokens.textMuted)),
        ],
      ),
    );
  }
}

/// "Working · 12s · ↓ 1.2k · shell_run cargo test", with the swinging dot.
class WorkingLine extends StatefulWidget {
  const WorkingLine({super.key, required this.session});
  final WorkspaceSession session;

  @override
  State<WorkingLine> createState() => _WorkingLineState();
}

class _WorkingLineState extends State<WorkingLine> {
  late final Timer _tick;

  @override
  void initState() {
    super.initState();
    _tick = Timer.periodic(const Duration(seconds: 1), (_) => setState(() {}));
  }

  @override
  void dispose() {
    _tick.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final session = widget.session;
    final started = session.requestStartedAt;
    final elapsed = started == null ? '' : ' · ${s.duration(DateTime.now().difference(started))}';
    final waiting = session.pendingApproval != null;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s3),
      child: Row(
        children: [
          NasaqMark(size: 22, loading: !waiting),
          const SizedBox(width: NasaqSpace.s3),
          Text(
            '${waiting ? s.stateNeedsYou : s.working}$elapsed',
            style: context.text.labelMedium?.copyWith(color: waiting ? t.warning : t.text),
          ),
          if (session.outputTokens > 0) ...[
            const SizedBox(width: NasaqSpace.s2),
            Text('· ↓ ${compactCount(session.outputTokens)}', style: context.mono(color: t.textMuted, size: 12)),
          ],
          if (session.activity != null) ...[
            const SizedBox(width: NasaqSpace.s2),
            Flexible(child: MonoText('· ${session.activity}', color: t.textMuted, size: 12, maxLines: 1)),
          ],
        ],
      ),
    );
  }
}
