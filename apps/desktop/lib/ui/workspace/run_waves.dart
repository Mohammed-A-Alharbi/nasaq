import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/execution_model.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart' show SubHeading, startAlign;
import 'intake_widgets.dart' show InlineNote;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart' show NodeStatusChip;
import 'run_delivery.dart' show DeliveryCard;
import 'run_graph.dart';
import 'run_hardening.dart';
import 'run_review.dart' show executionRefusal;
import 'run_widgets.dart';

// The Run view of a waves run (Al-Munassiq, M9; execution.md §10): waves as lanes with a live card
// per brick, the budget against its 80 % and 100 % thresholds and the decision a person takes
// there, review capacity, the integration order into the run branch with its conflicts, the
// failure policy at work, the coordinator's judgement calls (marked as the model's or code's), a
// send-back to the planner, a recovery after a restart, and a Git graph per brick. The engine (or
// its service) runs all of it; this draws what it says and sends a person's decisions.

/// A dollar amount for a label, `$2.00`.
String _usd(BuildContext context, double? v) => money(context, v);

/// The whole run of a plan: what needs you first (a budget pause, a send-back, a recovery), then
/// the budget and review capacity, the waves as lanes, integration, failures, judgement calls and
/// the Git graph.
class WavesRunPanel extends StatelessWidget {
  const WavesRunPanel({super.key, required this.model, this.onOpenPlan});
  final ExecutionModel model;
  final ValueChanged<String>? onOpenPlan;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final run = model.run!;
    final w = model.waves;
    const gap = SizedBox(height: NasaqSpace.s3);
    final pause = run.pause;
    return SingleChildScrollView(
      key: const ValueKey('waves-panel'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (model.delivery != null) ...[
            DeliveryCard(model: model, onOpenReport: () => model.select(runReportKey)),
            gap,
          ],
          if (run.waitingForDay) ...[NextDayCard(cycle: run.cycle!, onSelect: model.select), gap],
          if (w?.recovered case final rec?) ...[RecoveredBanner(message: rec), gap],
          if (pause != null && pause.budget) ...[BudgetDecisionCard(model: model), gap],
          if (pause != null && !pause.budget) ...[PauseNote(pause: pause), gap],
          for (final sb in run.sendBacks) ...[
            SendBackCard(
              brick: sb.brick,
              proposal: sb.proposal,
              instruction: w?.sendBacks.where((m) => m.brick == sb.brick).lastOrNull?.instruction,
              onOpenPlan: onOpenPlan,
            ),
            gap,
          ],
          LayoutBuilder(
            builder: (context, box) {
              final budget = RunSection(
                key: const ValueKey('budget-section'),
                title: s.runBudgetTitle,
                child: RunBudgetMeter(budget: run.budgetOrCost, unpriced: run.unpriced),
              );
              final review = RunSection(
                key: const ValueKey('review-capacity'),
                title: s.reviewCapacityTitle,
                child: ReviewCapacityView(review: run.review),
              );
              final coordinator = RunSection(
                key: const ValueKey('coordinator-card'),
                title: s.coordinatorTitle,
                child: CoordinatorView(coordinator: run.coordinator),
              );
              if (box.maxWidth < 900) return Column(children: [budget, gap, review, gap, coordinator]);
              return IntrinsicHeight(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Expanded(flex: 3, child: budget),
                    const SizedBox(width: NasaqSpace.s3),
                    Expanded(flex: 2, child: review),
                    const SizedBox(width: NasaqSpace.s3),
                    Expanded(flex: 2, child: coordinator),
                  ],
                ),
              );
            },
          ),
          if (run.costs case final c?) ...[
            gap,
            RunSection(
              key: const ValueKey('costs-section'),
              title: s.costsTitle,
              child: RunCostsView(costs: c),
            ),
          ],
          gap,
          RunSection(
            key: const ValueKey('lanes-card'),
            title: s.wavesTitle,
            trailing: Text(
              s.wavesProgress(run.doneCount, run.bricks.length),
              style: context.text.labelSmall?.copyWith(color: context.tokens.textMuted),
            ),
            child: WaveLanesView(run: run, selected: model.selected, onSelect: model.select),
          ),
          gap,
          RunSection(
            key: const ValueKey('integration-card'),
            title: s.integrationTitle(run.branch),
            child: IntegrationView(run: run, steps: w?.integration ?? const [], graph: w?.graph),
          ),
          gap,
          RunSection(
            key: const ValueKey('failures-card'),
            title: s.failuresTitle,
            child: FailureList(run: run, failures: w?.failures ?? const []),
          ),
          gap,
          RunSection(
            key: const ValueKey('decisions-card'),
            title: s.decisionsTitle,
            child: DecisionList(decisions: w?.decisions ?? const []),
          ),
          gap,
          RunSection(
            key: const ValueKey('graph-card'),
            title: s.gitGraphTitle,
            child: w?.graph == null
                ? Text(s.gitGraphEmpty, style: context.text.bodySmall?.copyWith(color: context.tokens.textMuted))
                : RunGitGraph(graph: w!.graph!, run: run, onSelect: model.select),
          ),
        ],
      ),
    );
  }
}

