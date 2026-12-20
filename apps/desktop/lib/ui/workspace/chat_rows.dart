import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/chat_items.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/markdown.dart';
import '../widgets/nasaq_icon.dart';
import 'approval_card.dart';

/// The widget for one conversation item.
Widget chatRow(BuildContext context, WorkspaceSession session, ChatItem item) => switch (item) {
  UserItem() => UserBubble(item.text),
  AnswerItem() => Padding(
    padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
    child: MarkdownText(item.text),
  ),
  ToolItem() => ToolRow(item: item, selected: identical(session.selectedTool, item), onTap: () => session.select(item)),
  TodosItem() => TodosCard(item),
  ApprovalItem() => ApprovalCard(item: item, session: session),
  RetryItem() => _Notice(
    icon: 'clock',
    color: context.tokens.warning,
    text: '${context.s.retrying(item.attempt, item.waitSecs)} · ${item.error}',
  ),
  FooterItem() => RequestFooter(item),
  NoticeItem() => _Notice(icon: 'warning', color: context.tokens.warning, text: item.message),
};

/// A request split into its text and the files the engine listed in its `<attachments>` block.
({String text, List<({String path, String name, String size})> files}) splitAttachments(String message) {
  final m = RegExp(r'\s*<attachments>\n([\s\S]*?)</attachments>\s*$').firstMatch(message);
  if (m == null) return (text: message, files: const []);
  final files = <({String path, String name, String size})>[];
  for (final line in m.group(1)!.split('\n')) {
    final f = RegExp(r'^- (.+) \((.+), ([^,]+)\)$').firstMatch(line.trim());
    if (f != null) files.add((path: f.group(1)!, name: f.group(2)!, size: f.group(3)!));
  }
  return (text: message.substring(0, m.start), files: files);
}

/// What the owner asked: a surface card with a bar at the start edge, its attachments as chips,
/// and long text folded to its first lines.
class UserBubble extends StatefulWidget {
  const UserBubble(this.message, {super.key});
  final String message;

  /// Messages longer than this many lines start folded.
  static const foldLines = 12;

  @override
  State<UserBubble> createState() => _UserBubbleState();
}

class _UserBubbleState extends State<UserBubble> {
  bool _open = false;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final (:text, :files) = splitAttachments(widget.message);
    final lines = text.split('\n');
    final folded = !_open && lines.length > UserBubble.foldLines;
    final shown = folded ? lines.take(8).join('\n') : text;
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s4, bottom: NasaqSpace.s2),
      child: Container(
        padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s3, NasaqSpace.s3, NasaqSpace.s4, NasaqSpace.s3),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(color: t.border),
        ),
        child: IntrinsicHeight(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                width: 3,
                decoration: BoxDecoration(color: t.borderStrong, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
              ),
              const SizedBox(width: NasaqSpace.s3),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (text.trim().isNotEmpty)
                      Directionality(
                        textDirection: directionOf(text, Directionality.of(context)),
                        child: SelectableText(shown, style: context.text.bodyMedium),
                      ),
                    if (lines.length > UserBubble.foldLines)
                      TextButton(
                        style: TextButton.styleFrom(
                          padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s1),
                          minimumSize: Size.zero,
                          tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        ),
                        onPressed: () => setState(() => _open = !_open),
                        child: Text(_open ? s.showLess : '${s.showAll} · ${s.moreLines(lines.length - 8)}'),
                      ),
                    if (files.isNotEmpty) ...[
                      if (text.trim().isNotEmpty) const SizedBox(height: NasaqSpace.s2),
                      Wrap(
                        spacing: NasaqSpace.s2,
                        runSpacing: NasaqSpace.s2,
                        children: [
                          for (final f in files)
                            Tooltip(
                              message: f.path,
                              child: Container(
                                padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: NasaqSpace.s1),
                                decoration: BoxDecoration(
                                  color: t.bg,
                                  borderRadius: BorderRadius.circular(NasaqRadius.sm),
                                  border: Border.all(color: t.border),
                                ),
                                child: Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    NasaqIcon('file', size: 14, color: t.textMuted),
                                    const SizedBox(width: NasaqSpace.s2),
                                    Text(f.name, style: context.text.labelMedium),
                                    const SizedBox(width: NasaqSpace.s2),
                                    Text(f.size, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                                  ],
                                ),
                              ),
                            ),
                        ],
                      ),
                    ],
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

