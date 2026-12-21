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
import 'board_view.dart' show CanvasMinimap;
import 'capabilities_view.dart' show TagChip;
import 'plan_widgets.dart';

/// The code the project (the tree's root) goes by in selections and findings.
const planProjectCode = 'project';

/// The size of each kind of node on the plan canvas, in canvas units.
/// The height the minimap takes at the bottom of the canvas, with its margin.
const _minimapReserve = 140.0;

/// The smallest zoom the tree opens at, where a card's text still reads.
const _readableZoom = 0.6;

const planProjectSize = Size(280, 104), planGroupSize = Size(260, 104), planBrickSize = Size(280, 168);

const _colGap = 56.0, _rowGap = 16.0, _margin = 40.0;

/// The layout key of node [code] on the canvas (`plan:1.2.1.3`, `plan:project`).
String planNodeKey(String code) => 'plan:$code';

/// One node of the plan as drawn: its code, depth, where it sits by default and its size.
final class PlanBox {
  const PlanBox({required this.code, required this.node, required this.depth, required this.home, required this.size});

  /// The node's code, or [planProjectCode].
  final String code;

  /// The node; null for the project.
  final PlanNode? node;
  final int depth;
  final Offset home;
  final Size size;
}

/// The plan as boxes, left to right by level (project, pillars, features, stories, bricks), each
/// parent centred on its children; the children of [collapsed] codes are left out.
List<PlanBox> layoutPlan(MimarPlan plan, Set<String> collapsed) {
  final out = <PlanBox>[];
  final colX = <double>[_margin];
  for (final w in [planProjectSize.width, planGroupSize.width, planGroupSize.width, planGroupSize.width]) {
    colX.add(colX.last + w + _colGap);
  }
  var cursor = _margin;
  Size sizeOf(PlanNode n) => n.isBrick ? planBrickSize : planGroupSize;

  // Places [n] and what it shows under it; returns (top, bottom) of its own box.
  (double, double) place(PlanNode n, int depth) {
    final size = sizeOf(n);
    final x = colX[math.min(depth, colX.length - 1)];
    final kids = collapsed.contains(n.id) ? const <PlanNode>[] : n.children;
    if (kids.isEmpty) {
      final y = cursor;
      cursor += size.height + _rowGap;
      out.add(PlanBox(code: n.id, node: n, depth: depth, home: Offset(x, y), size: size));
      return (y, y + size.height);
    }
    final start = cursor;
    final spans = [for (final c in kids) place(c, depth + 1)];
    final mid = (spans.first.$1 + spans.last.$2) / 2;
    final y = math.max(start, mid - size.height / 2);
    out.add(PlanBox(code: n.id, node: n, depth: depth, home: Offset(x, y), size: size));
    if (y + size.height + _rowGap > cursor) cursor = y + size.height + _rowGap;
    return (y, y + size.height);
  }

  final start = cursor;
  final pillars = collapsed.contains(planProjectCode) ? const <PlanNode>[] : plan.tree;
  final spans = [for (final p in pillars) place(p, 1)];
  final y = spans.isEmpty ? start : math.max(start, (spans.first.$1 + spans.last.$2) / 2 - planProjectSize.height / 2);
  out.insert(0, PlanBox(code: planProjectCode, node: null, depth: 0, home: Offset(colX[0], y), size: planProjectSize));
  return out;
}

/// The nodes the outline shows, in order, with their depth (the project at 0).
List<(String code, PlanNode? node, int depth)> outlineRows(MimarPlan plan, Set<String> collapsed) {
  final rows = <(String, PlanNode?, int)>[(planProjectCode, null, 0)];
  void add(PlanNode n, int depth) {
    rows.add((n.id, n, depth));
    if (collapsed.contains(n.id)) return;
    for (final c in n.children) {
      add(c, depth + 1);
    }
  }

  if (!collapsed.contains(planProjectCode)) {
    for (final p in plan.tree) {
      add(p, 1);
    }
  }
  return rows;
}