/// The builders at once, then each wave as a lane with a card per brick: its live state, model,
/// attempt, cost and the gate that waits for you.
class WaveLanesView extends StatelessWidget {
  const WaveLanesView({super.key, required this.run, this.selected, this.onSelect});
  final ExecutionRun run;
  final String? selected;
  final ValueChanged<String>? onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final inWaves = {for (final w in run.waves) ...w.bricks};
    // Bricks the coordinator added (integration bricks) sit after the waves.
    final extra = [
      for (final b in run.bricks)
        if (!inWaves.contains(b.brick)) b.brick,
    ];
    return Column(
      key: const ValueKey('wave-lanes'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (run.lanes.isNotEmpty)
          Wrap(
            key: const ValueKey('builder-lanes'),
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.buildersAtOnce(run.maxParallel), style: context.text.labelMedium),
              for (final l in run.lanes)
                Container(
                  key: ValueKey('builder-lane-${l.lane}'),
                  padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 2, NasaqSpace.s2, 2),
                  decoration: BoxDecoration(
                    color: l.free ? t.surface : t.infoSoft,
                    borderRadius: BorderRadius.circular(NasaqRadius.pill),
                    border: Border.all(color: l.free ? t.border : t.info),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(s.builderLane(l.lane), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                      const SizedBox(width: NasaqSpace.s1),
                      if (l.free)
                        Text(s.laneFree, style: context.text.labelSmall?.copyWith(color: t.textSubtle))
                      else
                        MonoText(l.brick!, size: 11, color: t.info),
                    ],
                  ),
                ),
            ],
          ),
        for (final w in run.waves) ...[
          const SizedBox(height: NasaqSpace.s3),
          _WaveLane(wave: w, run: run, selected: selected, onSelect: onSelect),
        ],
        if (extra.isNotEmpty) ...[
          const SizedBox(height: NasaqSpace.s3),
          _WaveLane(
            wave: RunWave(id: s.addedByCoordinator, kind: 'serial', bricks: extra, status: 'active'),
            run: run,
            selected: selected,
            onSelect: onSelect,
            label: s.addedByCoordinator,
          ),
        ],
        if (run.excluded.isNotEmpty) ...[
          SubHeading(s.excludedTitle),
          for (final e in run.excluded) _ExcludedRow(item: e),
        ],
      ],
    );
  }
}

class _ExcludedRow extends StatelessWidget {
  const _ExcludedRow({required this.item});
  final ExcludedBrick item;

  @override
  Widget build(BuildContext context) => Padding(
    key: ValueKey('excluded-${item.brick}'),
    padding: const EdgeInsets.only(top: 2),
    child: Row(
      children: [
        MonoText(item.brick, size: 11, color: context.tokens.textMuted),
        const SizedBox(width: NasaqSpace.s2),
        Expanded(
          child: Text(
            item.reason,
            textDirection: directionOf(item.reason, Directionality.of(context)),
            textAlign: startAlign(context),
            style: context.text.bodySmall?.copyWith(color: context.tokens.textMuted),
          ),
        ),
      ],
    ),
  );
}

/// One wave: its id, kind and status, then its bricks side by side (they run in parallel) or in a
/// row with arrows (one after another).
class _WaveLane extends StatelessWidget {
  const _WaveLane({required this.wave, required this.run, this.selected, this.onSelect, this.label});
  final RunWave wave;
  final ExecutionRun run;
  final String? selected;
  final ValueChanged<String>? onSelect;
  final String? label;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final (bg, border) = switch (wave.status) {
      'active' => (t.surface, t.info),
      'done' => (t.surface, t.success),
      _ => (t.sunken, t.border),
    };
    final cards = [
      for (final code in wave.bricks)
        if (run.brick(code) case final b?)
          RunBrickCard(brick: b, selected: selected == code, onTap: onSelect == null ? null : () => onSelect!(code)),
    ];
    return Container(
      key: ValueKey('wave-${wave.id}'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: BorderDirectional(start: BorderSide(color: border, width: 3)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              if (label == null) MonoText(wave.id, size: 12, weight: FontWeight.w500),
              if (label != null) Text(label!, style: context.text.labelMedium),
              const SizedBox(width: NasaqSpace.s2),
              if (label == null)
                Text(s.waveKind(wave.kind), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
              const Spacer(),
              Text(
                s.waveStatus(wave.status),
                key: ValueKey('wave-${wave.id}-${wave.status}'),
                style: context.text.labelSmall?.copyWith(
                  color: wave.done ? t.success : (wave.active ? t.info : t.textSubtle),
                ),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              for (var i = 0; i < cards.length; i++) ...[
                cards[i],
                if (!wave.parallel && i < cards.length - 1) NasaqIcon('chevron-right', size: 14, color: t.textSubtle),
              ],
            ],
          ),
        ],
      ),
    );
  }
}

