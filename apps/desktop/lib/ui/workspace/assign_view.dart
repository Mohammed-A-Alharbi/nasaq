import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/assign_model.dart';
import '../../state/editor_tabs.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'assign_cards.dart';
import 'assign_gate.dart';
import 'assign_panel.dart';
import 'assign_waves.dart';
import 'assign_widgets.dart';
import 'capabilities_view.dart' show TagChip;
import 'intake_widgets.dart' show InlineNote;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart' show GateStatusChip;
import 'history_bar.dart' show FacetFilterBar;

/// Below this width the side panel goes under the waves instead of beside them.
const _sideBySide = 900.0;

/// The Assignment view (Al-Muwazzi): run the assigner on the approved plan and follow its steps
/// live, then MIMAR+: gate G2, stale bricks, the budget with its options, what Stage 3 sets up and
/// what can't be assigned, and the waves as a canvas (C6) or a sortable table, with the selected
/// brick's side panel (pin, unpin, re-assign). Everything is the engine's: this view sends commands
/// and draws replies.
class AssignView extends StatefulWidget {
  const AssignView({
    super.key,
    required this.session,
    this.onOpenPlan,
    this.onOpenView,
    this.onOpenEnv,
    this.onOpenRun,
  });
  final WorkspaceSession session;

  /// Opens the Plan view, at a brick when given.
  final ValueChanged<String?>? onOpenPlan;

  /// Opens a workspace view (an unassignable item's fix: Hiraf, providers, connections).
  final ValueChanged<WorkspaceView>? onOpenView;

  /// Opens the Environment view (after G2 is approved).
  final VoidCallback? onOpenEnv;

  /// Opens the Run view at a brick.
  final ValueChanged<String>? onOpenRun;

  @override
  State<AssignView> createState() => _AssignViewState();
}

class _AssignViewState extends State<AssignView> {
  final _fit = ValueNotifier<int>(0);
  String? _selected;
  bool _table = false, _deps = true, _cardsOpen = true;

  /// The revision shown when it isn't the current one, and a diff marked on the waves.
  int? _viewRev;
  AssignDiff? _compare;

  WorkspaceSession get session => widget.session;
  AssignModel get model => session.assign;

  @override
  void dispose() {
    _fit.dispose();
    super.dispose();
  }

  void _select(String code) => setState(() => _selected = code);

