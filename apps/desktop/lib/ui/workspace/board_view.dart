import 'dart:math' as math;
import 'dart:ui' show PointMode;

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/assign_model.dart' show assignStageId;
import '../../state/env_model.dart' show envStageId;
import '../../state/execution_model.dart' show buildStageId;
import '../../state/intake_model.dart';
import '../../state/plan_model.dart' show planStageId;
import '../../state/workspace_session.dart';
import '../../l10n/strings.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'board_intake.dart';
import 'capabilities_view.dart' show TagChip;
import 'plan_widgets.dart';
import 'project_status.dart';
import 'run_waves.dart' show RunBudgetMeter;
import 'run_widgets.dart' show RunStatusChip, money;
import 'inspector.dart';

/// The size of a stage node on the board, in canvas units.
const stageNodeSize = Size(240, 124);

/// The stage the board's primary action runs.
const testStage = 'dummy';

const _gapX = 304.0;
const _minZoom = 0.25, _maxZoom = 2.5;

/// Where a stage sits when the layout has no position for it: in a row, in pipeline order.
NodePosition defaultNodePosition(int index) => NodePosition(64 + index * _gapX, 120);

/// The label for a node's status.
String stageStatusLabel(S s, StageStatus status) => switch (status) {
  StageStatus.idle => s.stageIdle,
  StageStatus.running => s.running,
  StageStatus.done => s.stageDone,
  StageStatus.needsInput => s.stageNeedsInput,
  StageStatus.sendBack => s.stageSentBack,
  StageStatus.failed => s.outcomeFailed,
};

/// Al-Lawha, first form: the pipeline stages from `list_stages` as nodes on a pan-and-zoom canvas,
/// joined in order, with live status from `stage_*` messages and a minimap. Positions and the view
/// are loaded with `get_layout` and saved with `save_layout`. The canvas is left to right like code;
/// its labels follow the app's language.
///
/// Under the intake stage (canvas C2) sit the requests (`list_tasks`) and their sources
/// (`list_sources`), joined to it, read again on `intake.*` events; a click opens the request.
class BoardView extends StatefulWidget {
  const BoardView({
    super.key,
    required this.session,
    this.onStageSelected,
    this.onOpenRequest,
    this.onOpenPlan,
    this.onOpenAssign,
    this.onOpenEnv,
    this.onOpenRun,
    this.onAdopt,
  });
  final WorkspaceSession session;

  /// Opens the adoption of a folder that isn't a NASAQ project yet.
  final VoidCallback? onAdopt;

  /// Called after a node is selected, so the workspace can open the inspector.
  final VoidCallback? onStageSelected;

  /// Opens a request (a request node, or a source node's request at that source).
  final void Function(String id, {String? focus})? onOpenRequest;

  /// Opens the Plan view (the plan node), about a request when given.
  final void Function([String? request])? onOpenPlan;

  /// Opens the Assignment view (the assign stage's MIMAR+ node and G2).
  final VoidCallback? onOpenAssign;

  /// Opens the Environment view (the init stage's environment node and G3).
  final VoidCallback? onOpenEnv;

  /// Opens the Run view, at a brick when given.
  final void Function([String? brick])? onOpenRun;

  @override
  State<BoardView> createState() => _BoardViewState();
}

class _BoardViewState extends State<BoardView> {
  final _tc = TransformationController();
  bool _viewportApplied = false;
  Size _viewSize = Size.zero;

  /// The node being dragged and where it is now; saved to the session when the drag ends.
  String? _dragId;
  Offset _dragPos = Offset.zero;

  WorkspaceSession get session => widget.session;

  @override
  void initState() {
    super.initState();
    _tc.addListener(_onViewport);
  }

  @override
  void dispose() {
    _tc.removeListener(_onViewport);
    _tc.dispose();
    super.dispose();
  }

  void _onViewport() {
    final m = _tc.value;
    final tr = m.getTranslation();
    session.setViewport(CanvasViewport(x: tr.x, y: tr.y, zoom: m.getMaxScaleOnAxis()));
  }

  static Matrix4 _matrix(double x, double y, double zoom) =>
      Matrix4.diagonal3Values(zoom, zoom, 1)..setTranslationRaw(x, y, 0);

