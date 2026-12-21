import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/intake_model.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'intake_widgets.dart';

/// The size of a request node and a source node on the board, in canvas units.
const requestNodeSize = Size(220, 92), sourceNodeSize = Size(220, 72);

const _gap = 24.0, _below = 88.0;

/// The layout key of request [id]'s node (`request:REQ-0001`) and source [id]'s (`source:SRC3`).
String requestNodeKey(String id) => 'request:$id';
String sourceNodeKey(String id) => 'source:$id';

/// What a request or source node is, where it sits by default, and what it connects to.
sealed class IntakeNode {
  const IntakeNode(this.key, this.home);

  /// The layout key.
  final String key;

  /// Where it sits when the layout has no position for it.
  final Offset home;
  Size get size;
}

final class RequestBoardNode extends IntakeNode {
  const RequestBoardNode(this.task, super.key, super.home);
  final TaskSummary task;
  @override
  Size get size => requestNodeSize;
}

final class SourceBoardNode extends IntakeNode {
  const SourceBoardNode(this.source, this.requests, super.key, super.home);
  final SourceInfo source;

  /// The layout keys of the request nodes it feeds.
  final List<String> requests;
  @override
  Size get size => sourceNodeSize;
}

/// The request and source nodes for the board: the requests in a row under the intake stage node
/// at [stage] (its top left), newest first, and their sources in a row under them.
List<IntakeNode> intakeNodes(IntakeModel intake, Offset stage, Size stageSize) {
  final tasks = intake.tasks ?? const <TaskSummary>[];
  final top = stage.dy + stageSize.height + _below;
  final onBoard = {for (final t in tasks) t.id};
  final out = <IntakeNode>[
    for (var i = 0; i < tasks.length; i++)
      RequestBoardNode(
        tasks[i],
        requestNodeKey(tasks[i].id),
        Offset(stage.dx + i * (requestNodeSize.width + _gap), top),
      ),
  ];
  final sources = [
    for (final s in intake.sources)
      if (s.requests.isEmpty || s.requests.any(onBoard.contains)) s,
  ];
  // Sources a request's detail lists but that don't name it yet still belong to it.
  final extra = <String, List<String>>{};
  for (final d in intake.details.values) {
    for (final s in d.sources) {
      (extra[s.id] ??= []).add(d.id);
    }
  }
  final srcTop = top + requestNodeSize.height + _below;
  for (var j = 0; j < sources.length; j++) {
    final s = sources[j];
    final reqs = {...s.requests, ...?extra[s.id]}.where(onBoard.contains).map(requestNodeKey).toList();
    out.add(
      SourceBoardNode(s, reqs, sourceNodeKey(s.id), Offset(stage.dx + j * (sourceNodeSize.width + _gap), srcTop)),
    );
  }
  return out;
}

/// A request on the board: its id, planning mode and status, and the start of its text.
class RequestNode extends StatelessWidget {
  const RequestNode({super.key, required this.task, this.selected = false});
  final TaskSummary task;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final waiting = task.status == 'needs_input';
    return Semantics(
      button: true,
      label: task.id,
      child: Container(
        width: requestNodeSize.width,
        height: requestNodeSize.height,
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: selected ? t.raised : t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(
            color: selected
                ? t.focus
                : waiting
                ? t.warning
                : t.borderStrong,
            width: selected || waiting ? 2 : 1,
          ),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                NasaqIcon('tasks', size: 14, color: t.textMuted),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Text(task.id, style: context.mono(size: 13, weight: FontWeight.w500), maxLines: 1),
                ),
                if (task.classification.mode.isNotEmpty)
                  Directionality(
                    textDirection: appDir,
                    child: TagChip(s.modeName(task.classification.mode), bg: t.primarySoft, fg: t.onPrimarySoft),
                  ),
              ],
            ),
            const SizedBox(height: NasaqSpace.s1),
            Text(
              task.text,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              textDirection: directionOf(task.text, appDir),
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
            const Spacer(),
            Directionality(
              textDirection: appDir,
              child: Align(alignment: AlignmentDirectional.centerStart, child: RequestStatusChip(task.status)),
            ),
          ],
        ),
      ),
    );
  }
}

/// A source on the board: its kind's icon, name and confidence.
class SourceNode extends StatelessWidget {
  const SourceNode({super.key, required this.source, this.selected = false});
  final SourceInfo source;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final flagged = source.lowConfidence || source.suspicious.isNotEmpty || source.needs.isNotEmpty;
    return Semantics(
      button: true,
      label: source.name,
      child: Container(
        width: sourceNodeSize.width,
        height: sourceNodeSize.height,
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: selected ? t.raised : t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(color: selected ? t.focus : (flagged ? t.warning : t.border), width: selected ? 2 : 1),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                NasaqIcon(sourceKindIcon(source.kind), size: 14, color: t.textMuted),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Text(
                    source.name,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: context.mono(size: 12, weight: FontWeight.w500),
                  ),
                ),
              ],
            ),
            const Spacer(),
            Row(
              children: [
                Text(source.id, style: context.mono(color: t.textSubtle, size: 11)),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Align(
                    alignment: Alignment.centerRight,
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: Directionality(
                        textDirection: appDir,
                        child: source.confidence.isEmpty
                            ? Text(s.notReadYet, style: context.text.labelSmall?.copyWith(color: t.textMuted))
                            : ConfidenceChip(source.confidence),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
