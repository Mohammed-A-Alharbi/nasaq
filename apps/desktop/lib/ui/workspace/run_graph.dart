import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../context.dart';

/// The width of one commit column and the height of one branch row in the Git graph.
const _col = 28.0, _row = 30.0;

/// Where each commit of a run's Git graph sits: the run branch is row 0; each brick has its own
/// row below, leaving the run branch at its base and merging back at its merge commit. Columns
/// follow the merge order (a brick's commits, then its merge), then the bricks not merged yet.
final class GraphLayout {
  GraphLayout._(this.bricks, this.commitCols, this.startCols, this.mergeCols, this.columns);

  /// Lays out [graph], or only [only]'s branch.
  factory GraphLayout.of(RunGraphMessage graph, {String? only}) {
    final bricks = [
      for (final b in graph.bricks)
        if (only == null || b.brick == only) b,
    ];
    final runCol = <String, int>{if (graph.base != null) graph.base!: 0};
    final commitCols = <String, List<int>>{};
    final mergeCols = <String, int>{};
    var col = 0;
    final merged = <String>{};
    for (final m in graph.merges) {
      final b = bricks.where((x) => x.brick == m.brick).firstOrNull;
      if (b != null) {
        commitCols[b.brick] = [for (final _ in b.commits) ++col];
        merged.add(b.brick);
      }
      runCol[m.sha] = ++col;
      if (b != null) mergeCols[b.brick] = col;
    }
    for (final b in bricks) {
      if (merged.contains(b.brick)) continue;
      commitCols[b.brick] = [for (final _ in b.commits) ++col];
    }
    final startCols = {
      for (final b in bricks) b.brick: (runCol[b.base] ?? 0).clamp(0, (commitCols[b.brick]?.firstOrNull ?? 1) - 1),
    };
    return GraphLayout._(bricks, commitCols, startCols, mergeCols, col + 1);
  }

  final List<GraphBrick> bricks;

  /// The column of each of a brick's commits, oldest first.
  final Map<String, List<int>> commitCols;

  /// The run-branch column a brick leaves from, and the column of its merge back.
  final Map<String, int> startCols, mergeCols;

  /// How many columns the graph needs.
  final int columns;
}

/// The run's Git graph (execution.md §10): the run branch `nasaq/run-NNNN` across the top, each
/// brick's branch leaving it at its base with its commits, and the merge commit that brings it
/// back. Drawn from `run_graph`; branches and shas are Mono and the graph reads left to right in
/// both languages, as Git does. With [only], one brick's branch.
class RunGitGraph extends StatelessWidget {
  const RunGitGraph({super.key, required this.graph, this.run, this.only, this.onSelect});
  final RunGraphMessage graph;
  final ExecutionRun? run;
  final String? only;
  final ValueChanged<String>? onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final layout = GraphLayout.of(graph, only: only);
    final primary = context.colors.primary;
    Color toneOf(GraphBrick b) => switch (b.state) {
      'done' => t.success,
      'blocked' => t.danger,
      'rework' => t.warning,
      'skipped' => t.textSubtle,
      _ => t.info,
    };
    final tones = [for (final b in layout.bricks) toneOf(b)];
    final reading = Directionality.of(context);
    Widget label(String key, String branch, String detail, {VoidCallback? onTap, Color? tone}) => SizedBox(
      key: ValueKey(key),
      height: _row,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(NasaqRadius.xs),
        child: Row(
          children: [
            Container(
              width: 12,
              height: 3,
              decoration: BoxDecoration(color: tone ?? primary, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
            ),
            const SizedBox(width: NasaqSpace.s2),
            Flexible(child: MonoText(branch, size: 11, maxLines: 1)),
            const SizedBox(width: NasaqSpace.s2),
            Flexible(
              child: Text(
                detail,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                // The words keep the reader's direction inside the left-to-right graph.
                textDirection: reading,
                style: context.text.labelSmall?.copyWith(color: t.textSubtle),
              ),
            ),
          ],
        ),
      ),
    );
    final labels = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        label('graph-run-row', graph.branch, s.graphRunDetail(graph.merges.length, shortSha(graph.head))),
        for (final (i, b) in layout.bricks.indexed)
          label(
            'graph-row-${b.brick}',
            b.branch,
            b.merge == null
                ? s.graphBrickDetail(b.commits.length, null)
                : s.graphBrickDetail(b.commits.length, shortSha(b.merge)),
            tone: tones[i],
            onTap: onSelect == null ? null : () => onSelect!(b.brick),
          ),
      ],
    );
    final painter = CustomPaint(
      key: const ValueKey('git-graph-paint'),
      size: Size(layout.columns * _col + _col, (layout.bricks.length + 1) * _row),
      painter: _GraphPainter(layout: layout, runColor: primary, tones: tones, lineBg: t.surface),
    );
    // Git reads left to right, also in Arabic: like code, the graph keeps its direction.
    return Directionality(
      textDirection: TextDirection.ltr,
      child: Column(
        key: ValueKey(only == null ? 'git-graph' : 'git-graph-$only'),
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Flexible(
                flex: 3,
                child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 380), child: labels),
              ),
              const SizedBox(width: NasaqSpace.s3),
              Expanded(
                flex: 2,
                child: SingleChildScrollView(scrollDirection: Axis.horizontal, child: painter),
              ),
            ],
          ),
          if (only != null)
            for (final b in layout.bricks)
              for (final c in b.commits)
                Padding(
                  padding: const EdgeInsets.only(top: 2),
                  child: Row(
                    children: [
                      MonoText(c.shortSha, size: 11, color: t.info),
                      const SizedBox(width: NasaqSpace.s2),
                      Expanded(child: MonoText(c.message, size: 11, maxLines: 1)),
                    ],
                  ),
                ),
        ],
      ),
    );
  }
}

