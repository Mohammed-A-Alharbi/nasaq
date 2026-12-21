import 'dart:math' as math;
import 'dart:ui' show PointMode;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'assign_widgets.dart';
import 'board_view.dart' show CanvasMinimap;
import 'plan_widgets.dart' show BrickKindChip;

/// The size of a brick card on the waves canvas, in canvas units.
const assignBrickSize = Size(300, 200);

/// The id of the lane for bricks in no wave (unassignable or deferred).
const offWaveLane = 'off';

const _laneHeader = 72.0, _lanePad = 12.0, _cardGap = 14.0, _laneGap = 48.0, _margin = 40.0;
const _minimapReserve = 140.0;
const _readableZoom = 0.6;

/// The layout key of wave lane [id] on the canvas (`assign:W1`).
String assignLaneKey(String id) => 'assign:$id';

/// One lane as drawn: the wave (null for the lane of bricks in no wave), its bricks, where it sits
/// by default and its size.
final class WaveLane {
  const WaveLane({required this.id, this.wave, required this.bricks, required this.home, required this.size});
  final String id;
  final AssignWave? wave;
  final List<String> bricks;
  final Offset home;
  final Size size;
}

/// The waves left to right, W0 first, each a lane of brick cards; bricks in no wave (unassignable
/// or deferred) in a last lane.
List<WaveLane> layoutWaves(MimarPlus plus) {
  final lanes = <WaveLane>[];
  final laneW = assignBrickSize.width + 2 * _lanePad;
  Size sizeFor(int n) =>
      Size(laneW, _laneHeader + math.max(1, n) * (assignBrickSize.height + _cardGap) - _cardGap + _lanePad);
  var x = _margin;
  for (final w in plus.waves) {
    lanes.add(WaveLane(id: w.id, wave: w, bricks: w.bricks, home: Offset(x, _margin), size: sizeFor(w.bricks.length)));
    x += laneW + _laneGap;
  }
  final off = {
    for (final u in plus.unassignable) u.brick,
    ...plus.deferred,
  }.where((c) => plus.waveOf(c) == null).toList();
  if (off.isNotEmpty) {
    lanes.add(WaveLane(id: offWaveLane, bricks: off, home: Offset(x, _margin), size: sizeFor(off.length)));
  }
  return lanes;
}

/// Where card [i] of a lane at [lane] sits.
Offset _cardAt(Offset lane, int i) => lane + Offset(_lanePad, _laneHeader + i * (assignBrickSize.height + _cardGap));

/// C6, the waves on a pan-and-zoom canvas: one lane per wave (W0, the foundation, tinted), a card
/// per brick with its difficulty, route and model, fallback and escalation, agent, Hiraf, tools, MCP
/// and connections, worktree, verifier and its stale and pinned marks. Dependencies are drawn
/// between cards when [showDeps]; a touch-set conflict that split two bricks is a marker on the
/// line between them, with the reason. Dragging a lane's header moves it; positions are saved in the
/// board layout as `assign:<wave>`.
class WavesCanvas extends StatefulWidget {
  const WavesCanvas({
    super.key,
    required this.session,
    required this.plus,
    required this.plan,
    required this.stale,
    required this.selected,
    required this.onSelect,
    this.showDeps = true,
    this.marks = const {},
    this.dimmed = const {},
    this.readOnly = false,
    this.fitSignal,
  });
  final WorkspaceSession session;
  final MimarPlus plus;

  /// The live plan, for titles, kinds and dependencies.
  final MimarPlan? plan;
  final Set<String> stale;
  final String? selected;
  final ValueChanged<String> onSelect;
  final bool showDeps;

  /// Bricks a diff changed, by code (`added`, `changed`, `removed`).
  final Map<String, String> marks;

  /// Bricks the canvas filters leave out: drawn faded.
  final Set<String> dimmed;
  final bool readOnly;
  final ValueNotifier<int>? fitSignal;

  @override
  State<WavesCanvas> createState() => _WavesCanvasState();
}