  /// Shows the saved viewport once, when the layout first arrives.
  void _applyViewportOnce() {
    final layout = session.layout;
    if (_viewportApplied || layout == null) return;
    _viewportApplied = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final v = layout.viewport;
      _tc.value = _matrix(v.x, v.y, v.zoom.clamp(_minZoom, _maxZoom));
    });
  }

  Offset _positionOf(String id, int index) {
    final home = defaultNodePosition(index);
    return _placed(id, Offset(home.x, home.y));
  }

  /// Where node [key] is: being dragged, saved in the layout, or at [home].
  Offset _placed(String key, Offset home) {
    if (_dragId == key) return _dragPos;
    final p = session.layout?.nodes[key];
    return p == null ? home : Offset(p.x, p.y);
  }

  List<Rect> _rects(List<StageInfo> stages) => [
    for (var i = 0; i < stages.length; i++) _positionOf(stages[i].id, i) & stageNodeSize,
  ];

  /// The request and source nodes under the intake stage, if the pipeline has one.
  List<IntakeNode> _intakeNodes(List<StageInfo> stages, List<Rect> rects) {
    final i = stages.indexWhere((st) => isIntakeStage(st.id));
    if (i < 0) return const [];
    return intakeNodes(session.intake, rects[i].topLeft, stageNodeSize);
  }

  StageStatus _status(StageInfo st) => session.stageRuns[st.id]?.status ?? StageStatus.idle;

  void _fit(List<Rect> rects) {
    if (rects.isEmpty || _viewSize.isEmpty) return;
    final b = rects.reduce((a, r) => a.expandToInclude(r)).inflate(48);
    final zoom = math
        .min(math.min(_viewSize.width / b.width, _viewSize.height / b.height), 1.2)
        .clamp(_minZoom, _maxZoom);
    final x = (_viewSize.width - b.width * zoom) / 2 - b.left * zoom;
    final y = (_viewSize.height - b.height * zoom) / 2 - b.top * zoom;
    _tc.value = _matrix(x, y, zoom);
  }

  /// Centres the view on canvas point [p].
  void _centreOn(Offset p) {
    final zoom = _tc.value.getMaxScaleOnAxis();
    _tc.value = _matrix(_viewSize.width / 2 - p.dx * zoom, _viewSize.height / 2 - p.dy * zoom, zoom);
  }

  Future<void> _runTest() async {
    await session.runStage(testStage);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final stages = session.stages;
    _applyViewportOnce();
    final test = stages?.where((st) => st.id == testStage).firstOrNull;
    final canRun = stages != null && (test == null || test.available) && !session.stageRunning;
    final rects = stages == null ? const <Rect>[] : _rects(stages);
    final nodes = stages == null ? const <IntakeNode>[] : _intakeNodes(stages, rects);
    final nodeRects = [for (final n in nodes) _placed(n.key, n.home) & n.size];
    final planAt = stages == null ? -1 : stages.indexWhere((st) => st.id == planStageId);
    final planRect = planAt < 0 || session.plan.current?.rev == null
        ? null
        : _placed(planSummaryKey, _planHome(rects[planAt], nodeRects)) & planSummarySize;
    final assignAt = stages == null ? -1 : stages.indexWhere((st) => st.id == assignStageId);
    final assignRect = assignAt < 0 || session.assign.plus == null
        ? null
        : _placed(assignSummaryKey, _planHome(rects[assignAt], [...nodeRects, ?planRect])) & assignSummarySize;
    final envAt = stages == null ? -1 : stages.indexWhere((st) => st.id == envStageId);
    final envRect = envAt < 0 || session.env.plan == null
        ? null
        : _placed(envSummaryKey, _planHome(rects[envAt], [...nodeRects, ?planRect, ?assignRect])) & envSummarySize;
    // The run sits under the build stage, or under the init stage when the engine lists none.
    final buildAt = stages == null ? -1 : stages.indexWhere((st) => st.id == buildStageId);
    final runAnchor = buildAt >= 0 ? buildAt : envAt;
    final runRect = runAnchor < 0 || session.execution.run == null
        ? null
        : _placed(runSummaryKey, _planHome(rects[runAnchor], [...nodeRects, ?planRect, ?assignRect, ?envRect])) &
              runSummarySize;
    final allRects = [...rects, ...nodeRects, ?planRect, ?assignRect, ?envRect, ?runRect];
    return Padding(
      padding: const EdgeInsets.all(NasaqSpace.s6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          LayoutBuilder(
            builder: (context, box) {
              final title = Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(s.board, style: context.text.displaySmall),
                  const SizedBox(height: NasaqSpace.s1),
                  Text(
                    s.boardLead,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                  ),
                ],
              );
              final actions = [
                TextButton(onPressed: allRects.isEmpty ? null : () => _fit(allRects), child: Text(s.fitBoard)),
                FilledButton.icon(
                  onPressed: canRun ? _runTest : null,
                  icon: NasaqIcon('play', size: 16, color: canRun ? context.colors.onPrimary : t.textSubtle),
                  label: Text(s.runTestStage),
                ),
              ];
              // In a narrow editor the actions go under the title.
              if (box.maxWidth < 720) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    title,
                    const SizedBox(height: NasaqSpace.s3),
                    Wrap(spacing: NasaqSpace.s2, runSpacing: NasaqSpace.s2, children: actions),
                  ],
                );
              }
              return Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Expanded(child: title),
                  const SizedBox(width: NasaqSpace.s4),
                  actions.first,
                  const SizedBox(width: NasaqSpace.s2),
                  actions.last,
                ],
              );
            },
          ),
          const SizedBox(height: NasaqSpace.s4),
          if (session.existing.supported &&
              (session.existing.state != null || session.existing.stateError != null)) ...[
            // Details scroll inside, so the canvas keeps most of the room.
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 320),
              child: SingleChildScrollView(
                child: ProjectStatusCard(
                  model: session.existing,
                  onAdopt: widget.onAdopt,
                  onOpenEnv: widget.onOpenEnv,
                  onOpenAssign: widget.onOpenAssign,
                ),
              ),
            ),
            const SizedBox(height: NasaqSpace.s3),
          ],
          Expanded(
            child: Container(
              clipBehavior: Clip.antiAlias,
              decoration: BoxDecoration(
                color: t.sunken,
                borderRadius: BorderRadius.circular(NasaqRadius.lg),
                border: Border.all(color: t.border),
              ),
              child: stages == null
                  ? const Center(child: NasaqMark(size: 40, loading: true))
                  : stages.isEmpty
                  ? Center(
                      child: Text(s.noStages, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
                    )
                  : _canvas(context, stages, rects, nodes, nodeRects, planRect, assignRect, envRect, runRect),
            ),
          ),
        ],
      ),
    );
  }

  Widget _canvas(
    BuildContext context,
    List<StageInfo> stages,
    List<Rect> rects,
    List<IntakeNode> nodes,
    List<Rect> nodeRects,
    Rect? planRect,
    Rect? assignRect,
    Rect? envRect,
    Rect? runRect,
  ) {
    final s = context.s;
    final t = context.tokens;
    final all = [...rects, ...nodeRects, ?planRect, ?assignRect, ?envRect, ?runRect];
    final buildAt = stages.indexWhere((st) => st.id == buildStageId);
    final planAt = stages.indexWhere((st) => st.id == planStageId);
    final assignAt = stages.indexWhere((st) => st.id == assignStageId);
    final envAt = stages.indexWhere((st) => st.id == envStageId);
    final bounds = all.reduce((a, r) => a.expandToInclude(r));
    // Each request joins the intake stage; each source joins the requests it belongs to.
    final intakeAt = stages.indexWhere((st) => isIntakeStage(st.id));
    final byKey = {for (var i = 0; i < nodes.length; i++) nodes[i].key: nodeRects[i]};
    final links = <(Offset, Offset)>[
      for (var i = 0; i < nodes.length; i++)
        ...switch (nodes[i]) {
          RequestBoardNode() => [if (intakeAt >= 0) (nodeRects[i].topCenter, rects[intakeAt].bottomCenter)],
          SourceBoardNode(:final requests) => [
            for (final r in requests)
              if (byKey[r] != null) (nodeRects[i].topCenter, byKey[r]!.bottomCenter),
          ],
        },
      if (planRect != null && planAt >= 0) (planRect.topCenter, rects[planAt].bottomCenter),
      if (assignRect != null && assignAt >= 0) (assignRect.topCenter, rects[assignAt].bottomCenter),
      if (envRect != null && envAt >= 0) (envRect.topCenter, rects[envAt].bottomCenter),
      if (runRect != null && buildAt >= 0) (runRect.topCenter, rects[buildAt].bottomCenter),
    ];
    // Gate G1 sits on the edge out of the plan stage, with its status.
    final g1 = session.plan.gate;
    final g1At = planAt < 0 || stages[planAt].gate != 'G1' || g1 == null
        ? null
        : planAt + 1 < stages.length
        ? Offset((rects[planAt].right + rects[planAt + 1].left) / 2, rects[planAt].center.dy)
        : Offset(rects[planAt].right + 96, rects[planAt].center.dy);
    // Gate G2 sits on the edge out of the assign stage, like G1.
    final g2 = session.assign.gate;
    final g2Status = g2?.status ?? session.assign.current?.gate;
    final g2At = assignAt < 0 || stages[assignAt].gate != 'G2' || g2Status == null || g2Status == 'none'
        ? null
        : assignAt + 1 < stages.length
        ? Offset((rects[assignAt].right + rects[assignAt + 1].left) / 2, rects[assignAt].center.dy)
        : Offset(rects[assignAt].right + 96, rects[assignAt].center.dy);
    // Gate G3 sits on the edge out of the init stage, like G1 and G2.
    final g3Status = session.env.gateStatus;
    final g3At = envAt < 0 || stages[envAt].gate != 'G3' || g3Status == 'none'
        ? null
        : envAt + 1 < stages.length
        ? Offset((rects[envAt].right + rects[envAt + 1].left) / 2, rects[envAt].center.dy)
        : Offset(rects[envAt].right + 96, rects[envAt].center.dy);
    final size = Size(math.max(2400, bounds.right + 800), math.max(1400, bounds.bottom + 600));
    return Directionality(
      textDirection: TextDirection.ltr,
      child: LayoutBuilder(
        builder: (context, constraints) {
          _viewSize = constraints.biggest;
          return Stack(
            children: [
              Positioned.fill(
                child: InteractiveViewer(
                  key: const ValueKey('board-canvas'),
                  transformationController: _tc,
                  constrained: false,
                  boundaryMargin: const EdgeInsets.all(double.infinity),
                  minScale: _minZoom,
                  maxScale: _maxZoom,
                  child: SizedBox.fromSize(
                    size: size,
                    child: Stack(
                      children: [
                        Positioned.fill(
                          child: GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onTap: () => session.selectStage(null),
                            child: CustomPaint(
                              painter: _EdgePainter(
                                rects: rects,
                                available: [for (final st in stages) st.available],
                                links: links,
                                grid: t.border,
                                edge: t.borderStrong,
                                dim: t.border,
                              ),
                            ),
                          ),
                        ),
                        for (var i = 0; i < stages.length; i++)
                          Positioned(left: rects[i].left, top: rects[i].top, child: _node(stages[i], rects[i].topLeft)),
                        for (var i = 0; i < nodes.length; i++)
                          Positioned(
                            left: nodeRects[i].left,
                            top: nodeRects[i].top,
                            child: _intakeNode(nodes[i], nodeRects[i].topLeft),
                          ),
                        if (planRect != null)
                          Positioned(left: planRect.left, top: planRect.top, child: _planNode(planRect.topLeft)),
                        if (assignRect != null)
                          Positioned(
                            left: assignRect.left,
                            top: assignRect.top,
                            child: _assignNode(assignRect.topLeft),
                          ),
                        if (envRect != null)
                          Positioned(left: envRect.left, top: envRect.top, child: _envNode(envRect.topLeft)),
                        if (runRect != null)
                          Positioned(left: runRect.left, top: runRect.top, child: _runNode(runRect.topLeft)),
                        if (g3At != null)
                          Positioned(
                            left: g3At.dx - 80,
                            top: g3At.dy - 12,
                            width: 160,
                            child: Center(
                              child: Directionality(
                                textDirection: s.isArabic ? TextDirection.rtl : TextDirection.ltr,
                                child: InkWell(
                                  key: const ValueKey('board-g3'),
                                  onTap: widget.onOpenEnv,
                                  borderRadius: BorderRadius.circular(NasaqRadius.pill),
                                  child: GateStatusChip(g3Status, auto: session.env.gate?.auto ?? false, gate: 'G3'),
                                ),
                              ),
                            ),
                          ),
                        if (g2At != null)
                          Positioned(
                            left: g2At.dx - 80,
                            top: g2At.dy - 12,
                            width: 160,
                            child: Center(
                              child: Directionality(
                                textDirection: s.isArabic ? TextDirection.rtl : TextDirection.ltr,
                                child: InkWell(
                                  key: const ValueKey('board-g2'),
                                  onTap: widget.onOpenAssign,
                                  borderRadius: BorderRadius.circular(NasaqRadius.pill),
                                  child: GateStatusChip(g2Status!, auto: g2?.auto ?? false, gate: 'G2'),
                                ),
                              ),
                            ),
                          ),
                        if (g1At != null)
                          Positioned(
                            left: g1At.dx - 80,
                            top: g1At.dy - 12,
                            width: 160,
                            child: Center(
                              child: Directionality(
                                textDirection: s.isArabic ? TextDirection.rtl : TextDirection.ltr,
                                child: InkWell(
                                  key: const ValueKey('board-g1'),
                                  onTap: () => widget.onOpenPlan?.call(),
                                  borderRadius: BorderRadius.circular(NasaqRadius.pill),
                                  child: GateStatusChip(g1!.status, auto: g1.auto),
                                ),
                              ),
                            ),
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
                  controller: _tc,
                  rects: all,
                  selected: [
                    for (final st in stages) st.id == session.selectedStage,
                    for (final _ in nodes) false,
                    if (planRect != null) false,
                    if (assignRect != null) false,
                    if (envRect != null) false,
                    if (runRect != null) false,
                  ],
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

  Widget _node(StageInfo st, Offset at) {
    return GestureDetector(
      key: ValueKey('stage-${st.id}'),
      onTap: () {
        session.selectStage(st.id);
        widget.onStageSelected?.call();
      },
      onPanStart: (_) => setState(() {
        _dragId = st.id;
        _dragPos = at;
      }),
      onPanUpdate: (d) => setState(() {
        final p = _dragPos + d.delta;
        _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
      }),
      onPanEnd: (_) => _endDrag(),
      onPanCancel: _endDrag,
      child: MouseRegion(
        cursor: _dragId == st.id ? SystemMouseCursors.grabbing : SystemMouseCursors.click,
        child: StageNode(
          stage: st,
          status: _status(st),
          run: session.stageRuns[st.id],
          selected: session.selectedStage == st.id,
          onOpen: st.id == envStageId ? widget.onOpenEnv : null,
          openLabel: st.id == envStageId ? context.s.openEnvironment : null,
        ),
      ),
    );
  }

  /// A request or source node: a click opens the request, dragging moves it like a stage.
  Widget _intakeNode(IntakeNode n, Offset at) {
    final (child, open) = switch (n) {
      RequestBoardNode(:final task) => (RequestNode(task: task), () => widget.onOpenRequest?.call(task.id)),
      SourceBoardNode(:final source, :final requests) => (
        SourceNode(source: source),
        () {
          final req = requests.isEmpty ? null : requests.first.substring('request:'.length);
          if (req != null) widget.onOpenRequest?.call(req, focus: source.id);
        },
      ),
    };
    return GestureDetector(
      key: ValueKey('node-${n.key}'),
      onTap: open,
      onPanStart: (_) => setState(() {
        _dragId = n.key;
        _dragPos = at;
      }),
      onPanUpdate: (d) => setState(() {
        final p = _dragPos + d.delta;
        _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
      }),
      onPanEnd: (_) => _endDrag(),
      onPanCancel: _endDrag,
      child: MouseRegion(
        cursor: _dragId == n.key ? SystemMouseCursors.grabbing : SystemMouseCursors.click,
        child: child,
      ),
    );
  }

  /// Where the plan's node goes first: under the plan stage, past the requests in that row.
  static Offset _planHome(Rect stage, List<Rect> taken) {
    final home = stage.bottomLeft + const Offset(0, 88);
    final row = home & planSummarySize;
    final right = taken
        .where((r) => r.top < row.bottom && r.bottom > row.top)
        .fold(home.dx - 24, (a, r) => math.max(a, r.right));
    return Offset(math.max(home.dx, right + 24), home.dy);
  }

  /// The plan's node under the plan stage: a click opens the Plan view, dragging moves it.
  Widget _planNode(Offset at) {
    final m = session.plan.current!;
    return GestureDetector(
      key: const ValueKey('node-$planSummaryKey'),
      onTap: () => widget.onOpenPlan?.call(m.request.isEmpty ? null : m.request),
      onPanStart: (_) => setState(() {
        _dragId = planSummaryKey;
        _dragPos = at;
      }),
      onPanUpdate: (d) => setState(() {
        final p = _dragPos + d.delta;
        _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
      }),
      onPanEnd: (_) => _endDrag(),
      onPanCancel: _endDrag,
      child: MouseRegion(
        cursor: _dragId == planSummaryKey ? SystemMouseCursors.grabbing : SystemMouseCursors.click,
        child: PlanSummaryNode(message: m, gate: session.plan.gate),
      ),
    );
  }

  /// MIMAR+'s node under the assign stage: a click opens the Assignment view, dragging moves it.
  Widget _assignNode(Offset at) {
    return GestureDetector(
      key: const ValueKey('node-$assignSummaryKey'),
      onTap: widget.onOpenAssign,
      onPanStart: (_) => setState(() {
        _dragId = assignSummaryKey;
        _dragPos = at;
      }),
      onPanUpdate: (d) => setState(() {
        final p = _dragPos + d.delta;
        _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
      }),
      onPanEnd: (_) => _endDrag(),
      onPanCancel: _endDrag,
      child: MouseRegion(
        cursor: _dragId == assignSummaryKey ? SystemMouseCursors.grabbing : SystemMouseCursors.click,
        child: AssignSummaryNode(
          plus: session.assign.plus!,
          gate: session.assign.gate?.status ?? session.assign.current?.gate ?? 'none',
          stale: session.assign.stale.length,
        ),
      ),
    );
  }

  /// The environment plan's node under the init stage: a click opens the Environment view,
  /// dragging moves it.
  Widget _envNode(Offset at) {
    final env = session.env;
    return GestureDetector(
      key: const ValueKey('node-$envSummaryKey'),
      onTap: widget.onOpenEnv,
      onPanStart: (_) => setState(() {
        _dragId = envSummaryKey;
        _dragPos = at;
      }),
      onPanUpdate: (d) => setState(() {
        final p = _dragPos + d.delta;
        _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
      }),
      onPanEnd: (_) => _endDrag(),
      onPanCancel: _endDrag,
      child: MouseRegion(
        cursor: _dragId == envSummaryKey ? SystemMouseCursors.grabbing : SystemMouseCursors.click,
        child: EnvSummaryNode(
          plan: env.plan!,
          gate: env.gateStatus,
          settled: env.settledCount,
          ready: env.ready,
          stopped: env.stoppedAt?.id,
        ),
      ),
    );
  }

  /// The run's node under the build stage: a click opens the Run view at the brick that waits
  /// for you (or the run's first brick), dragging moves it.
  Widget _runNode(Offset at) {
    final run = session.execution.run!;
    final waiting =
        run.bricks.where((b) => b.awaitingGate != null).firstOrNull ?? (run.waved ? null : run.bricks.firstOrNull);
    return GestureDetector(
      key: const ValueKey('node-$runSummaryKey'),
      // A waves run opens as a whole, unless a brick waits for you.
      onTap: () => widget.onOpenRun?.call(waiting?.brick ?? (run.waved ? '' : null)),
      onPanStart: (_) => setState(() {
        _dragId = runSummaryKey;
        _dragPos = at;
      }),
      onPanUpdate: (d) => setState(() {
        final p = _dragPos + d.delta;
        _dragPos = Offset(math.max(0, p.dx), math.max(0, p.dy));
      }),
      onPanEnd: (_) => _endDrag(),
      onPanCancel: _endDrag,
      child: MouseRegion(
        cursor: _dragId == runSummaryKey ? SystemMouseCursors.grabbing : SystemMouseCursors.click,
        child: RunSummaryNode(run: run, onOpenBrick: (b) => widget.onOpenRun?.call(b)),
      ),
    );
  }

  void _endDrag() {
    final id = _dragId;
    if (id == null) return;
    session.moveNode(id, NodePosition(_dragPos.dx.roundToDouble(), _dragPos.dy.roundToDouble()));
    setState(() => _dragId = null);
  }
}

/// One stage on the board: title, id, gate, status and progress.
class StageNode extends StatelessWidget {
  const StageNode({
    super.key,
    required this.stage,
    required this.status,
    this.run,
    this.selected = false,
    this.onOpen,
    this.openLabel,
  });
  final StageInfo stage;
  final StageStatus status;
  final StageRun? run;
  final bool selected;

  /// Opens the stage's own view (the Environment view for `init`), labelled [openLabel].
  final VoidCallback? onOpen;
  final String? openLabel;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final dir = Directionality.of(context);
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final r = run;
    final progress = status == StageStatus.running && r != null && r.total > 0;
    final node = Container(
      width: stageNodeSize.width,
      height: stageNodeSize.height,
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: selected ? t.raised : t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: selected ? t.focus : t.borderStrong, width: selected ? 2 : 1),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  stage.title.isEmpty ? stage.id : stage.title,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  textDirection: directionOf(stage.title, appDir),
                  style: context.text.titleSmall,
                ),
              ),
              if (stage.gate != null) ...[const SizedBox(width: NasaqSpace.s2), GateChip(stage.gate!)],
            ],
          ),
          Text(stage.id, style: context.mono(color: t.textSubtle, size: 11), maxLines: 1),
          const Spacer(),
          Directionality(
            textDirection: appDir,
            child: Row(
              children: [
                StageStatusIcon(status: stage.available ? status : null),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Text(
                    stage.available ? stageStatusLabel(s, status) : s.notBuiltYet,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: context.text.labelMedium?.copyWith(color: _statusColor(t, stage.available ? status : null)),
                  ),
                ),
                if (progress)
                  Text(s.stepOf(r.step, r.total), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                if (onOpen != null && stage.available)
                  IconButton(
                    key: ValueKey('stage-open-${stage.id}'),
                    tooltip: openLabel,
                    visualDensity: VisualDensity.compact,
                    constraints: const BoxConstraints(minWidth: 28, minHeight: 28),
                    padding: EdgeInsets.zero,
                    onPressed: onOpen,
                    icon: Transform.flip(
                      flipX: appDir == TextDirection.rtl,
                      child: NasaqIcon('arrow-up-right', size: 14, color: t.textMuted),
                    ),
                  ),
              ],
            ),
          ),
          if (progress) ...[
            const SizedBox(height: NasaqSpace.s1),
            ClipRRect(
              borderRadius: BorderRadius.circular(NasaqRadius.pill),
              child: LinearProgressIndicator(
                value: (r.step / r.total).clamp(0, 1).toDouble(),
                minHeight: 4,
                color: t.dot,
                backgroundColor: t.sunken,
              ),
            ),
            if (r.message.isNotEmpty)
              Text(
                r.message,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textDirection: directionOf(r.message, dir),
                style: context.text.bodySmall?.copyWith(color: t.textMuted, fontSize: 11),
              ),
          ],
        ],
      ),
    );
    return Semantics(
      button: true,
      selected: selected,
      label: stage.title,
      child: stage.available ? node : Opacity(opacity: 0.5, child: node),
    );
  }
}

Color _statusColor(NasaqTokens t, StageStatus? status) => switch (status) {
  null || StageStatus.idle => t.textMuted,
  StageStatus.running => t.text,
  StageStatus.done => t.success,
  StageStatus.needsInput || StageStatus.sendBack => t.warning,
  StageStatus.failed => t.danger,
};

/// The status mark of a stage: the live dot while it runs, ✓ done, ✗ failed, ? needs input;
/// a lock for a stage not built yet ([status] null).
class StageStatusIcon extends StatelessWidget {
  const StageStatusIcon({super.key, required this.status});
  final StageStatus? status;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final c = _statusColor(t, status);
    return SizedBox.square(
      dimension: 16,
      child: Center(
        child: switch (status) {
          null => NasaqIcon('lock', size: 14, color: c),
          StageStatus.idle => Container(
            width: 8,
            height: 8,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              border: Border.all(color: t.textSubtle, width: 1.5),
            ),
          ),
          StageStatus.running => const LiveDot(size: 7),
          StageStatus.done => NasaqIcon('check', size: 16, color: c),
          StageStatus.failed => NasaqIcon('close', size: 16, color: c),
          StageStatus.needsInput => NasaqIcon('help', size: 16, color: c),
          StageStatus.sendBack => NasaqIcon('warning', size: 16, color: c),
        },
      ),
    );
  }
}