/// C3, the plan tree on a pan-and-zoom canvas: one card per node (project → pillars → features →
/// stories → bricks), joined parent to child, Asas marked, levels collapsible, the validator's
/// findings as badges, and the bricks' dependencies as dashed arcs when [showDeps]. Dragging a
/// card moves it; positions are saved in the board layout as `plan:<code>`. The canvas stays left
/// to right like code; its labels follow the language.
class PlanCanvas extends StatefulWidget {
  const PlanCanvas({
    super.key,
    required this.session,
    required this.plan,
    required this.validation,
    required this.collapsed,
    required this.selected,
    required this.onSelect,
    required this.onToggle,
    this.showDeps = true,
    this.marks = const {},
    this.dimmed = const {},
    this.readOnly = false,
    this.fitSignal,
  });
  final WorkspaceSession session;
  final MimarPlan plan;
  final PlanValidation validation;
  final Set<String> collapsed;
  final String? selected;
  final ValueChanged<String> onSelect;
  final ValueChanged<String> onToggle;
  final bool showDeps;

  /// How each node changed, when comparing revisions or previewing a proposal.
  final Map<String, String> marks;

  /// Nodes the canvas filters leave out: drawn faded.
  final Set<String> dimmed;

  /// An older revision: cards can't be dragged.
  final bool readOnly;

  /// Bumped to fit the tree into view.
  final ValueNotifier<int>? fitSignal;

  @override
  State<PlanCanvas> createState() => _PlanCanvasState();
}

class _PlanCanvasState extends State<PlanCanvas> {
  final _tc = TransformationController();
  Size _viewSize = Size.zero;
  bool _fitted = false;
  String? _dragId;
  Offset _dragPos = Offset.zero;
  List<Rect> _lastRects = const [];
  Map<String, Rect> _rectsByCode = const {};

  WorkspaceSession get session => widget.session;

  @override
  void initState() {
    super.initState();
    widget.fitSignal?.addListener(_fitNow);
  }