class _WavesCanvasState extends State<WavesCanvas> {
  final _tc = TransformationController();
  Size _viewSize = Size.zero;
  bool _fitted = false;
  String? _dragId;
  Offset _dragPos = Offset.zero;
  List<Rect> _lastRects = const [];
  Map<String, Rect> _cards = const {};

  WorkspaceSession get session => widget.session;

  @override
  void initState() {
    super.initState();
    widget.fitSignal?.addListener(_fitNow);
  }

  @override
  void didUpdateWidget(WavesCanvas old) {
    super.didUpdateWidget(old);
    final sel = widget.selected;
    if (sel != null && sel != old.selected) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _reveal(sel);
      });
    }
    if (old.fitSignal != widget.fitSignal) {
      old.fitSignal?.removeListener(_fitNow);
      widget.fitSignal?.addListener(_fitNow);
    }
  }

  @override
  void dispose() {
    widget.fitSignal?.removeListener(_fitNow);
    _tc.dispose();
    super.dispose();
  }

  void _fitNow() => _fit(_lastRects);

  void _fit(List<Rect> rects, {bool readable = false}) {
    if (rects.isEmpty || _viewSize.isEmpty) return;
    final b = rects.reduce((a, r) => a.expandToInclude(r)).inflate(32);
    final h = math.max(_viewSize.height / 2, _viewSize.height - _minimapReserve);
    final fits = math.min(math.min(_viewSize.width / b.width, h / b.height), 1.0);
    final zoom = (readable ? math.max(fits, _readableZoom) : fits).clamp(0.2, 2.5);
    final w = b.width * zoom, hh = b.height * zoom;
    final x = w <= _viewSize.width ? (_viewSize.width - w) / 2 - b.left * zoom : -b.left * zoom;
    final y = hh <= h ? (h - hh) / 2 - b.top * zoom : -b.top * zoom;
    _tc.value = Matrix4.diagonal3Values(zoom, zoom, 1)..setTranslationRaw(x, y, 0);
  }

  void _reveal(String code) {
    final r = _cards[code];
    if (r == null || _viewSize.isEmpty) return;
    final m = _tc.value;
    final zoom = m.getMaxScaleOnAxis();
    final t = m.getTranslation();
    final shown = Rect.fromLTWH(-t.x / zoom, -t.y / zoom, _viewSize.width / zoom, _viewSize.height / zoom);
    if (!shown.contains(r.topLeft) || !shown.contains(r.bottomRight)) _centreOn(r.center);
  }

  void _centreOn(Offset p) {
    final zoom = _tc.value.getMaxScaleOnAxis();
    _tc.value = Matrix4.diagonal3Values(zoom, zoom, 1)
      ..setTranslationRaw(_viewSize.width / 2 - p.dx * zoom, _viewSize.height / 2 - p.dy * zoom, 0);
  }

  Offset _placed(WaveLane l) {
    final key = assignLaneKey(l.id);
    if (_dragId == key) return _dragPos;
    final p = session.layout?.nodes[key];
    return p == null ? l.home : Offset(p.x, p.y);
  }

  void _endDrag() {
    final id = _dragId;
    if (id == null) return;
    session.moveNode(id, NodePosition(_dragPos.dx.roundToDouble(), _dragPos.dy.roundToDouble()));
    setState(() => _dragId = null);
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final plus = widget.plus;
    final lanes = layoutWaves(plus);
    final laneRects = {for (final l in lanes) l.id: _placed(l) & l.size};
    final cards = <String, Rect>{
      for (final l in lanes)
        for (var i = 0; i < l.bricks.length; i++) l.bricks[i]: _cardAt(laneRects[l.id]!.topLeft, i) & assignBrickSize,
    };
    _cards = cards;
    _lastRects = laneRects.values.toList();
    final bounds = _lastRects.isEmpty
        ? const Rect.fromLTWH(0, 0, 800, 600)
        : _lastRects.reduce((a, r) => a.expandToInclude(r));
    final added = {for (final d in plus.addedDependencies) '${d.after}>${d.brick}': d};
    final deps = <(Rect, Rect)>[
      if (widget.showDeps)
        for (final code in cards.keys)
          for (final d in widget.plan?.node(code)?.dependsOn ?? const <String>[])
            if (cards[d] != null && !added.containsKey('$d>$code')) (cards[d]!, cards[code]!),
    ];
    final conflicts = <(AddedDependency, Rect, Rect)>[
      for (final d in plus.addedDependencies)
        if (cards[d.after] != null && cards[d.brick] != null) (d, cards[d.after]!, cards[d.brick]!),
    ];
    final size = Size(math.max(1600, bounds.right + 600), math.max(1000, bounds.bottom + 400));
    if (!_fitted && _lastRects.isNotEmpty) {
      _fitted = true;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _fit(_lastRects, readable: true);
      });
    }
    return Directionality(
      textDirection: TextDirection.ltr,
      child: LayoutBuilder(
        builder: (context, constraints) {
          _viewSize = constraints.biggest;
          return Stack(
            children: [
              Positioned.fill(
                child: InteractiveViewer(
                  key: const ValueKey('waves-canvas'),
                  transformationController: _tc,
                  constrained: false,
                  boundaryMargin: const EdgeInsets.all(double.infinity),
                  minScale: 0.2,
                  maxScale: 2.5,
                  child: SizedBox.fromSize(
                    size: size,
                    child: Stack(
                      children: [
                        Positioned.fill(
                          child: CustomPaint(
                            painter: _WaveEdgePainter(
                              deps: deps,
                              conflicts: [for (final c in conflicts) (c.$2, c.$3)],
                              grid: t.border,
                              dep: t.info,
                              conflict: t.warning,
                            ),
                          ),
                        ),
                        for (final l in lanes)
                          Positioned(
                            left: laneRects[l.id]!.left,
                            top: laneRects[l.id]!.top,
                            child: _lane(context, l, laneRects[l.id]!),
                          ),
                        for (final e in cards.entries)
                          Positioned(left: e.value.left, top: e.value.top, child: _card(context, e.key)),
                        for (final (d, a, b) in conflicts)
                          Positioned(
                            left: (a.centerRight.dx + b.centerLeft.dx) / 2 - 14,
                            top: (a.center.dy + b.center.dy) / 2 - 14,
                            child: _ConflictMarker(dep: d, onTap: () => widget.onSelect(d.brick)),
                          ),
                      ],
                    ),
                  ),
                ),
              ),
              PositionedDirectional(
                end: NasaqSpace.s4,
                bottom: NasaqSpace.s4,
                child: CanvasMinimap(
                  key: const ValueKey('waves-minimap'),
                  controller: _tc,
                  rects: [..._lastRects, ...cards.values],
                  selected: [for (final _ in _lastRects) false, for (final c in cards.keys) c == widget.selected],
                  viewSize: _viewSize,
                  onJump: _centreOn,
                ),
              ),
            ],
          );
        },
      ),
    );
  }

  Widget _lane(BuildContext context, WaveLane l, Rect at) {
    final key = assignLaneKey(l.id);
    final header = WaveLaneHeader(lane: l, plus: widget.plus);
    return Container(
      key: ValueKey('wave-lane-${l.id}'),
      width: l.size.width,
      height: l.size.height,
      decoration: BoxDecoration(
        color: l.wave?.foundation ?? false ? context.tokens.primarySoft : context.tokens.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(
          color: l.wave == null
              ? context.tokens.danger
              : (l.wave!.foundation ? context.tokens.onPrimarySoft : context.tokens.border),
          width: l.wave?.foundation ?? false ? 2 : 1,
        ),
      ),
      alignment: Alignment.topCenter,
      child: GestureDetector(
        onPanStart: widget.readOnly
            ? null
            : (_) => setState(() {
                _dragId = key;
                _dragPos = at.topLeft;
              }),
        onPanUpdate: widget.readOnly
            ? null
            : (d) => setState(() {
                final p = _dragPos + d.delta;
                _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
              }),
        onPanEnd: widget.readOnly ? null : (_) => _endDrag(),
        onPanCancel: widget.readOnly ? null : _endDrag,
        child: MouseRegion(
          cursor: _dragId == key ? SystemMouseCursors.grabbing : SystemMouseCursors.grab,
          child: header,
        ),
      ),
    );
  }

  Widget _card(BuildContext context, String code) {
    final plus = widget.plus;
    return GestureDetector(
      key: ValueKey('assign-node-$code'),
      onTap: () => widget.onSelect(code),
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: Opacity(
          key: widget.dimmed.contains(code) ? ValueKey('assign-dimmed-$code') : null,
          opacity: widget.dimmed.contains(code) ? 0.25 : 1,
          child: AssignBrickCard(
            code: code,
            node: widget.plan?.node(code),
            assignment: plus.assignments[code],
            unassignable: plus.unassignableFor(code),
            deferred: plus.deferred.contains(code),
            stale: widget.stale.contains(code),
            overCap: plus.budget.overBrickCap.contains(code),
            selected: widget.selected == code,
            mark: widget.marks[code],
          ),
        ),
      ),
    );
  }
}

