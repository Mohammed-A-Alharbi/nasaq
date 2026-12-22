import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/execution_model.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart' show BulletLine, SubHeading, startAlign;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart' show NodeStatusChip, PlanRiskChip;
import 'run_hardening.dart' show NextDayCard;
import 'run_review.dart';
import 'run_widgets.dart';

// The review queue at scale (M10; execution.md §10): bricks waiting for a person across runs, the
// review minutes used today against the daily allowance, and for the brick opened its diff, the
// evidence, Al-Mudaqqiq's verdict and the decision (approve, or send it to rework), with the
// minutes it took. Opening a review is what starts its clock in the engine.

/// Today's review minutes: used against the allowance, waiting, left, and whether what waits is
/// more than fits today.
class ReviewCapacityBar extends StatelessWidget {
  const ReviewCapacityBar({super.key, required this.capacity, this.fallbackDay});
  final ReviewCapacity capacity;

  /// The UTC day to show when the capacity doesn't say which it counts (the run's `cycle.day`).
  final String? fallbackDay;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = capacity;
    final perDay = c.minutesPerDay;
    return Column(
      key: const ValueKey('capacity-bar'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(
          c.none ? s.noReviewTimeToday : s.reviewUsedToday(c.reviewedTodayMin, perDay),
          key: const ValueKey('capacity-used'),
          style: context.text.titleSmall,
        ),
        if (!c.none) ...[
          const SizedBox(height: NasaqSpace.s1),
          ClipRRect(
            borderRadius: BorderRadius.circular(NasaqRadius.pill),
            child: LinearProgressIndicator(
              value: (c.reviewedTodayMin / perDay).clamp(0.0, 1.0),
              minHeight: 6,
              backgroundColor: t.raised,
              valueColor: AlwaysStoppedAnimation(c.over ? t.warning : t.info),
            ),
          ),
        ],
        const SizedBox(height: NasaqSpace.s1),
        Text(
          [s.minutesLeftToday(c.leftMin), s.reviewWaiting(c.waitingMin)].join(' · '),
          key: const ValueKey('capacity-left'),
          style: context.text.bodySmall?.copyWith(color: t.textMuted),
        ),
        if (c.over) ...[
          const SizedBox(height: NasaqSpace.s1),
          KeyedSubtree(key: const ValueKey('capacity-over'), child: InlineNote(s.capacityOver, danger: false)),
        ],
        if (c.day.isNotEmpty ? c.day : fallbackDay ?? '' case final day when day.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: Text(
              s.capacityDay(day),
              key: const ValueKey('capacity-day'),
              style: context.text.labelSmall?.copyWith(color: t.textSubtle),
            ),
          ),
      ],
    );
  }
}

/// The review queue: today's capacity, the bricks waiting for a person (oldest first), the review
/// opened with its diff, evidence, verdict and decision, and the decisions taken today.
class ReviewQueuePanel extends StatelessWidget {
  const ReviewQueuePanel({super.key, required this.model});
  final ExecutionModel model;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final queue = model.queue ?? const <ReviewQueueItem>[];
    final open = model.reviewing;
    final review = open == null ? null : model.reviews[open];
    final item = queue.where((i) => i.brick == open).firstOrNull;
    final capacity = model.capacity;
    const gap = SizedBox(height: NasaqSpace.s3);
    return SingleChildScrollView(
      key: const ValueKey('review-queue-panel'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.reviewQueueLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          gap,
          if (model.run case final r? when r.waitingForDay) ...[
            NextDayCard(cycle: r.cycle!, onSelect: model.select),
            gap,
          ],
          RunSection(
            key: const ValueKey('review-capacity-today'),
            title: s.reviewCapacityTitle,
            child: capacity == null
                ? Text(s.capacityUnknown, style: context.text.bodySmall?.copyWith(color: t.textMuted))
                : ReviewCapacityBar(capacity: capacity, fallbackDay: model.run?.cycle?.day),
          ),
          gap,
          RunSection(
            key: const ValueKey('review-queue-list'),
            title: s.reviewQueueTitle,
            tone: queue.isEmpty ? null : t.warning,
            trailing: queue.isEmpty ? null : TagChip('${queue.length}', bg: t.warningSoft, fg: t.warning),
            child: ReviewQueueList(items: queue, selected: open, onSelect: model.openReview),
          ),
          if (open != null) ...[
            gap,
            if (review == null)
              const Align(alignment: AlignmentDirectional.centerStart, child: NasaqMark(size: 20, loading: true))
            else
              ReviewDetail(key: ValueKey('review-detail-$open'), model: model, review: review, item: item),
          ] else if (queue.isNotEmpty) ...[
            gap,
            Text(s.selectReview, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
          gap,
          RunSection(
            key: const ValueKey('reviews-today'),
            title: s.decidedToday,
            child: ReviewRecordList(items: model.reviewsToday),
          ),
        ],
      ),
    );
  }
}

/// One opened review: the brick and the gate waiting, what it is meant to do, Al-Mudaqqiq's verdict,
/// the evidence with the diff, and the decision with the minutes it took.
class ReviewDetail extends StatefulWidget {
  const ReviewDetail({super.key, required this.model, required this.review, this.item});
  final ExecutionModel model;
  final ReviewMessage review;

  /// The queue item, while the brick still waits.
  final ReviewQueueItem? item;

  @override
  State<ReviewDetail> createState() => _ReviewDetailState();
}