  @override
  void didUpdateWidget(PlanCanvas old) {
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

  /// Fits the tree in view. On open ([readable]) it never zooms out so far that cards can't be
  /// read: a big tree starts at its top start instead, and the minimap shows the rest.
  void _fit(List<Rect> rects, {bool readable = false}) {
    if (rects.isEmpty || _viewSize.isEmpty) return;
    final b = rects.reduce((a, r) => a.expandToInclude(r)).inflate(32);
    // Keep the tree above the minimap in the bottom corner.
    final h = math.max(_viewSize.height / 2, _viewSize.height - _minimapReserve);
    final fits = math.min(math.min(_viewSize.width / b.width, h / b.height), 1.0);
    final zoom = (readable ? math.max(fits, _readableZoom) : fits).clamp(0.2, 2.5);
    final w = b.width * zoom, hh = b.height * zoom;
    final x = w <= _viewSize.width ? (_viewSize.width - w) / 2 - b.left * zoom : -b.left * zoom;
    final y = hh <= h ? (h - hh) / 2 - b.top * zoom : -b.top * zoom;
    _tc.value = Matrix4.diagonal3Values(zoom, zoom, 1)..setTranslationRaw(x, y, 0);
  }

  /// Brings node [code] into view when it is outside it (selected from the outline or a link).
  void _reveal(String code) {
    final r = _rectsByCode[code];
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

  Offset _placed(PlanBox b) {
    final key = planNodeKey(b.code);
    if (_dragId == key) return _dragPos;
    final p = session.layout?.nodes[key];
    return p == null ? b.home : Offset(p.x, p.y);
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
    final boxes = layoutPlan(plan, widget.collapsed);
    final rects = {for (final b in boxes) b.code: _placed(b) & b.size};
    _lastRects = rects.values.toList();
    _rectsByCode = rects;
    final bounds = _lastRects.reduce((a, r) => a.expandToInclude(r));
    final parentOf = <String, String>{
      for (final b in boxes)
        if (b.node != null) b.code: plan.parentOf(b.code) ?? planProjectCode,
    };
    final edges = <(Rect, Rect)>[
      for (final e in parentOf.entries)
        if (rects[e.value] != null) (rects[e.value]!, rects[e.key]!),
    ];
    final deps = <(Rect, Rect)>[
      if (widget.showDeps)
        for (final b in boxes)
          if (b.node?.isBrick ?? false)
            for (final d in b.node!.dependsOn)
              if (rects[d] != null && d != b.code) (rects[d]!, rects[b.code]!),
    ];
    final size = Size(math.max(1600, bounds.right + 600), math.max(1000, bounds.bottom + 400));
    if (!_fitted) {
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
                  key: const ValueKey('plan-canvas'),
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
                            painter: _PlanEdgePainter(
                              edges: edges,
                              deps: deps,
                              grid: t.border,
                              edge: t.borderStrong,
                              dep: t.info,
                            ),
                          ),
                        ),
                        for (final b in boxes)
                          Positioned(
                            left: rects[b.code]!.left,
                            top: rects[b.code]!.top,
                            child: _draggable(context, b, rects[b.code]!.topLeft),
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
                  key: const ValueKey('plan-minimap'),
                  controller: _tc,
                  rects: _lastRects,
                  selected: [for (final b in boxes) b.code == widget.selected],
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

  Widget _draggable(BuildContext context, PlanBox b, Offset at) {
    final key = planNodeKey(b.code);
    final card = PlanNodeCard(
      plan: widget.plan,
      code: b.code,
      node: b.node,
      findings: widget.validation.on(b.code),
      selected: widget.selected == b.code,
      collapsed: widget.collapsed.contains(b.code),
      mark: widget.marks[b.code],
      onToggle: () => widget.onToggle(b.code),
    );
    return GestureDetector(
      key: ValueKey('plan-node-${b.code}'),
      onTap: () => widget.onSelect(b.code),
      onPanStart: widget.readOnly
          ? null
          : (_) => setState(() {
              _dragId = key;
              _dragPos = at;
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
        cursor: _dragId == key ? SystemMouseCursors.grabbing : SystemMouseCursors.click,
        child: widget.dimmed.contains(b.code)
            ? Opacity(key: ValueKey('plan-dimmed-${b.code}'), opacity: 0.25, child: card)
            : card,
      ),
    );
  }
}

/// Parent-to-child lines, and dependency arcs on the bricks' end side, over a dot grid.
class _PlanEdgePainter extends CustomPainter {
  _PlanEdgePainter({
    required this.edges,
    required this.deps,
    required this.grid,
    required this.edge,
    required this.dep,
  });
  final List<(Rect, Rect)> edges, deps;
  final Color grid, edge, dep;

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
    final line = Paint()
      ..color = edge
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round;
    for (final (p, c) in edges) {
      final a = p.centerRight, b = c.centerLeft;
      final bend = math.max(24.0, (b.dx - a.dx).abs() / 2);
      canvas.drawPath(
        Path()
          ..moveTo(a.dx, a.dy)
          ..cubicTo(a.dx + bend, a.dy, b.dx - bend, b.dy, b.dx, b.dy),
        line,
      );
    }
    final arc = Paint()
      ..color = dep
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round;
    for (final (from, to) in deps) {
      final a = from.centerRight, b = to.centerRight;
      final out = 40.0 + math.min(120.0, (b.dy - a.dy).abs() / 6);
      final path = Path()
        ..moveTo(a.dx, a.dy)
        ..cubicTo(a.dx + out, a.dy, b.dx + out, b.dy, b.dx, b.dy);
      for (final m in path.computeMetrics()) {
        var d = 0.0;
        while (d < m.length) {
          canvas.drawPath(m.extractPath(d, math.min(d + 6, m.length)), arc);
          d += 10;
        }
      }
      canvas.drawPath(
        Path()
          ..moveTo(b.dx + 8, b.dy - 5)
          ..lineTo(b.dx, b.dy)
          ..lineTo(b.dx + 8, b.dy + 5),
        arc,
      );
    }
  }

  @override
  bool shouldRepaint(_PlanEdgePainter old) =>
      old.edges.length != edges.length ||
      old.deps.length != deps.length ||
      [for (var i = 0; i < edges.length; i++) old.edges[i] != edges[i]].any((x) => x) ||
      [for (var i = 0; i < deps.length; i++) old.deps[i] != deps[i]].any((x) => x) ||
      old.grid != grid ||
      old.edge != edge;
}

/// One node of the plan as a card: code, type, title, findings, and for bricks the kind, risk,
/// human gate, estimate and status. Asas is tinted; superseded nodes are faded and struck through.
class PlanNodeCard extends StatelessWidget {
  const PlanNodeCard({
    super.key,
    required this.plan,
    required this.code,
    required this.node,
    required this.findings,
    this.selected = false,
    this.collapsed = false,
    this.mark,
    this.onToggle,
  });
  final MimarPlan plan;
  final String code;
  final PlanNode? node;
  final List<PlanFinding> findings;
  final bool selected, collapsed;

  /// `added`, `changed`, `moved` or `superseded` when comparing.
  final String? mark;
  final VoidCallback? onToggle;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final n = node;
    final size = n == null ? planProjectSize : (n.isBrick ? planBrickSize : planGroupSize);
    final asasPillar = n != null && n.type == 'pillar' && n.inAsas;
    final inAsas = n != null && n.inAsas;
    final hasKids = n == null ? plan.tree.isNotEmpty : n.children.isNotEmpty;
    final errors = findings.any((f) => f.isError);
    final (markBg, markFg) = mark == null ? (t.surface, t.borderStrong) : diffMarkColors(t, mark!);
    final borderColor = selected
        ? t.focus
        : mark != null
        ? markFg
        : errors
        ? t.danger
        : t.borderStrong;
    final title = n == null ? (plan.project.title.isEmpty ? s.planProject : plan.project.title) : n.title;
    final superseded = n?.superseded ?? false;
    final titleStyle = (n == null ? context.text.titleSmall : context.text.labelLarge)?.copyWith(
      decoration: superseded ? TextDecoration.lineThrough : null,
      color: superseded ? t.textMuted : t.text,
    );

    final header = Row(
      children: [
        // The project has no code (pillar 0 is Asas).
        if (n != null) ...[
          Text(
            code,
            style: context.mono(size: 12, weight: FontWeight.w500, color: inAsas ? t.onPrimarySoft : t.text),
          ),
          const SizedBox(width: NasaqSpace.s2),
        ],
        // Chips that don't fit are cut, never overflow the card.
        Expanded(
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            physics: const NeverScrollableScrollPhysics(),
            child: Row(
              children: [
                Directionality(
                  textDirection: appDir,
                  child: n == null ? PlanTypeChip(planProjectCode) : PlanTypeChip(n.type, asas: asasPillar),
                ),
                if (n?.isBrick ?? false) ...[const SizedBox(width: NasaqSpace.s1), BrickKindChip(n!.kind)],
              ],
            ),
          ),
        ),
        FindingBadges(findings: findings, code: code),
        if (hasKids)
          SizedBox(
            width: 24,
            height: 22,
            child: IconButton(
              key: ValueKey('toggle-$code'),
              tooltip: collapsed ? s.expand : s.collapse,
              padding: EdgeInsets.zero,
              iconSize: 14,
              onPressed: onToggle,
              icon: NasaqIcon(collapsed ? 'chevron-right' : 'chevron-down', size: 14, color: t.textMuted),
            ),
          ),
      ],
    );

    final body = <Widget>[
      header,
      const SizedBox(height: NasaqSpace.s1),
      Expanded(
        child: Text(
          title,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          textDirection: directionOf(title, appDir),
          style: titleStyle,
        ),
      ),
      Directionality(textDirection: appDir, child: _footer(context, n)),
    ];

    final card = Container(
      key: ValueKey('plan-card-$code'),
      width: size.width,
      height: size.height,
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: selected
            ? t.raised
            : asasPillar
            ? t.primarySoft
            : mark != null
            ? markBg
            : t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: borderColor, width: selected || mark != null || errors ? 2 : 1),
      ),
      child: Stack(
        children: [
          // Everything under Asas carries its mark on the start edge.
          if (inAsas && !asasPillar)
            PositionedDirectional(
              start: -NasaqSpace.s3 + 2,
              top: 6,
              bottom: 6,
              child: Container(
                width: 3,
                decoration: BoxDecoration(
                  color: t.onPrimarySoft,
                  borderRadius: BorderRadius.circular(NasaqRadius.pill),
                ),
              ),
            ),
          Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: body),
        ],
      ),
    );
    return Semantics(
      button: true,
      selected: selected,
      label: '$code $title',
      child: superseded ? Opacity(opacity: 0.5, child: card) : card,
    );
  }

  Widget _footer(BuildContext context, PlanNode? n) {
    final s = context.s;
    final t = context.tokens;
    final muted = context.text.labelSmall?.copyWith(color: t.textMuted);
    if (n == null) {
      return Text(
        s.planSize(plan.count('pillar'), plan.count('brick'), plan.reviewMinutes),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: muted,
      );
    }
    if (n.isBrick) {
      final e = n.estimate;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(spacing: NasaqSpace.s1, runSpacing: 2, children: [PlanRiskChip(n.risk), HumanGateChips(n.humanGate)]),
          const SizedBox(height: NasaqSpace.s1),
          Row(
            children: [
              Expanded(
                child: Text(
                  s.estimateShort(e.reviewMin, e.aiTurns),
                  key: ValueKey('estimate-${n.id}'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: muted,
                ),
              ),
              NodeStatusChip(n.status),
            ],
          ),
        ],
      );
    }
    final bricks = n.walk.where((x) => x.isBrick && !x.superseded).length;
    final kids = n.children.where((x) => !x.superseded).length;
    return Row(
      children: [
        if (n.type == 'feature' && n.priority.isNotEmpty) ...[
          TagChip(s.priority(n.priority), bg: t.raised, fg: t.textMuted),
          const SizedBox(width: NasaqSpace.s1),
        ],
        if (n.rollingWave) ...[
          TagChip(s.rollingWave, bg: t.raised, fg: t.textMuted),
          const SizedBox(width: NasaqSpace.s1),
        ],
        Expanded(
          child: Text(
            n.type == 'story' ? s.brickCount(bricks) : s.childCount(childTypeOf(n.type) ?? '', kids, bricks),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: muted,
          ),
        ),
        if (n.superseded || n.status != 'draft') NodeStatusChip(n.status),
      ],
    );
  }
}