/// A lane's header: the wave id, its kind, how many bricks, review minutes and cost, and why bricks
/// were moved out of it.
class WaveLaneHeader extends StatelessWidget {
  const WaveLaneHeader({super.key, required this.lane, required this.plus});
  final WaveLane lane;
  final MimarPlus plus;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final w = lane.wave;
    final foundation = w?.foundation ?? false;
    final cost = plus.costOf(lane.bricks);
    final fg = foundation ? t.onPrimarySoft : t.text;
    return Container(
      height: _laneHeader,
      padding: const EdgeInsets.fromLTRB(_lanePad + 4, NasaqSpace.s3, _lanePad + 4, NasaqSpace.s2),
      child: Directionality(
        textDirection: appDir,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                if (w != null)
                  Text(
                    w.id,
                    style: context.mono(color: fg, size: 15, weight: FontWeight.w500),
                  )
                else
                  NasaqIcon('warning', size: 16, color: t.danger),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Text(
                    w == null ? s.offWave : s.waveKind(w.kind),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: context.text.labelMedium?.copyWith(color: fg),
                  ),
                ),
                if (w != null && w.reasons.isNotEmpty)
                  Tooltip(
                    message: w.reasons.join('\n'),
                    child: NasaqIcon('info', key: ValueKey('wave-reasons-${w.id}'), size: 14, color: t.warning),
                  ),
              ],
            ),
            const SizedBox(height: 2),
            Text(
              [
                s.brickCount(lane.bricks.length),
                if (w?.reviewMin != null) s.reviewMinShort(w!.reviewMin!),
                if (cost != null) s.usd(cost),
              ].join(' · '),
              key: ValueKey('wave-stats-${lane.id}'),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: context.text.labelSmall?.copyWith(color: foundation ? t.onPrimarySoft : t.textMuted),
            ),
          ],
        ),
      ),
    );
  }
}