/// A gate id (`G1`…) as a small pill.
class GateChip extends StatelessWidget {
  const GateChip(this.gate, {super.key});
  final String gate;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
      decoration: BoxDecoration(color: t.infoSoft, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Text(
        gate,
        style: context.mono(color: t.info, size: 11, weight: FontWeight.w500),
      ),
    );
  }
}

/// Edges between consecutive stages over a dot grid.
class _EdgePainter extends CustomPainter {
  _EdgePainter({
    required this.rects,
    required this.available,
    this.links = const [],
    required this.grid,
    required this.edge,
    required this.dim,
  });
  final List<Rect> rects;
  final List<bool> available;

  /// Upward links from a node's top to the node it feeds (source → request → intake stage).
  final List<(Offset, Offset)> links;
  final Color grid, edge, dim;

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
    for (var i = 0; i + 1 < rects.length; i++) {
      final a = rects[i].centerRight, b = rects[i + 1].centerLeft;
      final on = available[i] && available[i + 1];
      final paint = Paint()
        ..color = on ? edge : dim
        ..style = PaintingStyle.stroke
        ..strokeWidth = on ? 2 : 1.5
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round;
      final bend = math.max(48.0, (b.dx - a.dx).abs() / 2);
      final path = Path()
        ..moveTo(a.dx, a.dy)
        ..cubicTo(a.dx + bend, a.dy, b.dx - bend, b.dy, b.dx, b.dy);
      canvas.drawPath(path, paint);
      canvas.drawPath(
        Path()
          ..moveTo(b.dx - 8, b.dy - 5)
          ..lineTo(b.dx, b.dy)
          ..lineTo(b.dx - 8, b.dy + 5),
        paint,
      );
    }
    final link = Paint()
      ..color = edge
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    for (final (a, b) in links) {
      final bend = math.max(32.0, (a.dy - b.dy).abs() / 2);
      canvas.drawPath(
        Path()
          ..moveTo(a.dx, a.dy)
          ..cubicTo(a.dx, a.dy - bend, b.dx, b.dy + bend, b.dx, b.dy),
        link,
      );
      canvas.drawPath(
        Path()
          ..moveTo(b.dx - 5, b.dy + 8)
          ..lineTo(b.dx, b.dy)
          ..lineTo(b.dx + 5, b.dy + 8),
        link,
      );
    }
  }

  @override
  bool shouldRepaint(_EdgePainter old) =>
      old.rects.length != rects.length ||
      [for (var i = 0; i < rects.length; i++) old.rects[i] != rects[i]].any((x) => x) ||
      old.links.length != links.length ||
      [for (var i = 0; i < links.length; i++) old.links[i] != links[i]].any((x) => x) ||
      old.grid != grid ||
      old.edge != edge;
}

