import 'dart:math' as math;
import 'dart:ui' show PointMode;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/env_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'board_view.dart' show CanvasMinimap;
import 'env_widgets.dart';

/// The size of a step card on the environment canvas, in canvas units.
const envStepSize = Size(272, 156);

const _laneHeader = 56.0, _lanePad = 12.0, _cardGap = 14.0, _laneGap = 56.0, _margin = 40.0;
const _minimapReserve = 140.0;
const _readableZoom = 0.6;

/// The lanes steps are grouped in, in the order they run.
const envLanes = ['folder', 'runtimes', 'hiraf', 'connections', 'services', 'other', 'finish'];

/// The lane a step of [kind] goes in.
String envLaneOf(String kind) => switch (kind) {
  'workspace' || 'git' || 'scaffold' || 'isolation' => 'folder',
  'runtime' || 'tool' => 'runtimes',
  'hirfa' => 'hiraf',
  'connection' || 'mcp' => 'connections',
  'service' => 'services',
  'asas' || 'readiness' || 'lock' => 'finish',
  _ => 'other',
};

/// The layout key of lane [id] on the canvas (`env:runtimes`).
String envLaneKey(String id) => 'env:$id';

/// One lane as drawn: its steps in order, where it sits by default and its size.
final class EnvLane {
  const EnvLane({required this.id, required this.steps, required this.home, required this.size});
  final String id;
  final List<EnvStep> steps;
  final Offset home;
  final Size size;
}

/// The plan's steps in lanes left to right (folder, runtimes and tools, Hiraf, connections and MCP,
/// services, then the finish), each lane's steps top down in the order they run.
List<EnvLane> layoutEnv(EnvPlan plan) {
  final by = <String, List<EnvStep>>{};
  for (final s in plan.steps) {
    by.putIfAbsent(envLaneOf(s.kind), () => []).add(s);
  }
  final laneW = envStepSize.width + 2 * _lanePad;
  var x = _margin;
  return [
    for (final id in envLanes)
      if (by[id] case final steps?)
        () {
          final l = EnvLane(
            id: id,
            steps: steps,
            home: Offset(x, _margin),
            size: Size(laneW, _laneHeader + steps.length * (envStepSize.height + _cardGap) - _cardGap + _lanePad),
          );
          x += laneW + _laneGap;
          return l;
        }(),
  ];
}

Offset _cardAt(Offset lane, int i) => lane + Offset(_lanePad, _laneHeader + i * (envStepSize.height + _cardGap));

/// C7, the environment plan on a pan-and-zoom canvas: a lane per kind of step, a card per step with
/// its order, change, state, what it needs and, for connection (Wasla) and MCP nodes, their health.
/// Arrows join the steps in the order they run (solid once done). Dragging a lane's header moves
/// it; positions are saved in the board layout as `env:<lane>`.
class EnvCanvas extends StatefulWidget {
  const EnvCanvas({
    super.key,
    required this.session,
    required this.plan,
    required this.selected,
    required this.onSelect,
    this.fitSignal,
  });
  final WorkspaceSession session;
  final EnvPlan plan;
  final String? selected;
  final ValueChanged<String> onSelect;
  final ValueNotifier<int>? fitSignal;

  @override
  State<EnvCanvas> createState() => _EnvCanvasState();
}

class _EnvCanvasState extends State<EnvCanvas> {
  final _tc = TransformationController();
  Size _viewSize = Size.zero;
  bool _fitted = false;
  String? _dragId;
  Offset _dragPos = Offset.zero;
  List<Rect> _lastRects = const [];
  Map<String, Rect> _cards = const {};

  WorkspaceSession get session => widget.session;
  EnvModel get model => session.env;

  @override
  void initState() {
    super.initState();
    widget.fitSignal?.addListener(_fitNow);
  }