/// A touch-set conflict that split two bricks into waves: a marker on the line between them, with
/// the reason on hover or focus.
class _ConflictMarker extends StatelessWidget {
  const _ConflictMarker({required this.dep, required this.onTap});
  final AddedDependency dep;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final tip = context.s.conflictTip(dep.after, dep.brick, dep.reason);
    return Tooltip(
      message: tip,
      child: Semantics(
        button: true,
        label: tip,
        child: Material(
          color: t.warningSoft,
          shape: CircleBorder(side: BorderSide(color: t.warning, width: 1.5)),
          child: InkWell(
            key: ValueKey('conflict-${dep.after}-${dep.brick}'),
            customBorder: const CircleBorder(),
            onTap: onTap,
            child: SizedBox.square(
              dimension: 28,
              child: Center(child: NasaqIcon('diff', size: 14, color: t.warning)),
            ),
          ),
        ),
      ),
    );
  }
}

/// Dependency curves between cards (dashed), and the added dependencies of touch-set conflicts in
/// the warning colour, over a dot grid.
class _WaveEdgePainter extends CustomPainter {
  _WaveEdgePainter({
    required this.deps,
    required this.conflicts,
    required this.grid,
    required this.dep,
    required this.conflict,
  });
  final List<(Rect, Rect)> deps, conflicts;
  final Color grid, dep, conflict;