  Future<void> _pickRev(int rev) async {
    if (rev == model.rev) {
      setState(() {
        _viewRev = null;
        _compare = null;
      });
      return;
    }
    final (m, err) = await model.loadRev(rev);
    if (!mounted) return;
    if (m == null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? '')));
      return;
    }
    setState(() {
      _viewRev = rev;
      _compare = null;
    });
  }

  Future<void> _compareWithCurrent() async {
    final from = _viewRev, to = model.rev;
    if (from == null || to == null) return;
    final (diff, err) = await model.diff(from, to);
    if (!mounted) return;
    if (diff == null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? '')));
      return;
    }
    setState(() {
      _viewRev = null;
      _compare = diff;
    });
  }

  Future<void> _action(Unassignable u, AssignAction a) async {
    final c = a.engineCommand;
    if (c != null) {
      final r = await model.runAction(u.brick, c);
      if (mounted) setState(() => _selected = u.brick);
      if (r.diff != null && mounted) setState(() => _compare = r.diff);
      return;
    }
    switch (a.kind) {
      case 'set_route' when a.route != null:
        final r = await model.pin(u.brick, routeBinding(a.route!));
        if (r.diff != null && mounted) setState(() => _compare = r.diff);
      case 'mark_human':
        await model.pin(u.brick, 'human');
      case 'install_hirfa':
        widget.onOpenView?.call(WorkspaceView.toolchain);
      case 'add_provider':
        widget.onOpenView?.call(WorkspaceView.settings);
      case 'allow_cloud':
        widget.onOpenView?.call(WorkspaceView.rules);
      case 'change_plan':
        widget.onOpenPlan?.call(u.brick);
      default:
        _select(u.brick);
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final current = model.current;
    final shown = _viewRev == null ? current : (model.revs[_viewRev!] ?? current);
    final plus = shown?.mimarPlus;
    final readOnly = _viewRev != null && _viewRev != current?.rev;
    final run = session.stageRuns[assignStageId];
    final g1 = session.plan.gate?.status;
    final stale = model.stale;
    return LayoutBuilder(
      builder: (context, box) {
        if (current == null && model.loadError == null) {
          return const Center(child: NasaqMark(size: 40, loading: true));
        }
        final top = <Widget>[
          _header(context, shown, plus != null),
          if (plus != null && session.history.facets != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            FacetFilterBar(model: session.history),
          ],
          if (model.loadError != null && current == null) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(model.loadError!),
          ],
          if (model.running) ...[const SizedBox(height: NasaqSpace.s4), _Progress(model: model, run: run)],
          if (model.runError != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(s.assignFailed(model.runError!), key: const ValueKey('assign-run-error')),
          ],
          if (!model.running && plus == null) ...[
            const SizedBox(height: NasaqSpace.s4),
            _StartCard(model: model, g1: g1, onOpenPlan: () => widget.onOpenPlan?.call(null)),
          ],
          if (plus != null && readOnly) ...[
            const SizedBox(height: NasaqSpace.s3),
            _ReadOnlyBanner(
              rev: _viewRev!,
              onCompare: _compareWithCurrent,
              onBack: () => setState(() => _viewRev = null),
            ),
          ],
          if (plus != null && !readOnly && _cardsOpen) ...[
            const SizedBox(height: NasaqSpace.s4),
            AssignGateCard(model: model, plus: plus, onOpenEnv: widget.onOpenEnv),
            if (stale.isNotEmpty) ...[
              const SizedBox(height: NasaqSpace.s3),
              StaleCard(model: model, plan: session.plan.plan, codes: stale, onSelect: _select),
            ],
            const SizedBox(height: NasaqSpace.s3),
            LayoutBuilder(
              builder: (context, b) {
                final budget = BudgetCard(model: model, plus: plus, onSelect: _select);
                final needs = NeedsCard(
                  plus: plus,
                  busy: model.editing,
                  onAction: _action,
                  onSelect: _select,
                  onConnect: (_) => widget.onOpenView?.call(WorkspaceView.capabilities),
                );
                if (b.maxWidth < 980) {
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      budget,
                      const SizedBox(height: NasaqSpace.s3),
                      needs,
                    ],
                  );
                }
                return Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(child: budget),
                    const SizedBox(width: NasaqSpace.s3),
                    Expanded(child: needs),
                  ],
                );
              },
            ),
          ],
          if (_compare != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            PlanCard(
              key: const ValueKey('assign-compare'),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      Expanded(
                        child: Text(
                          _compare!.from == null || _compare!.to == null
                              ? s.changesTitle
                              : s.compareAssignTitle(_compare!.from!, _compare!.to!),
                          style: context.text.titleSmall,
                        ),
                      ),
                      TextButton(
                        key: const ValueKey('close-assign-compare'),
                        onPressed: () => setState(() => _compare = null),
                        child: Text(s.closeCompare),
                      ),
                    ],
                  ),
                  AssignDiffView(diff: _compare!, onTapBrick: _select),
                ],
              ),
            ),
          ],
        ];
        final cards = ConstrainedBox(
          constraints: BoxConstraints(maxHeight: plus == null ? box.maxHeight - 48 : box.maxHeight * 0.45),
          child: SingleChildScrollView(
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: top),
          ),
        );
        return Padding(
          padding: const EdgeInsets.all(NasaqSpace.s6),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              cards,
              if (plus != null) ...[
                const SizedBox(height: NasaqSpace.s3),
                _CoordinatorRow(coordinator: plus.coordinator, assigner: plus.meta.assigner),
                const SizedBox(height: NasaqSpace.s3),
                Expanded(child: _body(context, plus, readOnly, box.maxWidth)),
              ],
            ],
          ),
        );
      },
    );
  }

  Widget _header(BuildContext context, AssignmentMessage? shown, bool has) {
    final s = context.s;
    final t = context.tokens;
    final m = shown;
    final plus = m?.mimarPlus;
    final revs = model.revisions ?? const <AssignRevision>[];
    final title = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.assignment, style: context.text.displaySmall),
        const SizedBox(height: NasaqSpace.s1),
        Text(
          s.assignLead,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: context.text.bodyMedium?.copyWith(color: t.textMuted),
        ),
        if (m != null && m.rev != null) ...[
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (plus != null && plus.meta.request.isNotEmpty) TagChip(plus.meta.request, bg: t.raised, fg: t.text),
              TagChip(s.assignRevLabel(m.rev!), key: const ValueKey('assign-rev'), bg: t.raised, fg: t.text),
              if (m.planRev != null)
                TagChip(
                  s.forPlanRev(m.planRev!),
                  bg: m.livePlanRev != null && m.livePlanRev != m.planRev ? t.warningSoft : t.raised,
                  fg: m.livePlanRev != null && m.livePlanRev != m.planRev ? t.warning : t.textMuted,
                ),
              if (m.state != 'ready') TagChip(s.assignState(m.state), bg: t.warningSoft, fg: t.warning),
              GateStatusChip(model.gate?.status ?? m.gate, auto: model.gate?.auto ?? false, gate: 'G2'),
            ],
          ),
        ],
      ],
    );
    if (!has) return title;
    final actions = Wrap(
      spacing: NasaqSpace.s2,
      runSpacing: NasaqSpace.s2,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        SegmentedButton<bool>(
          key: const ValueKey('assign-mode'),
          showSelectedIcon: false,
          segments: [
            ButtonSegment(
              value: false,
              label: Text(s.wavesView),
              icon: NasaqIcon('route', size: 14, color: t.text),
            ),
            ButtonSegment(
              value: true,
              label: Text(s.tableView),
              icon: NasaqIcon('menu', size: 14, color: t.text),
            ),
          ],
          selected: {_table},
          onSelectionChanged: (v) => setState(() => _table = v.first),
        ),
        if (!_table)
          FilterChip(
            key: const ValueKey('assign-toggle-deps'),
            label: Text(s.showDependencies),
            selected: _deps,
            onSelected: (v) => setState(() => _deps = v),
          ),
        if (!_table)
          TextButton(key: const ValueKey('assign-fit'), onPressed: () => _fit.value++, child: Text(s.fitBoard)),
        TextButton(
          key: const ValueKey('assign-cards'),
          onPressed: () => setState(() => _cardsOpen = !_cardsOpen),
          child: Text(_cardsOpen ? s.hideSummary : s.showSummary),
        ),
        if (revs.isNotEmpty)
          PopupMenuButton<int>(
            key: const ValueKey('assign-rev-picker'),
            tooltip: s.revisions,
            onSelected: _pickRev,
            itemBuilder: (context) => [
              for (final r in revs)
                PopupMenuItem(
                  key: ValueKey('assign-rev-${r.rev}'),
                  value: r.rev,
                  child: Text(s.assignRevisionItem(r.rev, r.cause.kind, r.current, r.cause.summary, r.estimatedUsd)),
                ),
            ],
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  NasaqIcon('clock', size: 14, color: t.text),
                  const SizedBox(width: NasaqSpace.s1),
                  Text(s.revisionsCount(revs.length), style: context.text.labelMedium),
                ],
              ),
            ),
          ),
        OutlinedButton.icon(
          key: const ValueKey('assign-again'),
          onPressed: model.running || _viewRev != null ? null : () => model.start(),
          icon: NasaqIcon('play', size: 14, color: t.text),
          label: Text(s.assignAgain),
        ),
      ],
    );
    return LayoutBuilder(
      builder: (context, box) => box.maxWidth < 980
          ? Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                title,
                const SizedBox(height: NasaqSpace.s3),
                actions,
              ],
            )
          : Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(child: title),
                const SizedBox(width: NasaqSpace.s4),
                Flexible(
                  child: Align(alignment: AlignmentDirectional.topEnd, child: actions),
                ),
              ],
            ),
    );
  }

  Widget _body(BuildContext context, MimarPlus plus, bool readOnly, double width) {
    final t = context.tokens;
    final codes = plus.bricks.toSet();
    final selected = _selected != null && codes.contains(_selected) ? _selected : null;
    final marks = <String, String>{
      if (_compare != null) ...{
        for (final a in _compare!.added) a: 'added',
        for (final c in _compare!.changed) c.brick: 'changed',
      },
    };
    final stale = readOnly ? <String>{} : model.stale.toSet();
    final keep = session.history.matching;
    final dimmed = keep == null
        ? const <String>{}
        : {
            for (final c in codes)
              if (!keep.contains(c)) c,
          };
    final waves = Container(
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        color: _table ? t.surface : t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: _table
          ? AssignTable(
              plus: plus,
              plan: session.plan.plan,
              stale: stale,
              selected: selected,
              marks: marks,
              onSelect: _select,
            )
          : WavesCanvas(
              session: session,
              plus: plus,
              plan: session.plan.plan,
              stale: stale,
              selected: selected,
              showDeps: _deps,
              marks: marks,
              dimmed: dimmed,
              readOnly: readOnly,
              fitSignal: _fit,
              onSelect: _select,
            ),
    );
    final panel = Container(
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: selected == null
          ? Center(
              child: Padding(
                padding: const EdgeInsets.all(NasaqSpace.s6),
                child: Text(
                  context.s.selectBrickHint,
                  textAlign: TextAlign.center,
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
              ),
            )
          : AssignSidePanel(
              session: session,
              plus: plus,
              code: selected,
              readOnly: readOnly,
              onSelect: _select,
              onOpenInPlan: widget.onOpenPlan,
              onOpenRun: widget.onOpenRun,
              onMarkDiff: (d) => setState(() => _compare = d),
            ),
    );
    if (width < _sideBySide) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(flex: 3, child: waves),
          const SizedBox(height: NasaqSpace.s3),
          Expanded(flex: 2, child: panel),
        ],
      );
    }
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(child: waves),
        const SizedBox(width: NasaqSpace.s3),
        SizedBox(width: 380, child: panel),
      ],
    );
  }
}