/// The board in small, with the visible part outlined; click or drag to move the view.
class CanvasMinimap extends StatelessWidget {
  const CanvasMinimap({
    super.key,
    required this.controller,
    required this.rects,
    required this.selected,
    required this.viewSize,
    required this.onJump,
  });
  final TransformationController controller;
  final List<Rect> rects;
  final List<bool> selected;
  final Size viewSize;
  final ValueChanged<Offset> onJump;

  static const size = Size(200, 120);

  Rect _world() => rects.reduce((a, r) => a.expandToInclude(r)).inflate(120);

  Offset _toCanvas(Offset local) {
    final w = _world();
    final scale = math.min(size.width / w.width, size.height / w.height);
    final pad = Offset((size.width - w.width * scale) / 2, (size.height - w.height * scale) / 2);
    return (local - pad) / scale + w.topLeft;
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Tooltip(
      message: context.s.minimapHint,
      waitDuration: const Duration(seconds: 1),
      child: Container(
        key: const ValueKey('board-minimap'),
        width: size.width,
        height: size.height,
        clipBehavior: Clip.antiAlias,
        decoration: BoxDecoration(
          color: t.raised,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(color: t.border),
        ),
        child: GestureDetector(
          onTapDown: (d) => onJump(_toCanvas(d.localPosition)),
          onPanUpdate: (d) => onJump(_toCanvas(d.localPosition)),
          child: AnimatedBuilder(
            animation: controller,
            builder: (context, _) => CustomPaint(
              size: size,
              painter: _MinimapPainter(
                world: _world(),
                rects: rects,
                selected: selected,
                matrix: controller.value,
                viewSize: viewSize,
                node: t.borderStrong,
                nodeSelected: t.focus,
                view: t.focus,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _MinimapPainter extends CustomPainter {
  _MinimapPainter({
    required this.world,
    required this.rects,
    required this.selected,
    required this.matrix,
    required this.viewSize,
    required this.node,
    required this.nodeSelected,
    required this.view,
  });
  final Rect world;
  final List<Rect> rects;
  final List<bool> selected;
  final Matrix4 matrix;
  final Size viewSize;
  final Color node, nodeSelected, view;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = math.min(size.width / world.width, size.height / world.height);
    final pad = Offset((size.width - world.width * scale) / 2, (size.height - world.height * scale) / 2);
    Rect map(Rect r) => Rect.fromLTWH(
      pad.dx + (r.left - world.left) * scale,
      pad.dy + (r.top - world.top) * scale,
      r.width * scale,
      r.height * scale,
    );
    for (var i = 0; i < rects.length; i++) {
      canvas.drawRRect(
        RRect.fromRectAndRadius(map(rects[i]), const Radius.circular(2)),
        Paint()..color = selected[i] ? nodeSelected : node,
      );
    }
    final zoom = matrix.getMaxScaleOnAxis();
    final tr = matrix.getTranslation();
    if (zoom <= 0 || viewSize.isEmpty) return;
    final visible = Rect.fromLTWH(-tr.x / zoom, -tr.y / zoom, viewSize.width / zoom, viewSize.height / zoom);
    canvas.drawRRect(
      RRect.fromRectAndRadius(map(visible), const Radius.circular(3)),
      Paint()
        ..color = view
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5,
    );
  }

  @override
  bool shouldRepaint(_MinimapPainter old) => true;
}

/// The selected stage in the right sidebar's Inspector tab: what it consumes and produces, its
/// gate and its last run.
class StageInspector extends StatelessWidget {
  const StageInspector({super.key, required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final id = session.selectedStage;
    final st = id == null ? null : session.stages?.where((x) => x.id == id).firstOrNull;
    if (st == null) return InspectorHint(s.selectStageHint);
    final run = session.stageRuns[st.id];
    final status = run?.status ?? StageStatus.idle;
    Widget label(String text) => Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s4, bottom: NasaqSpace.s2),
      child: Text(text, style: context.text.labelMedium),
    );
    Widget monoList(List<String> items) => items.isEmpty
        ? Text(s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle))
        : Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              for (final i in items)
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 2),
                  decoration: BoxDecoration(
                    color: t.sunken,
                    borderRadius: BorderRadius.circular(NasaqRadius.xs),
                    border: Border.all(color: t.border),
                  ),
                  child: MonoText(i, size: 12),
                ),
            ],
          );
    return ListView(
      padding: const EdgeInsets.all(NasaqSpace.s4),
      children: [
        Text(s.stageDetails, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
        const SizedBox(height: NasaqSpace.s1),
        Text(st.title.isEmpty ? st.id : st.title, style: context.text.titleMedium),
        MonoText(st.id, color: t.textMuted, size: 12),
        const SizedBox(height: NasaqSpace.s3),
        Row(
          children: [
            StageStatusIcon(status: st.available ? status : null),
            const SizedBox(width: NasaqSpace.s2),
            Text(
              st.available ? stageStatusLabel(s, status) : s.notBuiltYet,
              style: context.text.labelMedium?.copyWith(color: _statusColor(t, st.available ? status : null)),
            ),
          ],
        ),
        label(s.consumes),
        monoList(st.consumes),
        label(s.produces),
        monoList(st.produces),
        label(s.gate),
        if (st.gate == null)
          Text(s.noGate, style: context.text.bodySmall?.copyWith(color: t.textSubtle))
        else
          Row(
            children: [
              GateChip(st.gate!),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.gateAfter(st.gate!), style: context.text.bodySmall)),
            ],
          ),
        label(s.lastRun),
        if (run == null)
          Text(s.noRunYet, style: context.text.bodySmall?.copyWith(color: t.textSubtle))
        else ...[
          Row(
            children: [
              Expanded(child: MonoText(s.runId(run.run), color: t.textMuted, size: 12)),
              if (run.finishedAt != null)
                Text(
                  s.duration(run.finishedAt!.difference(run.startedAt)),
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
            ],
          ),
          if (run.status == StageStatus.running && run.total > 0) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(
              run.message.isEmpty ? s.stepOf(run.step, run.total) : '${s.stepOf(run.step, run.total)} · ${run.message}',
              style: context.text.bodySmall,
            ),
          ],
          if (run.error != null && run.error!.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            TerminalOutput(run.error!),
          ],
          if (run.questions.isNotEmpty) ...[
            label(s.questions),
            for (final q in run.questions)
              Padding(
                padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
                child: Text('• $q', style: context.text.bodySmall?.copyWith(color: t.text)),
              ),
          ],
          label(s.artifacts),
          monoList(run.artifacts),
        ],
      ],
    );
  }
}