  @override
  void paint(Canvas canvas, Size size) {
    final dots = Paint()
      ..color = grid
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    const step = 32.0;
    canvas.drawPoints(PointMode.points, [
      for (var x = step; x < size.width; x += step)
        for (var y = step; y < size.height; y += step) Offset(x, y),
    ], dots);
    void curve(Rect from, Rect to, Paint p, {bool dashed = true}) {
      final a = from.centerRight, b = to.centerLeft;
      final back = b.dx < a.dx;
      final bend = math.max(32.0, (b.dx - a.dx).abs() / 2);
      final path = Path()
        ..moveTo(a.dx, a.dy)
        ..cubicTo(a.dx + bend, a.dy, back ? b.dx - bend : b.dx - bend, b.dy, b.dx, b.dy);
      if (dashed) {
        for (final m in path.computeMetrics()) {
          var d = 0.0;
          while (d < m.length) {
            canvas.drawPath(m.extractPath(d, math.min(d + 6, m.length)), p);
            d += 10;
          }
        }
      } else {
        canvas.drawPath(path, p);
      }
      canvas.drawPath(
        Path()
          ..moveTo(b.dx - 8, b.dy - 5)
          ..lineTo(b.dx, b.dy)
          ..lineTo(b.dx - 8, b.dy + 5),
        p,
      );
    }

    final depPaint = Paint()
      ..color = dep
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round;
    for (final (a, b) in deps) {
      curve(a, b, depPaint);
    }
    final conflictPaint = Paint()
      ..color = conflict
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    for (final (a, b) in conflicts) {
      curve(a, b, conflictPaint, dashed: false);
    }
  }

  @override
  bool shouldRepaint(_WaveEdgePainter old) =>
      old.deps.length != deps.length ||
      old.conflicts.length != conflicts.length ||
      [for (var i = 0; i < deps.length; i++) old.deps[i] != deps[i]].any((x) => x) ||
      [for (var i = 0; i < conflicts.length; i++) old.conflicts[i] != conflicts[i]].any((x) => x) ||
      old.grid != grid;
}

/// A dashed rounded outline: a stale assignment (pipeline.md §14.3).
class _DashedBorder extends CustomPainter {
  _DashedBorder(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    final path = Path()..addRRect(RRect.fromRectAndRadius(Offset.zero & size, const Radius.circular(NasaqRadius.md)));
    for (final m in path.computeMetrics()) {
      var d = 0.0;
      while (d < m.length) {
        canvas.drawPath(m.extractPath(d, math.min(d + 8, m.length)), p);
        d += 14;
      }
    }
  }

  @override
  bool shouldRepaint(_DashedBorder old) => old.color != color;
}