class _ReviewDetailState extends State<ReviewDetail> {
  bool _patch = true;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final model = widget.model;
    final r = widget.review;
    final code = r.brick.brick;
    // The run on screen has the freshest state of its bricks; else the review's own.
    final onScreen = model.run?.brick(code);
    final b = onScreen ?? r.brick;
    final gate = b.awaitingGate ?? r.gate;
    final runId = r.run.isEmpty ? widget.item?.run : r.run;
    final runBranch = model.run != null && model.run!.id == runId ? model.run!.branch : '';
    final pack = r.evidence;
    final contract = r.contract;
    const gap = SizedBox(height: NasaqSpace.s3);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        PlanCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Wrap(
                spacing: NasaqSpace.s2,
                runSpacing: NasaqSpace.s1,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  MonoText(code, size: 15, weight: FontWeight.w500),
                  NodeStatusChip(b.state),
                  if (gate != null) BrickGateChip(gate),
                  if (widget.item != null && widget.item!.risk.isNotEmpty && widget.item!.risk != 'low')
                    PlanRiskChip(widget.item!.risk),
                  if (runId != null) MonoText(runId, size: 12, color: t.textMuted),
                ],
              ),
              if (b.title.isNotEmpty || (contract?.title.isNotEmpty ?? false)) ...[
                const SizedBox(height: NasaqSpace.s1),
                Text(
                  b.title.isNotEmpty ? b.title : contract!.title,
                  textDirection: directionOf(b.title, Directionality.of(context)),
                  textAlign: startAlign(context),
                  style: context.text.titleMedium,
                ),
              ],
              if (r.openedUnix != null && r.openedUnix! > 0)
                Text(
                  s.reviewOpenedAt(agoUnix(context, r.openedUnix!)),
                  key: const ValueKey('review-opened'),
                  style: context.text.labelSmall?.copyWith(color: t.textSubtle),
                ),
              if (contract != null && contract.deliverable.isNotEmpty) ...[
                SubHeading(s.deliverableTitle),
                Text(
                  contract.deliverable,
                  textDirection: directionOf(contract.deliverable, Directionality.of(context)),
                  textAlign: startAlign(context),
                  style: context.text.bodySmall,
                ),
              ],
              if (contract != null && contract.acceptance.isNotEmpty) ...[
                SubHeading(s.acceptanceTitle),
                for (final a in contract.acceptance) BulletLine(a.text),
              ],
              const SizedBox(height: NasaqSpace.s2),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(
                  key: const ValueKey('review-open-brick'),
                  onPressed: () => model.select(code),
                  icon: NasaqIcon('arrow-right', size: 14, color: t.text),
                  label: Text(s.openTheBrick),
                ),
              ),
            ],
          ),
        ),
        if (gate != null && gate.awaiting) ...[
          gap,
          BrickDecisionCard(
            key: ValueKey('review-decide-$code-${gate.gate}'),
            model: model,
            brick: b.awaitingGate == null ? b.withGate(gate) : b,
            runBranch: runBranch.isEmpty ? s.theRunBranch : runBranch,
            run: runId,
          ),
        ] else if (gate != null) ...[
          gap,
          InlineNote(s.reviewDecided(s.brickGateStatus(gate.status)), danger: false),
        ],
        gap,
        RunSection(
          key: const ValueKey('review-verdict'),
          title: s.reviewerVerdictTitle,
          child: pack?.review == null
              ? Text(s.reviewPending, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              : ReviewPanel(review: pack!.review!, builderModel: pack.models.builder),
        ),
        if (pack != null && pack.checks.isNotEmpty) ...[
          gap,
          RunSection(
            key: const ValueKey('review-checks'),
            title: s.checksTitle,
            child: ChecksPanel(self: const [], layer1: pack.checks),
          ),
        ],
        gap,
        RunSection(
          key: const ValueKey('review-evidence'),
          title: s.evidenceTitle,
          child: pack == null && r.diff.isEmpty
              ? Text(s.evidenceNone, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              : EvidencePanel(
                  message: EvidenceMessage(
                    brick: code,
                    path: b.evidence ?? widget.item?.evidence ?? '',
                    evidence: pack ?? EvidencePack(brick: code, run: runId ?? ''),
                    diff: r.diff,
                  ),
                  patchOpen: _patch,
                  onShowPatch: r.diff.isEmpty ? null : () => setState(() => _patch = !_patch),
                ),
        ),
      ],
    );
  }
}

/// The B-gate decisions taken today, newest first: the brick, the gate, the decision, the minutes
/// it took and how they were counted, and how long the brick waited.
class ReviewRecordList extends StatelessWidget {
  const ReviewRecordList({super.key, required this.items});
  final List<ReviewRecord>? items;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final list = items;
    if (list == null) {
      return const Align(alignment: AlignmentDirectional.centerStart, child: NasaqMark(size: 16, loading: true));
    }
    if (list.isEmpty) {
      return Text(
        s.noDecisionsToday,
        key: const ValueKey('reviews-today-empty'),
        style: context.text.bodySmall?.copyWith(color: t.textMuted),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (i, r) in list.indexed)
          Padding(
            key: ValueKey('review-record-$i'),
            padding: const EdgeInsets.symmetric(vertical: 2),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                MonoText(r.brick, size: 12, weight: FontWeight.w500),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Text(
                    [
                      s.humanGate(r.gate),
                      s.gateDecision(r.decision),
                      if (r.by.isNotEmpty) r.by,
                      gateReviewText(context, minutes: r.minutes, source: r.source, estimate: r.estimateMin),
                      if (r.waitedSecs != null) s.waitedFor(s.secsShort(r.waitedSecs!)),
                    ].where((x) => x.isNotEmpty).join(' · '),
                    style: context.text.bodySmall,
                  ),
                ),
                if (r.run.isNotEmpty) MonoText(r.run, size: 11, color: t.textSubtle),
              ],
            ),
          ),
      ],
    );
  }
}