  @override
  void didUpdateWidget(EnvCanvas old) {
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

  void _reveal(String id) {
    final r = _cards[id];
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

  Offset _placed(EnvLane l) {
    final key = envLaneKey(l.id);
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
    final plan = widget.plan;
    final lanes = layoutEnv(plan);
    final laneRects = {for (final l in lanes) l.id: _placed(l) & l.size};
    final cards = <String, Rect>{
      for (final l in lanes)
        for (var i = 0; i < l.steps.length; i++) l.steps[i].id: _cardAt(laneRects[l.id]!.topLeft, i) & envStepSize,
    };
    _cards = cards;
    _lastRects = laneRects.values.toList();
    final bounds = _lastRects.isEmpty
        ? const Rect.fromLTWH(0, 0, 800, 600)
        : _lastRects.reduce((a, r) => a.expandToInclude(r));
    final order = <(Rect, Rect, bool)>[
      for (var i = 0; i + 1 < plan.steps.length; i++)
        if (cards[plan.steps[i].id] != null && cards[plan.steps[i + 1].id] != null)
          (cards[plan.steps[i].id]!, cards[plan.steps[i + 1].id]!, model.stateOf(plan.steps[i].id).settled),
    ];
    final size = Size(math.max(1600, bounds.right + 600), math.max(1000, bounds.bottom + 400));
    if (!_fitted && _lastRects.isNotEmpty) {
      _fitted = true;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _fit(_lastRects, readable: true);
      });
    }
    final index = {for (var i = 0; i < plan.steps.length; i++) plan.steps[i].id: i + 1};
    return Directionality(
      textDirection: TextDirection.ltr,
      child: LayoutBuilder(
        builder: (context, constraints) {
          _viewSize = constraints.biggest;
          return Stack(
            children: [
              Positioned.fill(
                child: InteractiveViewer(
                  key: const ValueKey('env-canvas'),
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
                            painter: _OrderPainter(edges: order, grid: t.border, done: t.success, next: t.borderStrong),
                          ),
                        ),
                        for (final l in lanes)
                          Positioned(
                            left: laneRects[l.id]!.left,
                            top: laneRects[l.id]!.top,
                            child: _lane(context, l, laneRects[l.id]!),
                          ),
                        for (final s in plan.steps)
                          if (cards[s.id] case final r?)
                            Positioned(left: r.left, top: r.top, child: _card(s, index[s.id]!)),
                      ],
                    ),
                  ),
                ),
              ),
              PositionedDirectional(
                end: NasaqSpace.s4,
                bottom: NasaqSpace.s4,
                child: CanvasMinimap(
                  key: const ValueKey('env-minimap'),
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

  Widget _lane(BuildContext context, EnvLane l, Rect at) {
    final s = context.s;
    final t = context.tokens;
    final key = envLaneKey(l.id);
    final done = l.steps.where((x) => model.stateOf(x.id).settled).length;
    return Container(
      key: ValueKey('env-lane-${l.id}'),
      width: l.size.width,
      height: l.size.height,
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      alignment: Alignment.topCenter,
      child: GestureDetector(
        onPanStart: (_) => setState(() {
          _dragId = key;
          _dragPos = at.topLeft;
        }),
        onPanUpdate: (d) => setState(() {
          final p = _dragPos + d.delta;
          _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
        }),
        onPanEnd: (_) => _endDrag(),
        onPanCancel: _endDrag,
        child: MouseRegion(
          cursor: _dragId == key ? SystemMouseCursors.grabbing : SystemMouseCursors.grab,
          child: Container(
            height: _laneHeader,
            padding: const EdgeInsets.fromLTRB(_lanePad + 4, NasaqSpace.s3, _lanePad + 4, NasaqSpace.s2),
            child: Directionality(
              textDirection: s.isArabic ? TextDirection.rtl : TextDirection.ltr,
              child: Row(
                children: [
                  NasaqIcon(_laneIcon(l.id), size: 16, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(
                    child: Text(
                      s.envLane(l.id),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: context.text.labelLarge,
                    ),
                  ),
                  Text(
                    s.envLaneDone(done, l.steps.length),
                    key: ValueKey('env-lane-stats-${l.id}'),
                    style: context.text.labelSmall?.copyWith(color: done == l.steps.length ? t.success : t.textMuted),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _card(EnvStep step, int n) => GestureDetector(
    key: ValueKey('env-node-${step.id}'),
    onTap: () => widget.onSelect(step.id),
    child: MouseRegion(
      cursor: SystemMouseCursors.click,
      child: EnvStepCard(
        step: step,
        index: n,
        state: model.stateOf(step.id),
        selected: widget.selected == step.id,
        leftOut: model.stagedRemove.contains(step.id),
      ),
    ),
  );
}

String _laneIcon(String lane) => switch (lane) {
  'folder' => 'folder',
  'runtimes' => 'terminal',
  'hiraf' => 'sparkle',
  'connections' => 'globe',
  'services' => 'sandbox',
  'finish' => 'checkpoint',
  _ => 'more',
};

/// The icon of a step of [kind].
String envKindIcon(String kind) => switch (kind) {
  'workspace' => 'folder',
  'git' => 'branch',
  'scaffold' => 'repo',
  'isolation' => 'shield',
  'runtime' => 'terminal',
  'tool' => 'settings',
  'hirfa' => 'sparkle',
  'connection' => 'globe',
  'mcp' => 'link',
  'service' => 'sandbox',
  'asas' => 'file',
  'readiness' => 'checkpoint',
  'lock' => 'lock',
  _ => 'more',
};

/// One step on the canvas: its order and id, change, title, state with attempts, and what it
/// needs (approval, a person, a secret, Docker). A connection or MCP node shows its health: the
/// test's evidence, or why it isn't connected.
class EnvStepCard extends StatelessWidget {
  const EnvStepCard({
    super.key,
    required this.step,
    required this.index,
    required this.state,
    this.selected = false,
    this.leftOut = false,
  });
  final EnvStep step;
  final int index;
  final EnvStepState state;
  final bool selected, leftOut;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final st = state.state;
    final (_, fg, _) = envStateStyle(t, st);
    final border = selected
        ? t.focus
        : switch (st) {
            'failed' => t.danger,
            'needs_input' => t.warning,
            'running' => t.info,
            'done' => t.success,
            _ => t.borderStrong,
          };
    final health = _health(context);
    final line = health ?? state.message ?? state.evidence ?? (st == 'skipped' ? state.reason : null) ?? state.error;
    final card = Container(
      key: ValueKey('env-card-${step.id}'),
      width: envStepSize.width,
      height: envStepSize.height,
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: selected ? t.raised : (st == 'failed' ? t.dangerSoft : t.surface),
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: border, width: selected || st == 'failed' || st == 'needs_input' ? 2 : 1),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Text('$index', style: context.mono(size: 11, color: t.textSubtle)),
              const SizedBox(width: NasaqSpace.s2),
              NasaqIcon(envKindIcon(step.kind), size: 14, color: t.textMuted),
              const SizedBox(width: NasaqSpace.s1),
              Expanded(
                child: Text(
                  step.id,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: context.mono(size: 12, weight: FontWeight.w500),
                ),
              ),
              EnvChangeMark(step.change),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            step.title.isEmpty ? step.id : step.title,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            textDirection: directionOf(step.title, appDir),
            style: context.text.labelLarge,
          ),
          const Spacer(),
          if (line != null)
            Text(
              line,
              key: ValueKey('env-line-${step.id}'),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              textDirection: directionOf(line, appDir),
              style: context.text.labelSmall?.copyWith(color: health != null ? fg : t.textMuted),
            ),
          const SizedBox(height: NasaqSpace.s1),
          Directionality(
            textDirection: appDir,
            child: Row(
              children: [
                Flexible(child: EnvStateChip(st)),
                if (state.attempts > 1) ...[
                  const SizedBox(width: NasaqSpace.s1),
                  Text(s.attemptsShort(state.attempts), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                ],
                const Spacer(),
                if (leftOut)
                  Text(s.leftOut, style: context.text.labelSmall?.copyWith(color: t.warning))
                else ...[
                  if (step.needsApproval) _mark(context, 'shield', s.needsApprovalTip),
                  if (!step.canAuto) _mark(context, 'user', s.byYouTip),
                  if (step.secrets.isNotEmpty) _mark(context, 'key', s.needsSecretTip(step.secrets.join(', '))),
                  if (step.needs.contains('docker')) _mark(context, 'sandbox', s.needsDockerTip),
                  if (step.needs.contains('network')) _mark(context, 'globe', s.needsNetworkTip),
                ],
              ],
            ),
          ),
        ],
      ),
    );
    return Semantics(
      button: true,
      selected: selected,
      label: '$index ${step.id} ${step.title} ${s.envState(st)}',
      child: st == 'skipped' || leftOut ? Opacity(opacity: 0.55, child: card) : card,
    );
  }

  /// A connection or MCP node's health line, null for other steps.
  String? _health(BuildContext context) {
    if (!step.isConnection) return null;
    final s = context.s;
    return switch (state.state) {
      'done' => s.healthOk(state.evidence ?? ''),
      'failed' => s.healthFailed(state.error ?? ''),
      'needs_input' => step.secrets.isNotEmpty ? s.healthNeedsSecret : (state.ask?.text ?? s.stepNeedsYou),
      'running' => step.kind == 'mcp' ? s.healthStarting : s.healthTesting,
      'skipped' => null,
      _ => s.healthUntested,
    };
  }

  Widget _mark(BuildContext context, String icon, String tip) => Padding(
    padding: const EdgeInsetsDirectional.only(start: 3),
    child: Tooltip(
      message: tip,
      child: NasaqIcon(icon, size: 13, color: context.tokens.textMuted),
    ),
  );
}

/// Arrows from each step to the next one in order, solid once the first is done, over a dot grid.
class _OrderPainter extends CustomPainter {
  _OrderPainter({required this.edges, required this.grid, required this.done, required this.next});
  final List<(Rect, Rect, bool)> edges;
  final Color grid, done, next;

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
    for (final (a, b, settled) in edges) {
      final p = Paint()
        ..color = settled ? done : next
        ..style = PaintingStyle.stroke
        ..strokeWidth = settled ? 2 : 1.5
        ..strokeCap = StrokeCap.round;
      final sameLane = (a.left - b.left).abs() < 1;
      final Path path;
      final Offset end;
      if (sameLane) {
        final from = a.bottomCenter, to = b.topCenter;
        end = to;
        path = Path()
          ..moveTo(from.dx, from.dy)
          ..lineTo(to.dx, to.dy);
        _draw(canvas, path, p, dashed: !settled);
        canvas.drawPath(
          Path()
            ..moveTo(end.dx - 5, end.dy - 8)
            ..lineTo(end.dx, end.dy)
            ..lineTo(end.dx + 5, end.dy - 8),
          p,
        );
      } else {
        final from = a.centerRight, to = b.centerLeft;
        end = to;
        final bend = math.max(32.0, (to.dx - from.dx).abs() / 2);
        path = Path()
          ..moveTo(from.dx, from.dy)
          ..cubicTo(from.dx + bend, from.dy, to.dx - bend, to.dy, to.dx, to.dy);
        _draw(canvas, path, p, dashed: !settled);
        canvas.drawPath(
          Path()
            ..moveTo(end.dx - 8, end.dy - 5)
            ..lineTo(end.dx, end.dy)
            ..lineTo(end.dx - 8, end.dy + 5),
          p,
        );
      }
    }
  }

  void _draw(Canvas canvas, Path path, Paint p, {required bool dashed}) {
    if (!dashed) {
      canvas.drawPath(path, p);
      return;
    }
    for (final m in path.computeMetrics()) {
      var d = 0.0;
      while (d < m.length) {
        canvas.drawPath(m.extractPath(d, math.min(d + 6, m.length)), p);
        d += 10;
      }
    }
  }

  @override
  bool shouldRepaint(_OrderPainter old) =>
      old.edges.length != edges.length ||
      [for (var i = 0; i < edges.length; i++) old.edges[i] != edges[i]].any((x) => x) ||
      old.grid != grid;
}

/// The same plan as a list in the order the steps run: easier on small screens and with the
/// keyboard (↑ ↓ move).
class EnvTable extends StatefulWidget {
  const EnvTable({super.key, required this.model, required this.plan, required this.selected, required this.onSelect});
  final EnvModel model;
  final EnvPlan plan;
  final String? selected;
  final ValueChanged<String> onSelect;

  @override
  State<EnvTable> createState() => _EnvTableState();
}

class _EnvTableState extends State<EnvTable> {
  final _focus = FocusNode(debugLabel: 'env-table');

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final rows = [for (final s in widget.plan.steps) s.id];
    if (rows.isEmpty) return KeyEventResult.ignored;
    final i = rows.indexOf(widget.selected ?? '');
    final k = e.logicalKey;
    if (k == LogicalKeyboardKey.arrowDown) {
      widget.onSelect(rows[(i + 1).clamp(0, rows.length - 1)]);
    } else if (k == LogicalKeyboardKey.arrowUp) {
      widget.onSelect(rows[(i - 1).clamp(0, rows.length - 1)]);
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    Widget head(String label, {double? width, int flex = 0}) {
      final text = Text(
        label,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: context.text.labelSmall?.copyWith(color: t.textMuted),
      );
      return flex > 0 ? Expanded(flex: flex, child: text) : SizedBox(width: width, child: text);
    }

    final steps = widget.plan.steps;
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
                  head('#', width: 32),
                  head(s.colStep, width: 180),
                  head(s.colTitle, flex: 3),
                  head(s.colChange, width: 40),
                  head(s.colState, width: 128),
                  head(s.colNeeds, width: 96),
                ],
              ),
            ),
            Expanded(
              child: ListView.builder(
                key: const ValueKey('env-table'),
                itemCount: steps.length,
                itemBuilder: (context, i) => _row(context, steps[i], i + 1),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _row(BuildContext context, EnvStep step, int n) {
    final s = context.s;
    final t = context.tokens;
    final st = widget.model.stateOf(step.id);
    final selected = widget.selected == step.id;
    return InkWell(
      key: ValueKey('env-row-${step.id}'),
      onTap: () {
        _focus.requestFocus();
        widget.onSelect(step.id);
      },
      child: Container(
        height: 40,
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3),
        color: selected ? t.primarySoft : null,
        child: Row(
          children: [
            SizedBox(
              width: 32,
              child: Text('$n', style: context.mono(size: 12, color: t.textMuted)),
            ),
            SizedBox(width: 180, child: MonoText(step.id, size: 12, maxLines: 1, weight: FontWeight.w500)),
            Expanded(
              flex: 3,
              child: Text(
                step.title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textDirection: directionOf(step.title, Directionality.of(context)),
                style: context.text.bodyMedium,
              ),
            ),
            SizedBox(
              width: 40,
              child: Align(alignment: AlignmentDirectional.centerStart, child: EnvChangeMark(step.change)),
            ),
            SizedBox(
              width: 128,
              child: Align(alignment: AlignmentDirectional.centerStart, child: EnvStateChip(st.state, live: false)),
            ),
            SizedBox(
              width: 96,
              child: Wrap(
                spacing: 3,
                children: [
                  if (step.needsApproval) Tooltip(message: s.needsApprovalTip, child: _icon(context, 'shield')),
                  if (!step.canAuto) Tooltip(message: s.byYouTip, child: _icon(context, 'user')),
                  if (step.secrets.isNotEmpty)
                    Tooltip(message: s.needsSecretTip(step.secrets.join(', ')), child: _icon(context, 'key')),
                  if (step.needs.contains('docker'))
                    Tooltip(message: s.needsDockerTip, child: _icon(context, 'sandbox')),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _icon(BuildContext context, String icon) => NasaqIcon(icon, size: 14, color: context.tokens.textMuted);
}