/// One brick on the waves canvas: code, difficulty (with its factors on hover or focus), title,
/// route and model, fallback and escalation, agent, worktree and verifier, Hiraf, tools, MCP and
/// connections, cost, and its stale (dashed) and pinned marks. A brick that can't be assigned says
/// why.
class AssignBrickCard extends StatelessWidget {
  const AssignBrickCard({
    super.key,
    required this.code,
    required this.node,
    required this.assignment,
    this.unassignable = const [],
    this.deferred = false,
    this.stale = false,
    this.overCap = false,
    this.selected = false,
    this.mark,
  });
  final String code;
  final PlanNode? node;
  final BrickAssignment? assignment;
  final List<Unassignable> unassignable;
  final bool deferred, stale, overCap, selected;
  final String? mark;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final a = assignment;
    final title = node?.title ?? '';
    final blocked = unassignable.isNotEmpty;
    final muted = context.text.labelSmall?.copyWith(color: t.textMuted);
    final border = selected
        ? t.focus
        : mark != null
        ? t.warning
        : blocked
        ? t.danger
        : t.borderStrong;
    final body = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Text(
              code,
              style: context.mono(
                size: 12,
                weight: FontWeight.w500,
                color: code.startsWith('0.') ? t.onPrimarySoft : t.text,
              ),
            ),
            const SizedBox(width: NasaqSpace.s2),
            if (a != null) DifficultyChip(a.difficulty, code: code),
            const Spacer(),
            Directionality(
              textDirection: appDir,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (a?.model.pin != null) ...[
                    PinMark(a!.model.pin!, code: code, compact: true),
                    const SizedBox(width: 3),
                  ],
                  if (stale) StaleChip(code: code, compact: true),
                ],
              ),
            ),
          ],
        ),
        const SizedBox(height: NasaqSpace.s1),
        Text(
          title.isEmpty ? code : title,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          textDirection: directionOf(title, appDir),
          style: context.text.labelLarge,
        ),
        const SizedBox(height: NasaqSpace.s1),
        if (a == null)
          Expanded(
            child: Directionality(
              textDirection: appDir,
              child: Text(
                blocked ? unassignable.first.reason : (deferred ? s.deferredLabel : s.notAssigned),
                maxLines: 3,
                overflow: TextOverflow.ellipsis,
                style: context.text.bodySmall?.copyWith(color: blocked ? t.danger : t.textMuted),
              ),
            ),
          )
        else ...[
          Row(
            children: [
              RouteChip(a.model.route, human: a.human),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(
                  a.model.resolved == null ? '' : shortModel(a.model.resolved!),
                  key: ValueKey('model-$code'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: context.mono(size: 12),
                ),
              ),
            ],
          ),
          const SizedBox(height: 2),
          Text(
            [
              if (a.model.fallback.isNotEmpty) '↳ ${a.model.fallback.map(shortModel).join(', ')}',
              if (!a.model.escalate.isEmpty) '⇡ ${a.model.escalate.afterFailures ?? '?'}× → ${a.model.escalate.to}',
            ].join('   '),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: context.mono(size: 11, color: t.textMuted),
          ),
          const SizedBox(height: NasaqSpace.s1),
          Row(
            children: [
              NasaqIcon('agent', size: 12, color: t.textMuted),
              const SizedBox(width: 3),
              Flexible(
                child: Text(
                  shortAgent(a.agent),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: context.mono(size: 11),
                ),
              ),
              if (a.worktree) ...[
                const SizedBox(width: NasaqSpace.s2),
                Tooltip(
                  message: s.worktreeTip,
                  child: NasaqIcon('branch', key: ValueKey('worktree-$code'), size: 12, color: t.textMuted),
                ),
              ],
              if (a.verifier != null) ...[
                const SizedBox(width: NasaqSpace.s2),
                NasaqIcon('eye', size: 12, color: t.textMuted),
                const SizedBox(width: 3),
                Flexible(
                  child: Text(
                    a.verifier!.resolved == null ? shortAgent(a.verifier!.agent) : shortModel(a.verifier!.resolved!),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: context.mono(size: 11, color: t.textMuted),
                  ),
                ),
              ],
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          // Chips that don't fit are cut, never overflow the card.
          Expanded(
            child: ClipRect(
              child: SingleChildScrollView(
                physics: const NeverScrollableScrollPhysics(),
                child: Wrap(
                  spacing: NasaqSpace.s1,
                  runSpacing: NasaqSpace.s1,
                  children: [
                    AssignTagChips(items: a.hiraf, icon: 'sparkle'),
                    AssignTagChips(items: a.mcp, icon: 'link'),
                    AssignTagChips(items: a.connections, icon: 'globe'),
                    AssignTagChips(items: a.tools, icon: 'terminal'),
                  ],
                ),
              ),
            ),
          ),
        ],
        Directionality(
          textDirection: appDir,
          child: Row(
            children: [
              if (node != null) BrickKindChip(node!.kind),
              const Spacer(),
              if (a?.estimate.aiCostUsd != null)
                Text(
                  s.usd(a!.estimate.aiCostUsd!),
                  key: ValueKey('cost-$code'),
                  style: (overCap ? context.text.labelMedium?.copyWith(color: t.danger) : muted),
                )
              else if (a != null)
                Text(s.noPrice, style: muted?.copyWith(color: t.warning)),
            ],
          ),
        ),
      ],
    );
    final card = Container(
      key: ValueKey('assign-card-$code'),
      width: assignBrickSize.width,
      height: assignBrickSize.height,
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: selected ? t.raised : (blocked ? t.dangerSoft : t.surface),
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: stale && !selected
            ? null
            : Border.all(color: border, width: selected || blocked || mark != null ? 2 : 1),
      ),
      child: body,
    );
    return Semantics(
      button: true,
      selected: selected,
      label: [code, title, if (stale) s.staleLabel, if (a?.model.pin != null) s.pinnedLabel].join(' '),
      child: stale && !selected
          ? CustomPaint(foregroundPainter: _DashedBorder(t.warning), child: card)
          : (deferred ? Opacity(opacity: 0.6, child: card) : card),
    );
  }
}