/// The layout key of the plan's node on the board, and its size.
const planSummaryKey = 'plan:summary';
const planSummarySize = Size(240, 92);

/// The plan on the board, under the plan stage: its revision, the request it came from, the
/// validator's verdict and G1.
class PlanSummaryNode extends StatelessWidget {
  const PlanSummaryNode({super.key, required this.message, this.gate});
  final PlanMessage message;
  final PlanGate? gate;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final m = message;
    final waiting = (gate?.status ?? m.gate) == 'awaiting';
    return Semantics(
      button: true,
      label: s.plan,
      child: Container(
        width: planSummarySize.width,
        height: planSummarySize.height,
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(color: waiting ? t.warning : t.borderStrong, width: waiting ? 2 : 1),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                NasaqIcon('branch', size: 14, color: t.textMuted),
                const SizedBox(width: NasaqSpace.s2),
                Directionality(
                  textDirection: appDir,
                  child: Text(s.revLabel(m.rev ?? 0), style: context.text.labelMedium),
                ),
                const SizedBox(width: NasaqSpace.s2),
                if (m.request.isNotEmpty)
                  Expanded(
                    child: Text(
                      m.request,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      textAlign: TextAlign.end,
                      style: context.mono(size: 12, color: t.textMuted),
                    ),
                  ),
              ],
            ),
            const Spacer(),
            Directionality(
              textDirection: appDir,
              child: Wrap(
                spacing: NasaqSpace.s1,
                runSpacing: 2,
                children: [
                  ValidatorSummary(state: m.state, errors: m.validation.errors, warnings: m.validation.warnings),
                  GateStatusChip(gate?.status ?? m.gate, auto: gate?.auto ?? false),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// The layout key of MIMAR+'s node on the board, and its size.
const assignSummaryKey = 'assign:summary';
const assignSummarySize = Size(240, 112);

/// MIMAR+ on the board, under the assign stage: its revision, how many waves, the estimate against
/// the cap, stale bricks and G2.
class AssignSummaryNode extends StatelessWidget {
  const AssignSummaryNode({super.key, required this.plus, required this.gate, this.stale = 0});
  final MimarPlus plus;
  final String gate;
  final int stale;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final b = plus.budget;
    final waiting = gate == 'awaiting';
    return Semantics(
      button: true,
      label: s.assignment,
      child: Container(
        width: assignSummarySize.width,
        height: assignSummarySize.height,
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(color: waiting ? t.warning : t.borderStrong, width: waiting ? 2 : 1),
        ),
        child: Directionality(
          textDirection: appDir,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  NasaqIcon('agent', size: 14, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s2),
                  Flexible(
                    child: Text(
                      s.assignRevLabel(plus.meta.rev),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: context.text.labelMedium,
                    ),
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  Flexible(
                    child: Text(
                      s.wavesCount(plus.waves.length),
                      key: const ValueKey('assign-summary-waves'),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      textAlign: TextAlign.end,
                      style: context.text.labelSmall?.copyWith(color: t.textMuted),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 2),
              Text(
                s.costVsCap(b.estimatedUsd, b.capUsd, complete: b.complete),
                key: const ValueKey('assign-summary-cost'),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: context.text.labelSmall?.copyWith(color: b.over ? t.danger : t.text),
              ),
              const Spacer(),
              Wrap(
                spacing: NasaqSpace.s1,
                runSpacing: 2,
                children: [
                  GateStatusChip(gate, gate: 'G2'),
                  if (stale > 0) TagChip(s.staleCount(stale), bg: t.warningSoft, fg: t.warning),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// The layout key of the environment plan's node on the board, and its size.
const envSummaryKey = 'env:summary';
const envSummarySize = Size(240, 112);

/// The environment plan on the board, under the init stage: its number, how many steps are done,
/// where it stopped, whether the project is ready, and G3.
class EnvSummaryNode extends StatelessWidget {
  const EnvSummaryNode({
    super.key,
    required this.plan,
    required this.gate,
    required this.settled,
    this.ready = false,
    this.stopped,
  });
  final EnvPlan plan;
  final String gate;
  final int settled;
  final bool ready;

  /// The step the last run stopped at.
  final String? stopped;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final waiting = gate == 'awaiting' || stopped != null;
    return Semantics(
      button: true,
      label: s.environment,
      child: Container(
        width: envSummarySize.width,
        height: envSummarySize.height,
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(
            color: ready ? t.success : (waiting ? t.warning : t.borderStrong),
            width: ready || waiting ? 2 : 1,
          ),
        ),
        child: Directionality(
          textDirection: appDir,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  NasaqIcon('terminal', size: 14, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s2),
                  Flexible(
                    child: Text(
                      s.envPlanLabel(plan.id),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: context.text.labelMedium,
                    ),
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(
                    child: Text(
                      s.stepsSettled(settled, plan.steps.length),
                      key: const ValueKey('env-summary-steps'),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      textAlign: TextAlign.end,
                      style: context.text.labelSmall?.copyWith(color: t.textMuted),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 2),
              if (stopped != null)
                Row(
                  children: [
                    Text(s.stoppedAt, style: context.text.labelSmall?.copyWith(color: t.warning)),
                    const SizedBox(width: NasaqSpace.s1),
                    Flexible(child: MonoText(stopped!, size: 11, color: t.warning, maxLines: 1)),
                  ],
                )
              else
                Text(
                  s.tierLabel(plan.isolation.tier),
                  maxLines: 1,
                  style: context.text.labelSmall?.copyWith(color: t.textMuted),
                ),
              const Spacer(),
              Wrap(
                spacing: NasaqSpace.s1,
                runSpacing: 2,
                children: [
                  GateStatusChip(gate, gate: 'G3'),
                  if (ready)
                    TagChip(s.readyLabel, key: const ValueKey('env-summary-ready'), bg: t.successSoft, fg: t.success),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// The layout key of the run's node on the board, and its size.
const runSummaryKey = 'run:summary';
const runSummarySize = Size(260, 128);

/// The newest run on the board, under the build stage: its id and status, its cost, and each
/// brick as a card with its state and the gate waiting for you; a brick opens the Run view. A
/// waves run shows its waves progress, its budget against the cap, and what waits for you.
class RunSummaryNode extends StatelessWidget {
  const RunSummaryNode({super.key, required this.run, this.onOpenBrick});
  final ExecutionRun run;
  final ValueChanged<String>? onOpenBrick;

  /// A waves run: the wave in progress and the bricks done, the budget, and a pause, a gate or a
  /// send-back that waits for you.
  List<Widget> _waves(BuildContext context, ExecutionRun run) {
    final s = context.s;
    final t = context.tokens;
    final wave = run.currentWave;
    final at = wave == null ? run.waves.length : run.waves.indexOf(wave) + 1;
    final waiting = run.bricks.where((b) => b.awaitingGate != null).toList();
    final budget = run.budgetOrCost;
    Widget chip(String key, String text, VoidCallback? onTap) => InkWell(
      key: ValueKey(key),
      onTap: onTap,
      borderRadius: BorderRadius.circular(NasaqRadius.pill),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
        decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
        child: Text(
          text,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: context.text.labelSmall?.copyWith(color: t.warning),
        ),
      ),
    );
    return [
      Text(
        s.boardWaves(at, run.waves.length, run.doneCount, run.bricks.length),
        key: const ValueKey('run-card-waves'),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: context.text.labelSmall?.copyWith(color: t.text),
      ),
      const SizedBox(height: NasaqSpace.s1),
      Row(
        key: const ValueKey('run-card-budget'),
        children: [
          Expanded(child: RunBudgetMeter(budget: budget, compact: true)),
          const SizedBox(width: NasaqSpace.s2),
          Text(
            budget.capUsd == null
                ? money(context, budget.spentUsd)
                : s.runCost(money(context, budget.spentUsd), money(context, budget.capUsd)),
            maxLines: 1,
            style: context.text.labelSmall?.copyWith(color: t.textMuted),
          ),
        ],
      ),
      const SizedBox(height: NasaqSpace.s1),
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: run.pause != null
            ? chip(
                'run-card-paused',
                s.boardPaused(run.pause!.reason),
                onOpenBrick == null ? null : () => onOpenBrick!(''),
              )
            : waiting.isNotEmpty
            ? chip(
                'run-card-waiting',
                s.boardWaiting(waiting.length),
                onOpenBrick == null ? null : () => onOpenBrick!(waiting.first.brick),
              )
            : run.sendBacks.isNotEmpty
            ? chip('run-card-sent-back', s.boardSentBack, onOpenBrick == null ? null : () => onOpenBrick!(''))
            : const SizedBox.shrink(),
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final appDir = s.isArabic ? TextDirection.rtl : TextDirection.ltr;
    final waiting = run.status == 'waiting';
    final done = run.status == 'done';
    return Semantics(
      button: true,
      label: s.runView,
      child: Container(
        width: runSummarySize.width,
        height: runSummarySize.height,
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(
            color: done ? t.success : (waiting ? t.warning : t.borderStrong),
            width: done || waiting ? 2 : 1,
          ),
        ),
        child: Directionality(
          textDirection: appDir,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  NasaqIcon('play', size: 14, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s2),
                  Flexible(child: MonoText(run.id, size: 12, weight: FontWeight.w500, maxLines: 1)),
                  const SizedBox(width: NasaqSpace.s2),
                  Flexible(child: RunStatusChip(run.status)),
                  const Spacer(),
                  Text(
                    money(context, run.costUsd ?? 0),
                    maxLines: 1,
                    style: context.text.labelSmall?.copyWith(color: t.textMuted),
                  ),
                ],
              ),
              const SizedBox(height: NasaqSpace.s2),
              if (run.waved) ..._waves(context, run),
              for (final b in run.waved ? const <BrickRun>[] : run.bricks.take(2))
                Padding(
                  padding: const EdgeInsets.only(bottom: 2),
                  child: InkWell(
                    key: ValueKey('run-card-${b.brick}'),
                    onTap: onOpenBrick == null ? null : () => onOpenBrick!(b.brick),
                    borderRadius: BorderRadius.circular(NasaqRadius.xs),
                    child: Row(
                      children: [
                        MonoText(b.brick, size: 11, weight: FontWeight.w500, maxLines: 1),
                        const SizedBox(width: NasaqSpace.s1),
                        if (b.awaitingGate case final g?)
                          Flexible(
                            child: Container(
                              key: ValueKey('run-card-gate-${b.brick}'),
                              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
                              decoration: BoxDecoration(
                                color: t.warningSoft,
                                borderRadius: BorderRadius.circular(NasaqRadius.pill),
                              ),
                              child: Text(
                                '${s.humanGate(g.gate)} · ${s.brickGateStatus(g.status)}',
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: context.text.labelSmall?.copyWith(color: t.warning),
                              ),
                            ),
                          )
                        else
                          Flexible(
                            child: Text(
                              '${s.nodeStatus(b.state)} · ${s.brickAttemptOf(b.attempt, b.maxAttempts)}',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: context.text.labelSmall?.copyWith(color: t.textSubtle),
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
              const Spacer(),
              MonoText(run.branch, size: 10, color: t.textSubtle, maxLines: 1),
            ],
          ),
        ),
      ),
    );
  }
}