/// A brick in a lane: its code and title, its live state, the model building it, the attempt and
/// cost, the lane it holds, and the gate waiting for you.
class RunBrickCard extends StatelessWidget {
  const RunBrickCard({super.key, required this.brick, this.selected = false, this.onTap});
  final BrickRun brick;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final b = brick;
    final gate = b.awaitingGate;
    final tone = gate != null
        ? t.warning
        : switch (b.state) {
            'done' => t.success,
            'blocked' => t.danger,
            'rework' => t.warning,
            _ => selected ? context.colors.primary : t.border,
          };
    return SizedBox(
      width: 236,
      child: Material(
        color: selected ? t.raised : t.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          side: BorderSide(color: tone, width: selected || gate != null ? 2 : 1),
        ),
        child: InkWell(
          key: ValueKey('lane-brick-${b.brick}'),
          onTap: onTap,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          child: Padding(
            padding: const EdgeInsets.all(NasaqSpace.s2),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    MonoText(b.brick, size: 12, weight: FontWeight.w500, maxLines: 1),
                    const SizedBox(width: NasaqSpace.s1),
                    if (b.integrationBrick)
                      Flexible(
                        child: TagChip(s.integrationBrickTag, bg: t.warningSoft, fg: t.warning),
                      ),
                    const Spacer(),
                    if (b.lane != null)
                      Text(
                        s.builderLane(b.lane!),
                        key: ValueKey('lane-of-${b.brick}'),
                        style: context.text.labelSmall?.copyWith(color: t.info),
                      ),
                  ],
                ),
                if (b.title.isNotEmpty)
                  Text(
                    b.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    textDirection: directionOf(b.title, Directionality.of(context)),
                    textAlign: startAlign(context),
                    style: context.text.bodySmall,
                  ),
                const SizedBox(height: NasaqSpace.s1),
                Wrap(
                  spacing: NasaqSpace.s1,
                  runSpacing: 2,
                  children: [
                    NodeStatusChip(b.state),
                    if (gate != null)
                      Container(
                        key: ValueKey('lane-gate-${b.brick}'),
                        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
                        decoration: BoxDecoration(
                          color: t.warningSoft,
                          borderRadius: BorderRadius.circular(NasaqRadius.pill),
                        ),
                        child: Text(
                          '${s.humanGate(gate.gate)} · ${s.brickGateStatus(gate.status)}',
                          style: context.text.labelSmall?.copyWith(color: t.warning),
                        ),
                      ),
                    if (b.sentBack != null) TagChip(s.sentBackTag, bg: t.warningSoft, fg: t.warning),
                    if (b.isolation case final iso? when iso.fellBack || iso.container) TierChip(iso),
                    if (b.integration?.status == 'conflict' && b.state != 'done')
                      TagChip(s.conflictTag, bg: t.warningSoft, fg: t.warning),
                  ],
                ),
                const SizedBox(height: NasaqSpace.s1),
                MonoText(b.builder.model.isEmpty ? '–' : b.builder.model, size: 10, color: t.textMuted, maxLines: 1),
                Text(
                  [
                    s.brickAttemptOf(b.attempt, b.maxAttempts),
                    if (b.used.costUsd != null) money(context, b.used.costUsd),
                    if (b.failures.isNotEmpty) s.failuresCount(b.failures.length),
                  ].join(' · '),
                  key: ValueKey('lane-meta-${b.brick}'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: context.text.labelSmall?.copyWith(color: t.textSubtle),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// The run's spend against its cap, with the two thresholds marked: at [RunBudget.pauseAt] (80 %)
/// no new brick starts; at [RunBudget.stopAt] (100 %) builders stop after their current step.
class RunBudgetMeter extends StatelessWidget {
  const RunBudgetMeter({super.key, required this.budget, this.unpriced = false, this.compact = false});
  final RunBudget budget;
  final bool unpriced;

  /// Only the bar (the Board's run card).
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final b = budget;
    final f = b.fraction;
    final shown = (f ?? 0).clamp(0.0, 1.0);
    final tone = f == null
        ? t.textMuted
        : f >= b.stopAt
        ? t.danger
        : (f >= b.pauseAt ? t.warning : t.info);
    final bar = SizedBox(
      height: compact ? 6 : 10,
      child: LayoutBuilder(
        builder: (context, box) => Stack(
          clipBehavior: Clip.none,
          children: [
            Container(
              decoration: BoxDecoration(color: t.raised, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
            ),
            FractionallySizedBox(
              alignment: AlignmentDirectional.centerStart,
              widthFactor: shown,
              child: Container(
                key: const ValueKey('budget-fill'),
                decoration: BoxDecoration(color: tone, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
              ),
            ),
            // The 80 % mark.
            PositionedDirectional(
              start: box.maxWidth * b.pauseAt.clamp(0.0, 1.0) - 1,
              top: -2,
              bottom: -2,
              child: Container(key: const ValueKey('budget-mark-pause'), width: 2, color: t.warning),
            ),
          ],
        ),
      ),
    );
    if (compact) return bar;
    return Column(
      key: const ValueKey('run-budget-meter'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                b.capUsd == null ? s.noRunCap : s.spentOfCap(_usd(context, b.spentUsd), _usd(context, b.capUsd)),
                key: const ValueKey('budget-spent'),
                style: context.text.titleSmall,
              ),
            ),
            if (f != null) Text(s.percent((f * 100).round()), style: context.text.labelMedium?.copyWith(color: tone)),
          ],
        ),
        const SizedBox(height: NasaqSpace.s2),
        bar,
        const SizedBox(height: NasaqSpace.s2),
        if (b.capUsd != null)
          Text(
            s.budgetThresholds(
              (b.pauseAt * 100).round(),
              _usd(context, b.pauseAtUsd),
              (b.stopAt * 100).round(),
              _usd(context, b.capUsd! * b.stopAt),
            ),
            key: const ValueKey('budget-thresholds'),
            style: context.text.bodySmall?.copyWith(color: t.textMuted),
          ),
        if (b.liveUsd > 0)
          Text(s.budgetLive(_usd(context, b.liveUsd)), style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
        if (b.acknowledged)
          Text(
            s.budgetAcknowledged,
            key: const ValueKey('budget-acknowledged'),
            style: context.text.labelSmall?.copyWith(color: t.textSubtle),
          ),
        if (b.cheapOnly)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: TagChip(s.cheapOnlyTag, bg: t.infoSoft, fg: t.info),
          ),
        for (final r in b.raised)
          Text(
            s.capRaised(_usd(context, r.from), _usd(context, r.to), r.by),
            style: context.text.labelSmall?.copyWith(color: t.textMuted),
          ),
        if (unpriced) ...[const SizedBox(height: NasaqSpace.s1), InlineNote(s.unpricedCapNote, danger: false)],
      ],
    );
  }
}

/// Review minutes today: used, waiting for you and still free, and the bricks held back because
/// their review wouldn't fit today.
class ReviewCapacityView extends StatelessWidget {
  const ReviewCapacityView({super.key, required this.review});
  final RunReviewCapacity review;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = review;
    final perDay = r.minutesPerDay;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(
          perDay == null ? s.reviewedToday(r.reviewedTodayMin) : s.reviewUsedToday(r.reviewedTodayMin, perDay),
          key: const ValueKey('review-used'),
          style: context.text.titleSmall,
        ),
        const SizedBox(height: NasaqSpace.s1),
        if (perDay != null && perDay > 0)
          ClipRRect(
            borderRadius: BorderRadius.circular(NasaqRadius.pill),
            child: LinearProgressIndicator(
              value: ((r.reviewedTodayMin + r.waitingMin) / perDay).clamp(0.0, 1.0),
              minHeight: 6,
              backgroundColor: t.raised,
              valueColor: AlwaysStoppedAnimation(t.info),
            ),
          ),
        const SizedBox(height: NasaqSpace.s1),
        Text(s.reviewWaiting(r.waitingMin), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
        if (r.held.isNotEmpty) ...[
          const SizedBox(height: NasaqSpace.s1),
          Text(s.reviewHeld, style: context.text.labelSmall?.copyWith(color: t.warning)),
          Wrap(
            spacing: NasaqSpace.s1,
            children: [for (final h in r.held) MonoText(h, size: 11, color: t.warning)],
          ),
        ],
      ],
    );
  }
}