/// How the table is sorted.
enum AssignSort { wave, code, difficulty, cost }

/// The same assignment as a sortable list (by wave, code, difficulty or cost): easier on small
/// screens and with the keyboard (↑ ↓ move, Enter selects).
class AssignTable extends StatefulWidget {
  const AssignTable({
    super.key,
    required this.plus,
    required this.plan,
    required this.stale,
    required this.selected,
    required this.onSelect,
    this.marks = const {},
  });
  final MimarPlus plus;
  final MimarPlan? plan;
  final Set<String> stale;
  final String? selected;
  final ValueChanged<String> onSelect;
  final Map<String, String> marks;

  @override
  State<AssignTable> createState() => _AssignTableState();
}

class _AssignTableState extends State<AssignTable> {
  final _focus = FocusNode(debugLabel: 'assign-table');
  AssignSort _sort = AssignSort.wave;
  bool _desc = false;

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  int _waveIndex(String code) {
    final w = widget.plus.waveOf(code);
    if (w == null) return 1 << 20;
    return widget.plus.waves.indexWhere((x) => x.id == w);
  }

  List<String> _rows() {
    final p = widget.plus;
    final rows = [...p.bricks];
    int byCode(String a, String b) {
      final x = a.split('.').map((e) => int.tryParse(e) ?? 0).toList();
      final y = b.split('.').map((e) => int.tryParse(e) ?? 0).toList();
      for (var i = 0; i < math.min(x.length, y.length); i++) {
        if (x[i] != y[i]) return x[i].compareTo(y[i]);
      }
      return x.length.compareTo(y.length);
    }

    int cmp(String a, String b) {
      final r = switch (_sort) {
        AssignSort.wave => _waveIndex(a).compareTo(_waveIndex(b)),
        AssignSort.code => byCode(a, b),
        AssignSort.difficulty => (p.assignments[a]?.difficulty.score ?? -1).compareTo(
          p.assignments[b]?.difficulty.score ?? -1,
        ),
        AssignSort.cost => (p.assignments[a]?.estimate.aiCostUsd ?? -1).compareTo(
          p.assignments[b]?.estimate.aiCostUsd ?? -1,
        ),
      };
      final tie = r == 0 ? byCode(a, b) : r;
      return _desc && r != 0 ? -tie : tie;
    }

    rows.sort(cmp);
    return rows;
  }