/// The same tree as an indented list: easier on small screens and with the keyboard (↑ ↓ move,
/// → opens, ← closes or goes to the parent, Enter selects).
class PlanOutline extends StatefulWidget {
  const PlanOutline({
    super.key,
    required this.plan,
    required this.validation,
    required this.collapsed,
    required this.selected,
    required this.onSelect,
    required this.onToggle,
    this.marks = const {},
    this.dimmed = const {},
  });
  final MimarPlan plan;
  final PlanValidation validation;
  final Set<String> collapsed;
  final String? selected;
  final ValueChanged<String> onSelect;
  final ValueChanged<String> onToggle;
  final Map<String, String> marks;

  /// Nodes the filters leave out: drawn faded.
  final Set<String> dimmed;

  @override
  State<PlanOutline> createState() => _PlanOutlineState();
}

class _PlanOutlineState extends State<PlanOutline> {
  final _focus = FocusNode(debugLabel: 'plan-outline');

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final rows = outlineRows(widget.plan, widget.collapsed);
    final i = rows.indexWhere((r) => r.$1 == widget.selected);
    final rtl = Directionality.of(context) == TextDirection.rtl;
    final k = e.logicalKey;
    final open = rtl ? LogicalKeyboardKey.arrowLeft : LogicalKeyboardKey.arrowRight;
    final close = rtl ? LogicalKeyboardKey.arrowRight : LogicalKeyboardKey.arrowLeft;
    if (k == LogicalKeyboardKey.arrowDown) {
      widget.onSelect(rows[(i + 1).clamp(0, rows.length - 1)].$1);
    } else if (k == LogicalKeyboardKey.arrowUp) {
      widget.onSelect(rows[(i - 1).clamp(0, rows.length - 1)].$1);
    } else if (k == open && i >= 0) {
      final code = rows[i].$1;
      if (widget.collapsed.contains(code)) widget.onToggle(code);
    } else if (k == close && i >= 0) {
      final code = rows[i].$1;
      final hasKids = code == planProjectCode
          ? widget.plan.tree.isNotEmpty
          : (rows[i].$2?.children.isNotEmpty ?? false);
      if (hasKids && !widget.collapsed.contains(code)) {
        widget.onToggle(code);
      } else if (code != planProjectCode) {
        widget.onSelect(widget.plan.parentOf(code) ?? planProjectCode);
      }
    } else if (k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.space) {
      if (i < 0 && rows.isNotEmpty) widget.onSelect(rows.first.$1);
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final rows = outlineRows(widget.plan, widget.collapsed);
    return Focus(
      focusNode: _focus,
      autofocus: true,
      onKeyEvent: _key,
      child: ListView.builder(
        key: const ValueKey('plan-outline'),
        padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
        itemCount: rows.length,
        itemBuilder: (context, i) {
          final (code, node, depth) = rows[i];
          final hasKids = node == null ? widget.plan.tree.isNotEmpty : node.children.isNotEmpty;
          final row = _OutlineRow(
            plan: widget.plan,
            code: code,
            node: node,
            depth: depth,
            hasKids: hasKids,
            collapsed: widget.collapsed.contains(code),
            selected: widget.selected == code,
            findings: widget.validation.on(code),
            mark: widget.marks[code],
            onTap: () {
              _focus.requestFocus();
              widget.onSelect(code);
            },
            onToggle: () => widget.onToggle(code),
          );
          return widget.dimmed.contains(code) ? Opacity(opacity: 0.3, child: row) : row;
        },
      ),
    ).withBackground(t.surface);
  }
}