/// The coordinator's model (asked only for judgement calls), or why there is none.
class CoordinatorView extends StatelessWidget {
  const CoordinatorView({super.key, required this.coordinator});
  final RunCoordinator coordinator;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = coordinator;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (c.hasModel) ...[
          MonoText(c.model!, size: 12, maxLines: 1),
          if (c.route != null) Text(c.route!, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            s.coordinatorCalls(c.calls, money(context, c.costUsd ?? 0)),
            key: const ValueKey('coordinator-calls'),
            style: context.text.bodySmall,
          ),
        ] else
          Text(s.noCoordinatorModel, key: const ValueKey('no-coordinator'), style: context.text.bodySmall),
        if (c.reason != null) Text(c.reason!, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
        const SizedBox(height: NasaqSpace.s1),
        Text(s.coordinatorLead, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
      ],
    );
  }
}

/// A budget threshold paused the run: what was spent, what happens to bricks already building,
/// and the person's options (only those the engine offers). One primary action: at 80 % continue to
/// the cap; at 100 % raise the cap.
class BudgetDecisionCard extends StatefulWidget {
  const BudgetDecisionCard({super.key, required this.model});
  final ExecutionModel model;

  @override
  State<BudgetDecisionCard> createState() => _BudgetDecisionCardState();
}

class _BudgetDecisionCardState extends State<BudgetDecisionCard> {
  final _cap = TextEditingController();
  String? _forRun;

  ExecutionModel get model => widget.model;

  /// A cap above what is spent: half as much again, at least a dollar more.
  static double suggestedCap(RunBudget b) {
    final cap = b.capUsd ?? b.spentUsd;
    final up = cap * 0.5 < 1 ? 1.0 : cap * 0.5;
    return ((cap + up) * 100).roundToDouble() / 100;
  }

  @override
  void dispose() {
    _cap.dispose();
    super.dispose();
  }

  double? get _value => double.tryParse(_cap.text.replaceAll(r'$', '').replaceAll(',', '.').trim());

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final run = model.run!;
    final pause = run.pause!;
    final budget = run.budgetOrCost;
    if (_forRun != run.id) {
      _forRun = run.id;
      _cap.text = suggestedCap(budget).toStringAsFixed(2);
    }
    final busy = model.busyWith(run.id);
    final result = model.results[run.id];
    final exhausted = pause.exhausted;
    final options = pause.options.isEmpty
        ? (exhausted ? const ['raise_cap', 'cheap_only', 'stop'] : const ['resume', 'raise_cap', 'stop'])
        : pause.options;
    final value = _value;
    final capOk = value != null && value > budget.spentUsd;
    final raiseLabel = s.raiseCapAndContinue(value == null ? '–' : _usd(context, value));
    final raise = options.contains('raise_cap');
    Future<void> doRaise() => model.decideBudget('raise_cap', capUsd: value);
    return PlanCard(
      key: const ValueKey('budget-decision'),
      tone: exhausted ? t.danger : t.warning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('wallet', size: 16, color: exhausted ? t.danger : t.warning),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(
                  exhausted ? s.budgetExhaustedTitle : s.budgetPausedTitle((budget.pauseAt * 100).round()),
                  key: ValueKey('budget-decision-${pause.reason}'),
                  style: context.text.titleSmall,
                ),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            exhausted ? s.budgetExhaustedLead : s.budgetPausedLead,
            style: context.text.bodySmall?.copyWith(color: t.textMuted),
          ),
          if (pause.note.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(
              pause.note,
              key: const ValueKey('budget-note'),
              textDirection: directionOf(pause.note, Directionality.of(context)),
              textAlign: startAlign(context),
              style: context.text.bodySmall,
            ),
          ],
          const SizedBox(height: NasaqSpace.s2),
          RunBudgetMeter(budget: budget, compact: true),
          if (raise) ...[
            const SizedBox(height: NasaqSpace.s3),
            Row(
              children: [
                SizedBox(
                  width: 140,
                  child: TextField(
                    key: const ValueKey('budget-cap-field'),
                    controller: _cap,
                    onChanged: (_) => setState(() {}),
                    keyboardType: const TextInputType.numberWithOptions(decimal: true),
                    inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r'[0-9.,$]'))],
                    style: context.mono(size: 13),
                    decoration: InputDecoration(labelText: s.newCapLabel, isDense: true),
                  ),
                ),
                const SizedBox(width: NasaqSpace.s2),
                if (!capOk)
                  Expanded(
                    child: Text(
                      s.capMustExceed(_usd(context, budget.spentUsd)),
                      style: context.text.labelSmall?.copyWith(color: t.danger),
                    ),
                  ),
              ],
            ),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              if (options.contains('resume'))
                FilledButton.icon(
                  key: const ValueKey('budget-resume'),
                  onPressed: busy ? null : model.resume,
                  icon: NasaqIcon('play', size: 14, color: busy ? t.textSubtle : context.colors.onPrimary),
                  label: Text(s.continueToCap(_usd(context, budget.capUsd))),
                ),
              if (raise)
                exhausted
                    ? FilledButton(
                        key: const ValueKey('budget-raise'),
                        onPressed: busy || !capOk ? null : doRaise,
                        child: Text(raiseLabel),
                      )
                    : OutlinedButton(
                        key: const ValueKey('budget-raise'),
                        onPressed: busy || !capOk ? null : doRaise,
                        child: Text(raiseLabel),
                      ),
              if (options.contains('cheap_only'))
                OutlinedButton(
                  key: const ValueKey('budget-cheap'),
                  onPressed: busy ? null : () => model.decideBudget('cheap_only'),
                  child: Text(s.continueCheapOnly),
                ),
              if (options.contains('stop'))
                TextButton(
                  key: const ValueKey('budget-stop'),
                  onPressed: busy ? null : () => model.decideBudget('stop'),
                  child: Text(s.stopTheRun),
                ),
            ],
          ),
          if (result != null && !result.ok) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(executionRefusal(context, result)),
          ],
        ],
      ),
    );
  }
}