  void _sortBy(AssignSort s) => setState(() {
    if (_sort == s) {
      _desc = !_desc;
    } else {
      _sort = s;
      _desc = s == AssignSort.difficulty || s == AssignSort.cost;
    }
  });

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final rows = _rows();
    if (rows.isEmpty) return KeyEventResult.ignored;
    final i = rows.indexOf(widget.selected ?? '');
    final k = e.logicalKey;
    if (k == LogicalKeyboardKey.arrowDown) {
      widget.onSelect(rows[(i + 1).clamp(0, rows.length - 1)]);
    } else if (k == LogicalKeyboardKey.arrowUp) {
      widget.onSelect(rows[(i - 1).clamp(0, rows.length - 1)]);
    } else if (k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.space) {
      if (i < 0) widget.onSelect(rows.first);
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final rows = _rows();
    Widget head(String label, AssignSort? sort, {double? width, int flex = 0}) {
      final active = sort != null && sort == _sort;
      final text = Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Flexible(
            child: Text(
              label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: context.text.labelSmall?.copyWith(color: active ? t.text : t.textMuted),
            ),
          ),
          if (active) ...[
            const SizedBox(width: 2),
            Text(_desc ? '↓' : '↑', style: context.text.labelSmall?.copyWith(color: t.text)),
          ],
        ],
      );
      final cell = sort == null
          ? text
          : InkWell(
              key: ValueKey('sort-${sort.name}'),
              onTap: () => _sortBy(sort),
              borderRadius: BorderRadius.circular(NasaqRadius.xs),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s1),
                child: text,
              ),
            );
      return flex > 0 ? Expanded(flex: flex, child: cell) : SizedBox(width: width, child: cell);
    }

    return Focus(
      focusNode: _focus,
      autofocus: true,
      onKeyEvent: _key,
      child: ColoredBox(
        color: t.surface,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(
              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
              decoration: BoxDecoration(
                border: Border(bottom: BorderSide(color: t.border)),
              ),
              child: Row(
                children: [
                  head(s.colCode, AssignSort.code, width: 84),
                  head(s.colTitle, null, flex: 3),
                  head(s.colWave, AssignSort.wave, width: 64),
                  head(s.colDifficulty, AssignSort.difficulty, width: 84),
                  head(s.colModel, null, flex: 2),
                  head(s.colCost, AssignSort.cost, width: 76),
                  head('', null, width: 92),
                ],
              ),
            ),
            Expanded(
              child: ListView.builder(
                key: const ValueKey('assign-table'),
                itemCount: rows.length,
                itemBuilder: (context, i) => _row(context, rows[i]),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _row(BuildContext context, String code) {
    final s = context.s;
    final t = context.tokens;
    final p = widget.plus;
    final a = p.assignments[code];
    final title = widget.plan?.node(code)?.title ?? '';
    final selected = widget.selected == code;
    final blocked = p.unassignableFor(code).isNotEmpty;
    final stale = widget.stale.contains(code);
    final wave = p.waveOf(code);
    return InkWell(
      key: ValueKey('assign-row-$code'),
      onTap: () {
        _focus.requestFocus();
        widget.onSelect(code);
      },
      child: Container(
        height: 40,
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3),
        color: selected ? t.primarySoft : (widget.marks[code] != null ? t.warningSoft : null),
        child: Row(
          children: [
            SizedBox(
              width: 84,
              child: Text(code, style: context.mono(size: 12, weight: FontWeight.w500)),
            ),
            Expanded(
              flex: 3,
              child: Text(
                title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textDirection: directionOf(title, Directionality.of(context)),
                style: context.text.bodyMedium,
              ),
            ),
            SizedBox(
              width: 64,
              child: Text(wave ?? '—', style: context.mono(size: 12, color: wave == 'W0' ? t.onPrimarySoft : t.text)),
            ),
            SizedBox(
              width: 84,
              child: Align(
                alignment: AlignmentDirectional.centerStart,
                child: a == null ? const SizedBox.shrink() : DifficultyChip(a.difficulty, code: 'row-$code'),
              ),
            ),
            Expanded(
              flex: 2,
              child: a == null
                  ? Text(
                      blocked ? s.cantAssign : s.notAssigned,
                      style: context.text.labelSmall?.copyWith(color: blocked ? t.danger : t.textMuted),
                    )
                  : Row(
                      children: [
                        RouteChip(a.model.route, human: a.human),
                        const SizedBox(width: NasaqSpace.s2),
                        Expanded(
                          child: Text(
                            a.model.resolved == null ? '' : shortModel(a.model.resolved!),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: context.mono(size: 12),
                          ),
                        ),
                      ],
                    ),
            ),
            SizedBox(
              width: 76,
              child: Text(
                a?.estimate.aiCostUsd == null ? '—' : s.usd(a!.estimate.aiCostUsd!),
                style: context.text.labelMedium?.copyWith(
                  color: p.budget.overBrickCap.contains(code) ? t.danger : t.text,
                ),
              ),
            ),
            SizedBox(
              width: 92,
              child: Wrap(
                spacing: 3,
                children: [
                  if (a?.model.pin != null) NasaqIcon('pin', size: 14, color: t.info),
                  if (stale) NasaqIcon('clock', size: 14, color: t.warning),
                  if (blocked) NasaqIcon('warning', size: 14, color: t.danger),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