/// Al-Munassiq, the run's coordinator, with its model and why; and what the assigner ran on.
class _CoordinatorRow extends StatelessWidget {
  const _CoordinatorRow({required this.coordinator, required this.assigner});
  final AssignCoordinator coordinator;
  final AssignerInfo? assigner;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = coordinator;
    return Container(
      key: const ValueKey('assign-coordinator'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s2),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: Row(
        children: [
          NasaqIcon('users', size: 16, color: t.onPrimarySoft),
          const SizedBox(width: NasaqSpace.s2),
          Text(s.coordinator, style: context.text.labelLarge),
          const SizedBox(width: NasaqSpace.s2),
          Flexible(
            child: Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s1,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (c.single)
                  TagChip(s.noCoordinator, bg: t.raised, fg: t.textMuted)
                else ...[
                  RouteChip(c.route),
                  if (c.resolved != null) MonoText(shortModel(c.resolved!), size: 12),
                ],
              ],
            ),
          ),
          const SizedBox(width: NasaqSpace.s3),
          Expanded(
            flex: 2,
            child: Text(
              c.reason,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              textDirection: directionOf(c.reason, Directionality.of(context)),
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
          ),
          if (assigner case final a? when a.model != null || a.costUsd != null)
            Tooltip(
              message: [
                if (a.role.isNotEmpty) a.role,
                ?a.model,
                if (a.reviewed) s.assignerReviewed,
                if (a.costUsd != null) s.usd(a.costUsd!),
                ?a.error,
              ].join(' · '),
              child: NasaqIcon('info', size: 14, color: a.error == null ? t.textMuted : t.warning),
            ),
        ],
      ),
    );
  }
}