/// A pause that isn't the budget's: by a person, or after repeated provider outages.
class PauseNote extends StatelessWidget {
  const PauseNote({super.key, required this.pause});
  final RunPause pause;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return PlanCard(
      key: ValueKey('pause-${pause.reason}'),
      tone: t.warning,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          NasaqIcon('pause', size: 16, color: t.warning),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(s.pauseTitle(pause.reason), style: context.text.titleSmall),
                const SizedBox(height: 2),
                Text(s.pauseLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                if (pause.note.isNotEmpty)
                  Text(
                    pause.note,
                    textDirection: directionOf(pause.note, Directionality.of(context)),
                    style: context.text.bodySmall,
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// The engine was restarted and another host took the run over from its journal and Git.
class RecoveredBanner extends StatelessWidget {
  const RecoveredBanner({super.key, required this.message});
  final RunRecoveredMessage message;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final m = message;
    return Container(
      key: const ValueKey('recovered-banner'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(color: t.infoSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          NasaqIcon('checkpoint', size: 16, color: t.info),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(s.resumedAfterRestart, style: context.text.titleSmall?.copyWith(color: t.info)),
                const SizedBox(height: 2),
                Text(
                  s.recoveredLead(m.journalRecords, m.interrupted.length, m.mergesConfirmed.length),
                  style: context.text.bodySmall,
                ),
                for (final i in m.interrupted)
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: Row(
                      children: [
                        MonoText(i.brick, size: 11),
                        const SizedBox(width: NasaqSpace.s2),
                        Expanded(
                          child: Text(
                            s.recoveredAction(i.action, i.state, i.attempt),
                            style: context.text.labelSmall?.copyWith(color: t.textMuted),
                          ),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// A blocked brick went back to the planner: the plan was revised as a proposal, which needs G1
/// (and G2) again before a run builds it.
class SendBackCard extends StatelessWidget {
  const SendBackCard({super.key, required this.brick, this.proposal, this.instruction, this.onOpenPlan});
  final String brick;
  final String? proposal, instruction;
  final ValueChanged<String>? onOpenPlan;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return PlanCard(
      key: ValueKey('send-back-$brick'),
      tone: t.warning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('route', size: 16, color: t.warning),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.sentBackTitle(brick), style: context.text.titleSmall)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            proposal == null ? s.sendBackFailedLead : s.plannerSendBackLead(proposal!),
            key: const ValueKey('send-back-lead'),
            style: context.text.bodySmall,
          ),
          if (instruction != null && instruction!.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(
              instruction!,
              textDirection: directionOf(instruction!, Directionality.of(context)),
              textAlign: startAlign(context),
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
          ],
          if (onOpenPlan != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: FilledButton.icon(
                key: ValueKey('open-proposal-$brick'),
                onPressed: () => onOpenPlan!(brick),
                icon: NasaqIcon('arrow-right', size: 14, color: context.colors.onPrimary),
                label: Text(proposal == null ? s.openInPlan : s.openProposalInPlan(proposal!)),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// The order bricks are merged into the run branch: merged (oldest first), merging, queued; then
/// each conflict and how it is resolved (rebase and resolve, or an integration brick), by code or
/// the coordinator.
class IntegrationView extends StatelessWidget {
  const IntegrationView({super.key, required this.run, this.steps = const [], this.graph});
  final ExecutionRun run;
  final List<RunIntegrationMessage> steps;
  final RunGraphMessage? graph;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    // Merged, in merge order: from the graph, else from the steps seen, else from the bricks.
    final merged = <String>{
      ...?graph?.merges.map((m) => m.brick),
      for (final m in steps)
        if (m.step == 'merged' || m.step == 'already_merged') m.brick,
      for (final b in run.bricks)
        if (b.merge != null) b.brick,
    }.toList();
    final merging = run.integration.merging;
    final queue = <String>{
      ...run.integration.queue,
      for (final b in run.bricks)
        if (b.state == 'integrating' && b.integration?.status == 'queued') b.brick,
    }.where((b) => b != merging && !merged.contains(b)).toList();
    final conflicts = steps.where((m) => const {'conflict', 'rebase', 'integration_brick'}.contains(m.step)).toList();
    if (merged.isEmpty && merging == null && queue.isEmpty && conflicts.isEmpty) {
      return Text(s.integrationEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    }
    String? mergeOf(String brick) {
      final g = graph?.merges.where((m) => m.brick == brick).firstOrNull?.sha;
      return g ?? run.brick(brick)?.merge ?? steps.where((m) => m.brick == brick && m.merge != null).lastOrNull?.merge;
    }

    Widget row(String brick, String label, Color tone, {String? sha, int? n}) => Padding(
      key: ValueKey('integration-$brick'),
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        children: [
          SizedBox(
            width: 24,
            child: Text(n == null ? '' : '$n', style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
          ),
          MonoText(brick, size: 12),
          const SizedBox(width: NasaqSpace.s2),
          Text(label, style: context.text.labelSmall?.copyWith(color: tone)),
          if (sha != null) ...[
            const SizedBox(width: NasaqSpace.s2),
            MonoText(shortSha(sha), size: 11, color: t.textMuted),
          ],
        ],
      ),
    );
    return Column(
      key: const ValueKey('integration-order'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (var i = 0; i < merged.length; i++)
          row(merged[i], s.integrationStep('merged'), t.success, sha: mergeOf(merged[i]), n: i + 1),
        if (merging != null) row(merging, s.integrationStep('merging'), t.info),
        for (final q in queue) row(q, s.integrationStep('queued'), t.textMuted),
        if (conflicts.isNotEmpty) ...[
          SubHeading(s.mergeConflictsTitle),
          for (final c in conflicts) _ConflictRow(step: c),
        ],
      ],
    );
  }
}

class _ConflictRow extends StatelessWidget {
  const _ConflictRow({required this.step});
  final RunIntegrationMessage step;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = step;
    final tone = c.conflict ? t.warning : t.info;
    return Padding(
      key: ValueKey('conflict-${c.brick}-${c.step}'),
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: NasaqIcon(c.conflict ? 'warning' : 'branch', size: 13, color: tone),
          ),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: NasaqSpace.s2,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    MonoText(c.brick, size: 12),
                    Text(s.integrationStep(c.step), style: context.text.labelMedium?.copyWith(color: tone)),
                    if (c.integrationBrick != null) MonoText(c.integrationBrick!, size: 12, color: t.warning),
                    DecidedByChip(byModel: c.by == 'coordinator'),
                  ],
                ),
                if (c.files.isNotEmpty) MonoText(c.files.join('  '), size: 11, color: t.textMuted),
                if (c.reason != null)
                  Text(
                    c.reason!,
                    textDirection: directionOf(c.reason!, Directionality.of(context)),
                    textAlign: startAlign(context),
                    style: context.text.bodySmall?.copyWith(color: t.textMuted),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// Who made a call: the coordinator model, or code's rule.
class DecidedByChip extends StatelessWidget {
  const DecidedByChip({super.key, required this.byModel, this.model});
  final bool byModel;
  final String? model;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Container(
      key: ValueKey(byModel ? 'decided-by-model' : 'decided-by-code'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(
        color: byModel ? t.primarySoft : t.raised,
        borderRadius: BorderRadius.circular(NasaqRadius.pill),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(byModel ? 'sparkle' : 'code', size: 11, color: byModel ? t.onPrimarySoft : t.textMuted),
          const SizedBox(width: 3),
          Flexible(
            child: Text(
              byModel ? s.decidedByModel : s.decidedByCode,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: context.text.labelSmall?.copyWith(color: byModel ? t.onPrimarySoft : t.textMuted),
            ),
          ),
          if (byModel && model != null) ...[
            const SizedBox(width: NasaqSpace.s1),
            Flexible(child: MonoText(model!, size: 10, color: t.onPrimarySoft, maxLines: 1)),
          ],
        ],
      ),
    );
  }
}

/// The failure policy at work: each failed attempt, what it was, and what was done (another try,
/// the fallback model, one route up, blocked, sent back to the planner).
class FailureList extends StatelessWidget {
  const FailureList({super.key, required this.run, this.failures = const [], this.brick});
  final ExecutionRun run;
  final List<RunFailureMessage> failures;

  /// Only this brick's.
  final String? brick;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    // Live failures when this app saw them; else what the run keeps per brick.
    final rows = failures.isNotEmpty
        ? [
            for (final f in failures)
              if (brick == null || f.brick == brick)
                (f.brick, f.attempt, f.kind, f.action, f.fromModel, f.toModel, f.error),
          ]
        : [
            for (final b in run.bricks)
              if (brick == null || b.brick == brick)
                for (final f in b.failures) (b.brick, f.attempt, f.kind, f.action, f.model, null, f.error),
          ];
    if (rows.isEmpty) {
      return Text(s.failuresEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    }
    return Column(
      key: const ValueKey('failure-list'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (code, attempt, kind, action, from, to, error) in rows)
          Padding(
            key: ValueKey('failure-$code-$attempt-$action'),
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsets.only(top: 2),
                  child: NasaqIcon(
                    action == 'blocked' || action == 'send_back' ? 'error' : 'warning',
                    size: 13,
                    color: action == 'blocked' || action == 'send_back' ? t.danger : t.warning,
                  ),
                ),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: NasaqSpace.s2,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          MonoText(code, size: 12),
                          Text(
                            '${s.brickAttemptOf(attempt, null)} · ${s.failureKind(kind)}',
                            style: context.text.labelSmall?.copyWith(color: t.textMuted),
                          ),
                          Text(s.failureAction(action), style: context.text.labelMedium?.copyWith(color: t.warning)),
                        ],
                      ),
                      if (from != null && to != null && from != to)
                        MonoText('$from → $to', size: 11, color: t.textMuted)
                      else if (from != null)
                        MonoText(from, size: 11, color: t.textSubtle),
                      if (error.isNotEmpty) MonoText(error, size: 11, color: t.textMuted, maxLines: 2),
                    ],
                  ),
                ),
              ],
            ),
          ),
      ],
    );
  }
}

/// The judgement calls of the run: the question, the options code offered, the choice, and who
/// chose: the coordinator model (marked, with its model and cost) or code's default rule.
class DecisionList extends StatelessWidget {
  const DecisionList({super.key, this.decisions = const []});
  final List<RunDecisionMessage> decisions;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    if (decisions.isEmpty) {
      return Text(s.decisionsEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    }
    return Column(
      key: const ValueKey('decision-list'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (i, d) in decisions.indexed)
          Padding(
            key: ValueKey('decision-$i-${d.question}'),
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: NasaqSpace.s2,
                  runSpacing: 2,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    if (d.brick != null) MonoText(d.brick!, size: 12),
                    Text(s.decisionQuestion(d.question), style: context.text.labelMedium),
                    Text(
                      s.decisionChoice(s.decisionOption(d.choice)),
                      style: context.text.labelMedium?.copyWith(color: t.info),
                    ),
                    DecidedByChip(byModel: d.byModel, model: d.model),
                    if (d.costUsd != null && d.costUsd! > 0)
                      Text(money(context, d.costUsd), style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
                  ],
                ),
                if (d.options.isNotEmpty)
                  Text(
                    s.decisionOptions(d.options.map(s.decisionOption).join(' · ')),
                    style: context.text.labelSmall?.copyWith(color: t.textSubtle),
                  ),
                if (d.reason.isNotEmpty)
                  Text(
                    d.reason,
                    textDirection: directionOf(d.reason, Directionality.of(context)),
                    textAlign: startAlign(context),
                    style: context.text.bodySmall?.copyWith(color: t.textMuted),
                  ),
              ],
            ),
          ),
      ],
    );
  }
}