class _GraphPainter extends CustomPainter {
  _GraphPainter({required this.layout, required this.runColor, required this.tones, required this.lineBg});
  final GraphLayout layout;
  final Color runColor, lineBg;
  final List<Color> tones;

  Offset _at(int col, int row) => Offset(_col / 2 + col * _col, _row / 2 + row * _row);

  @override
  void paint(Canvas canvas, Size size) {
    final line = Paint()
      ..strokeWidth = 2
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round;
    final dot = Paint()..style = PaintingStyle.fill;
    // The run branch.
    final last = layout.mergeCols.values.fold(0, (a, c) => c > a ? c : a);
    canvas.drawLine(_at(0, 0), _at(last, 0), line..color = runColor);
    canvas.drawCircle(_at(0, 0), 5, dot..color = runColor);
    for (final (i, b) in layout.bricks.indexed) {
      final row = i + 1;
      final tone = tones[i];
      final cols = layout.commitCols[b.brick] ?? const <int>[];
      final start = layout.startCols[b.brick] ?? 0;
      final merge = layout.mergeCols[b.brick];
      final path = Path()..moveTo(_at(start, 0).dx, _at(start, 0).dy);
      final first = cols.isEmpty ? start + 1 : cols.first;
      final elbow = _at(first, row);
      path.cubicTo(
        _at(start, 0).dx + _col * 0.6,
        _at(start, 0).dy,
        elbow.dx - _col * 0.6,
        elbow.dy,
        elbow.dx,
        elbow.dy,
      );
      if (cols.isNotEmpty) path.lineTo(_at(cols.last, row).dx, _at(cols.last, row).dy);
      if (merge != null) {
        final from = _at(cols.isEmpty ? first : cols.last, row);
        final to = _at(merge, 0);
        path.cubicTo(from.dx + _col * 0.6, from.dy, to.dx - _col * 0.6, to.dy, to.dx, to.dy);
      }
      canvas.drawPath(path, line..color = tone);
      for (final c in cols) {
        canvas.drawCircle(_at(c, row), 4.5, dot..color = tone);
      }
      if (merge != null) {
        // A merge commit on the run branch: a ring.
        canvas.drawCircle(_at(merge, 0), 6, dot..color = lineBg);
        canvas.drawCircle(
          _at(merge, 0),
          6,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = 2
            ..color = runColor,
        );
      }
    }
  }

  @override
  bool shouldRepaint(_GraphPainter old) =>
      old.layout != layout || old.runColor != runColor || old.tones.length != tones.length;
}