/// *Assign the plan*: what the assigner does, and the start, which needs G1 approved.
class _StartCard extends StatelessWidget {
  const _StartCard({required this.model, required this.g1, required this.onOpenPlan});
  final AssignModel model;

  /// G1's status for the plan.
  final String? g1;
  final VoidCallback onOpenPlan;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final approved = g1 == 'approved';
    return PlanCard(
      key: const ValueKey('assign-start'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.assignStartTitle, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s2),
          Text(s.assignStartLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          if (!approved) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(s.assignNeedsG1, danger: false),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: TextButton(
                key: const ValueKey('assign-open-plan'),
                onPressed: onOpenPlan,
                child: Text(s.openPlan),
              ),
            ),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: FilledButton.icon(
              key: const ValueKey('start-assigning'),
              onPressed: model.running || !approved ? null : () => model.start(),
              icon: NasaqIcon('play', size: 16, color: context.colors.onPrimary),
              label: Text(s.startAssigning),
            ),
          ),
        ],
      ),
    );
  }
}

/// The assigner's run, live: step N of M and what it is doing.
class _Progress extends StatelessWidget {
  const _Progress({required this.model, required this.run});
  final AssignModel model;
  final StageRun? run;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final since = model.runStartedAt;
    final r = run != null && (since == null || !run!.startedAt.isBefore(since.subtract(const Duration(seconds: 1))))
        ? run
        : null;
    final total = r?.total ?? 0;
    return PlanCard(
      key: const ValueKey('assign-progress'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const LiveDot(size: 8),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.assigning, style: context.text.titleSmall)),
              if (r != null && total > 0)
                Text(s.stepOf(r.step, total), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          ClipRRect(
            borderRadius: BorderRadius.circular(NasaqRadius.pill),
            child: LinearProgressIndicator(
              value: r == null || total == 0 ? null : (r.step / total).clamp(0, 1).toDouble(),
              minHeight: 4,
              color: t.dot,
              backgroundColor: t.sunken,
            ),
          ),
          const SizedBox(height: NasaqSpace.s2),
          Text(
            r == null || r.message.isEmpty ? s.assignerStarting : r.message,
            key: const ValueKey('assign-progress-message'),
            textDirection: directionOf(r?.message ?? '', Directionality.of(context)),
            style: context.text.bodySmall?.copyWith(color: t.textMuted),
          ),
        ],
      ),
    );
  }
}

class _ReadOnlyBanner extends StatelessWidget {
  const _ReadOnlyBanner({required this.rev, required this.onBack, required this.onCompare});
  final int rev;
  final VoidCallback onBack, onCompare;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      key: const ValueKey('assign-read-only'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s2),
      decoration: BoxDecoration(color: t.infoSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
      child: Row(
        children: [
          NasaqIcon('clock', size: 16, color: t.info),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Text(context.s.readOnlyAssignRev(rev), style: context.text.bodySmall?.copyWith(color: t.info)),
          ),
          TextButton(
            key: const ValueKey('assign-compare-current'),
            onPressed: onCompare,
            child: Text(context.s.compareWithCurrent),
          ),
          TextButton(key: const ValueKey('assign-back-to-live'), onPressed: onBack, child: Text(context.s.backToLive)),
        ],
      ),
    );
  }
}