/// A brick of a waves run, beyond its pulse: its wave and lane, the integration brick it is, its
/// way into the run branch, a rebase, the models tried, an escalation, its failures and the calls
/// made about it, and its own Git graph.
class WavesBrickSection extends StatelessWidget {
  const WavesBrickSection({super.key, required this.model, required this.brick, this.onOpenPlan});
  final ExecutionModel model;
  final BrickRun brick;
  final ValueChanged<String>? onOpenPlan;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final b = brick;
    final run = model.run!;
    final w = model.waves;
    final decisions = w?.decisionsOf(b.brick).toList() ?? const <RunDecisionMessage>[];
    const gap = SizedBox(height: NasaqSpace.s3);
    return Column(
      key: ValueKey('waves-brick-${b.brick}'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (b.sentBack != null) ...[
          SendBackCard(
            brick: b.brick,
            proposal: b.sentBack!.proposal,
            instruction: w?.sendBacks.where((m) => m.brick == b.brick).lastOrNull?.instruction,
            onOpenPlan: onOpenPlan,
          ),
          gap,
        ],
        RunSection(
          key: const ValueKey('brick-coordination'),
          title: s.inTheRunTitle,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Wrap(
                spacing: NasaqSpace.s2,
                runSpacing: NasaqSpace.s1,
                children: [
                  if (b.wave != null) TagChip(s.waveLabel(b.wave!), bg: t.raised, fg: t.text),
                  if (b.lane != null) TagChip(s.builderLane(b.lane!), bg: t.infoSoft, fg: t.info),
                  if (b.integration != null)
                    TagChip(
                      s.integrationStep(b.integration!.status),
                      bg: b.integration!.status == 'merged' ? t.successSoft : t.raised,
                      fg: b.integration!.status == 'merged' ? t.success : t.textMuted,
                    ),
                  if (b.verified) TagChip(s.verifiedTag, bg: t.successSoft, fg: t.success),
                ],
              ),
              if (b.integrates != null) ...[
                const SizedBox(height: NasaqSpace.s2),
                Text(s.integratesLead(b.integrates!.brick), style: context.text.bodySmall),
                MonoText(b.integrates!.files.join('  '), size: 11, color: t.textMuted),
              ],
              if (b.rebase != null) ...[
                const SizedBox(height: NasaqSpace.s2),
                Text(
                  s.rebaseLead(shortSha(b.rebase!.onto)),
                  key: const ValueKey('rebase-lead'),
                  style: context.text.bodySmall,
                ),
                MonoText(b.rebase!.files.join('  '), size: 11, color: t.textMuted),
              ],
              if (b.modelsTried.length > 1) ...[
                SubHeading(s.modelsTried),
                MonoText(b.modelsTried.join(' → '), size: 11, color: t.textMuted),
              ],
              if (b.escalated != null) ...[
                const SizedBox(height: NasaqSpace.s1),
                Text(
                  s.escalatedLead(
                    b.escalated!.fromRoute ?? '–',
                    b.escalated!.toRoute ?? '–',
                    b.escalated!.afterFailures,
                  ),
                  key: const ValueKey('escalated-lead'),
                  style: context.text.bodySmall?.copyWith(color: t.warning),
                ),
              ],
              SubHeading(s.failuresTitle),
              FailureList(run: run, failures: w?.failuresOf(b.brick).toList() ?? const [], brick: b.brick),
              if (decisions.isNotEmpty) ...[SubHeading(s.decisionsTitle), DecisionList(decisions: decisions)],
            ],
          ),
        ),
        gap,
        RunSection(
          key: const ValueKey('brick-graph-card'),
          title: s.gitGraphTitle,
          child: w?.graph?.brick(b.brick) == null
              ? Text(s.gitGraphEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              : RunGitGraph(graph: w!.graph!, run: run, only: b.brick),
        ),
      ],
    );
  }
}