/// A compact tool step: ✓/✗ + tool + subject; tap to inspect.
class ToolRow extends StatelessWidget {
  const ToolRow({super.key, required this.item, required this.selected, required this.onTap});
  final ToolItem item;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final Widget status = item.running
        ? SizedBox.square(
            dimension: 16,
            child: Center(
              child: Container(
                width: 6,
                height: 6,
                decoration: BoxDecoration(color: t.textMuted, shape: BoxShape.circle),
              ),
            ),
          )
        : NasaqIcon(item.ok! ? 'check' : 'close', size: 16, color: item.ok! ? t.success : t.danger);
    final lines = item.output.isEmpty ? 0 : '\n'.allMatches(item.output).length + 1;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 1),
      child: Material(
        color: selected ? t.primarySoft : Colors.transparent,
        borderRadius: BorderRadius.circular(NasaqRadius.xs),
        child: InkWell(
          borderRadius: BorderRadius.circular(NasaqRadius.xs),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 6),
            child: Directionality(
              textDirection: TextDirection.ltr,
              child: Row(
                children: [
                  status,
                  const SizedBox(width: NasaqSpace.s2),
                  Text(
                    item.tool,
                    style: context.mono(color: t.textMuted, size: 12, weight: FontWeight.w500),
                  ),
                  const SizedBox(width: NasaqSpace.s3),
                  Expanded(
                    child: Text(
                      item.subject,
                      style: context.mono(color: t.text, size: 12),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  if (lines > 0) Text(context.s.lines(lines), style: context.mono(color: t.textSubtle, size: 11)),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// The agent's checklist.
class TodosCard extends StatelessWidget {
  const TodosCard(this.item, {super.key});
  final TodosItem item;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final done = item.todos.where((e) => e.status == 'completed').length;
    return Container(
      margin: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
      padding: const EdgeInsets.all(NasaqSpace.s4),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              NasaqIcon('tasks', size: 16, color: t.textMuted),
              const SizedBox(width: NasaqSpace.s2),
              Text(context.s.tasks, style: context.text.labelMedium),
              const SizedBox(width: NasaqSpace.s2),
              Text('$done/${item.todos.length}', style: context.text.bodySmall),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          for (final todo in item.todos)
            Directionality(
              textDirection: directionOf(todo.content, Directionality.of(context)),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 3),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Padding(
                      padding: const EdgeInsets.only(top: 3),
                      child: switch (todo.status) {
                        'completed' => NasaqIcon('success', size: 16, color: t.success),
                        'in_progress' => NasaqIcon('play', size: 16, color: t.onPrimarySoft),
                        _ => NasaqIcon('minus', size: 16, color: t.textSubtle),
                      },
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      child: Text(
                        todo.content,
                        style: context.text.bodyMedium?.copyWith(
                          color: todo.status == 'completed' ? t.textMuted : t.text,
                          decoration: todo.status == 'completed' ? TextDecoration.lineThrough : null,
                          fontWeight: todo.status == 'in_progress' ? FontWeight.w500 : null,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// "Worked 12s · ↑ 2.4k ↓ 180", or how the request ended.
class RequestFooter extends StatelessWidget {
  const RequestFooter(this.item, {super.key});
  final FooterItem item;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final f = item.finished;
    final d = s.duration(Duration(milliseconds: f.ms));
    final (label, color) = switch (f.outcome) {
      'completed' => (s.worked(d), t.textSubtle),
      'stopped' => ('${s.outcomeStopped} · $d', t.textMuted),
      'max_turns' => ('${s.outcomeMaxTurns} · $d', t.warning),
      'repeated_failure' => ('${s.outcomeRepeated} · $d', t.warning),
      _ => ('${s.outcomeFailed} · $d', t.danger),
    };
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s2, bottom: NasaqSpace.s4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              if (f.outcome != 'completed') ...[
                NasaqIcon(f.outcome == 'stopped' ? 'stop' : 'error', size: 14, color: color),
                const SizedBox(width: NasaqSpace.s1),
              ],
              Text(label, style: context.text.bodySmall?.copyWith(color: color)),
              const SizedBox(width: NasaqSpace.s2),
              Directionality(
                textDirection: TextDirection.ltr,
                child: Text(
                  '↑ ${compactCount(f.inputTokens)} ↓ ${compactCount(f.outputTokens)}',
                  style: context.mono(color: t.textSubtle, size: 12),
                ),
              ),
              const SizedBox(width: NasaqSpace.s3),
              Expanded(child: Divider(color: t.border)),
            ],
          ),
          if (f.error != null && f.error!.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            MonoText(f.error!, color: t.danger, size: 12),
          ],
        ],
      ),
    );
  }
}

class _Notice extends StatelessWidget {
  const _Notice({required this.icon, required this.color, required this.text});
  final String icon, text;
  final Color color;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s1),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: const EdgeInsets.only(top: 2),
          child: NasaqIcon(icon, size: 16, color: color),
        ),
        const SizedBox(width: NasaqSpace.s2),
        Expanded(
          child: Text(text, style: context.text.bodySmall?.copyWith(color: color)),
        ),
      ],
    ),
  );
}