extension on Widget {
  Widget withBackground(Color c) => ColoredBox(color: c, child: this);
}

class _OutlineRow extends StatelessWidget {
  const _OutlineRow({
    required this.plan,
    required this.code,
    required this.node,
    required this.depth,
    required this.hasKids,
    required this.collapsed,
    required this.selected,
    required this.findings,
    required this.mark,
    required this.onTap,
    required this.onToggle,
  });
  final MimarPlan plan;
  final String code;
  final PlanNode? node;
  final int depth;
  final bool hasKids, collapsed, selected;
  final List<PlanFinding> findings;
  final String? mark;
  final VoidCallback onTap, onToggle;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final n = node;
    final title = n == null ? (plan.project.title.isEmpty ? s.planProject : plan.project.title) : n.title;
    final superseded = n?.superseded ?? false;
    final inAsas = n?.inAsas ?? false;
    final markColors = mark == null ? null : diffMarkColors(t, mark!);
    final row = InkWell(
      key: ValueKey('outline-$code'),
      onTap: onTap,
      child: Container(
        color: selected ? t.primarySoft : markColors?.$1,
        padding: EdgeInsetsDirectional.only(start: NasaqSpace.s2 + depth * 20.0, end: NasaqSpace.s3),
        height: 36,
        child: Row(
          children: [
            SizedBox(
              width: 24,
              child: hasKids
                  ? InkWell(
                      key: ValueKey('outline-toggle-$code'),
                      onTap: onToggle,
                      child: NasaqIcon(collapsed ? 'chevron-right' : 'chevron-down', size: 14, color: t.textMuted),
                    )
                  : null,
            ),
            if (inAsas)
              Container(
                width: 3,
                height: 18,
                margin: const EdgeInsetsDirectional.only(end: NasaqSpace.s2),
                decoration: BoxDecoration(
                  color: t.onPrimarySoft,
                  borderRadius: BorderRadius.circular(NasaqRadius.pill),
                ),
              ),
            SizedBox(
              width: 72,
              child: Text(n == null ? '' : code, style: context.mono(size: 12, weight: FontWeight.w500)),
            ),
            n == null ? PlanTypeChip(planProjectCode) : PlanTypeChip(n.type, asas: n.type == 'pillar' && inAsas),
            const SizedBox(width: NasaqSpace.s2),
            Expanded(
              child: Text(
                title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textDirection: directionOf(title, Directionality.of(context)),
                style: context.text.bodyMedium?.copyWith(
                  decoration: superseded ? TextDecoration.lineThrough : null,
                  color: superseded ? t.textMuted : t.text,
                ),
              ),
            ),
            if (n != null && n.isBrick) ...[
              BrickKindChip(n.kind),
              const SizedBox(width: NasaqSpace.s1),
              PlanRiskChip(n.risk),
              const SizedBox(width: NasaqSpace.s2),
              Flexible(
                child: Text(
                  s.estimateShort(n.estimate.reviewMin, n.estimate.aiTurns),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: context.text.labelSmall?.copyWith(color: t.textMuted),
                ),
              ),
              const SizedBox(width: NasaqSpace.s2),
            ],
            if (mark != null) ...[
              TagChip(s.diffMark(mark!), bg: markColors!.$1, fg: markColors.$2),
              const SizedBox(width: NasaqSpace.s2),
            ],
            FindingBadges(findings: findings, code: code),
          ],
        ),
      ),
    );
    return Semantics(
      selected: selected,
      child: superseded ? Opacity(opacity: 0.55, child: row) : row,
    );
  }
}