/// A run of the whole plan before it starts: whether it can, its waves and builders at once, each
/// brick's model and estimate, the bricks left out, the coordinator, the budget with its
/// thresholds and the review capacity; then the one action that starts it.
class WavesStartPanel extends StatelessWidget {
  const WavesStartPanel({super.key, required this.model});
  final ExecutionModel model;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final pre = model.planPreflight;
    final busy = model.busyWith(planRunKey);
    final result = model.results[planRunKey];
    final parallel = model.maxParallel ?? pre?.maxParallel ?? 2;
    final canStart = (pre?.ok ?? false) && !busy;
    final bricks = {for (final b in pre?.bricks ?? const <PreflightBrick>[]) b.brick: b};
    return SingleChildScrollView(
      key: const ValueKey('waves-start-panel'),
      child: PlanCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(s.runWholePlanTitle, style: context.text.titleMedium),
            const SizedBox(height: NasaqSpace.s1),
            Text(s.runWholePlanLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            SubHeading(s.preflightTitle),
            if (pre == null)
              const Align(alignment: AlignmentDirectional.centerStart, child: NasaqMark(size: 20, loading: true))
            else ...[
              if (pre.problems.isNotEmpty) ...[
                Text(s.cantStartYet, style: context.text.labelMedium?.copyWith(color: t.warning)),
                for (final p in pre.problems)
                  Padding(
                    key: const ValueKey('plan-preflight-problem'),
                    padding: const EdgeInsets.only(top: 2),
                    child: InlineNote(p, danger: false),
                  ),
                const SizedBox(height: NasaqSpace.s2),
              ],
              Row(
                children: [
                  Text(
                    s.buildersAtOnce(parallel),
                    key: const ValueKey('plan-parallel'),
                    style: context.text.labelMedium,
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  IconButton(
                    key: const ValueKey('parallel-minus'),
                    tooltip: s.fewerBuilders,
                    onPressed: parallel <= 1 ? null : () => model.previewPlan(parallel: parallel - 1),
                    icon: NasaqIcon('minus', size: 14, color: parallel <= 1 ? t.textSubtle : t.text),
                  ),
                  IconButton(
                    key: const ValueKey('parallel-plus'),
                    tooltip: s.moreBuilders,
                    onPressed: parallel >= 16 ? null : () => model.previewPlan(parallel: parallel + 1),
                    icon: NasaqIcon('plus', size: 14, color: parallel >= 16 ? t.textSubtle : t.text),
                  ),
                ],
              ),
              for (final w in pre.waves)
                Padding(
                  key: ValueKey('plan-wave-${w.id}'),
                  padding: const EdgeInsets.only(top: NasaqSpace.s2),
                  child: Container(
                    padding: const EdgeInsets.all(NasaqSpace.s2),
                    decoration: BoxDecoration(
                      color: t.sunken,
                      borderRadius: BorderRadius.circular(NasaqRadius.md),
                      border: BorderDirectional(start: BorderSide(color: t.info, width: 3)),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Row(
                          children: [
                            MonoText(w.id, size: 12, weight: FontWeight.w500),
                            const SizedBox(width: NasaqSpace.s2),
                            Text(s.waveKind(w.kind), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                          ],
                        ),
                        for (final code in w.bricks)
                          Padding(
                            padding: const EdgeInsets.only(top: 2),
                            child: Wrap(
                              spacing: NasaqSpace.s2,
                              runSpacing: 2,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: [
                                MonoText(code, size: 11),
                                ConstrainedBox(
                                  constraints: const BoxConstraints(maxWidth: 260),
                                  child: Text(
                                    bricks[code]?.title ?? '',
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: context.text.bodySmall,
                                  ),
                                ),
                                if (bricks[code] case final b?) ...[
                                  MonoText(b.builder.model, size: 10, color: t.textMuted, maxLines: 1),
                                  if (b.estimateUsd != null)
                                    Text(money(context, b.estimateUsd), style: context.text.labelSmall),
                                  for (final g in b.gates) BrickGateChip(g),
                                ],
                              ],
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
              if (pre.excluded.isNotEmpty) ...[
                SubHeading(s.excludedTitle),
                for (final e in pre.excluded) _ExcludedRow(item: e),
              ],
              SubHeading(s.runBudgetTitle),
              Text(
                s.planBudgetLine(
                  _usd(context, pre.budget.estimatedUsd),
                  _usd(context, pre.budget.capUsd),
                  _usd(context, pre.budget.pauseAtUsd),
                  _usd(context, pre.budget.stopAtUsd),
                ),
                key: const ValueKey('plan-budget'),
                style: context.text.bodySmall,
              ),
              if (pre.review.minutesPerDay != null)
                Text(
                  s.reviewPerDay(pre.review.minutesPerDay!),
                  key: const ValueKey('plan-review'),
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
              SubHeading(s.coordinatorTitle),
              CoordinatorView(coordinator: pre.coordinator),
              for (final w in pre.warnings)
                Padding(
                  padding: const EdgeInsets.only(top: NasaqSpace.s1),
                  child: InlineNote(w, danger: false),
                ),
            ],
            const SizedBox(height: NasaqSpace.s4),
            Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                FilledButton.icon(
                  key: const ValueKey('waves-start'),
                  onPressed: canStart ? model.startPlan : null,
                  icon: NasaqIcon('play', size: 14, color: canStart ? context.colors.onPrimary : t.textSubtle),
                  label: Text(
                    pre == null ? s.runWholePlan : s.runPlanOn(pre.bricks.length, pre.waves.length, pre.runBranch),
                  ),
                ),
                TextButton(
                  key: const ValueKey('plan-preflight-check'),
                  onPressed: busy ? null : () => model.previewPlan(),
                  child: Text(s.checkBeforeStart),
                ),
              ],
            ),
            const SizedBox(height: NasaqSpace.s2),
            Text(s.runKeepsGoing, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
            if (result != null && !result.ok) ...[
              const SizedBox(height: NasaqSpace.s2),
              KeyedSubtree(
                key: ValueKey('waves-start-error-${result.code ?? 'failed'}'),
                child: InlineNote(executionRefusal(context, result)),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
