import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/execution_model.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'env_widgets.dart' show askEnvReason;
import 'existing_widgets.dart' show startAlign;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart' show PlanRiskChip;
import 'run_widgets.dart';

/// What a refused command means for a person, or the engine's own words.
String executionRefusal(BuildContext context, ExecutionResult r) {
  final s = context.s;
  if (r.notAllowed) return s.gateNotAllowed;
  if (r.conflict) return s.gateConflict;
  if (r.busy) return s.executionBusy;
  return r.error ?? '';
}

/// The decision on one brick, where a person acts: its B-gate when one waits (approve before the
/// build; approve and merge, send back to Al-Banna, or take it out after the review; approve the
/// outcome or send it back for a follow-up after it was merged, at `approve_after`), or a new
/// attempt when it is blocked. One primary action. Only a person decides: the engine refuses
/// anything else (`not_allowed`), and a gate that moved on is read again (`conflict`). At a review
/// the person may say how many minutes it took; otherwise the engine measures them.
class BrickDecisionCard extends StatefulWidget {
  const BrickDecisionCard({super.key, required this.model, required this.brick, required this.runBranch, this.run});
  final ExecutionModel model;
  final BrickRun brick;

  /// The run branch an approval merges into.
  final String runBranch;

  /// The brick's run when it isn't the run on screen (a review queue item of another run).
  final String? run;

  /// Whether [b] needs a person now.
  static bool needed(BrickRun b) =>
      b.awaitingGate != null ||
      ((b.state == 'blocked' || b.state == 'rework') && !b.running && b.sentBack == null && !_coordinatorRetries(b));

  /// A waves brick in rework whose next attempt the coordinator starts by itself.
  static bool _coordinatorRetries(BrickRun b) =>
      b.state == 'rework' && b.wave != null && (b.maxAttempts == null || b.attempt < b.maxAttempts!);

  @override
  State<BrickDecisionCard> createState() => _BrickDecisionCardState();
}

/// The review minutes a person typed: null when empty, else a whole number (1 to 600 is valid).
int? typedMinutes(String text) => text.trim().isEmpty ? null : int.tryParse(text.trim());

/// Whether [text] is empty or a number of minutes the engine takes (1 to 600).
bool minutesValid(String text) {
  if (text.trim().isEmpty) return true;
  final n = typedMinutes(text);
  return n != null && n >= 1 && n <= 600;
}

class _BrickDecisionCardState extends State<BrickDecisionCard> {
  final _minutes = TextEditingController();

  ExecutionModel get model => widget.model;
  BrickRun get brick => widget.brick;

  @override
  void dispose() {
    _minutes.dispose();
    super.dispose();
  }

  int? get _typed => typedMinutes(_minutes.text);

  Future<void> _approve() async {
    final g = brick.awaitingGate!;
    await model.decide(brick.brick, g.gate, 'approve', minutes: _typed, run: widget.run);
  }

  Future<void> _sendBack(BuildContext context) async {
    final s = context.s;
    final g = brick.awaitingGate;
    final note = await askEnvReason(
      context,
      title: s.sendBackTitle(brick.brick),
      label: s.sendBackNoteHint,
      confirm: g?.afterMerge ?? false ? s.sendBackFollowUp : s.sendBackToBanna,
    );
    if (note == null || note.trim().isEmpty) return;
    g != null && (g.gate == 'review' || g.afterMerge)
        ? await model.decide(brick.brick, g.gate, 'send_back', comment: note, minutes: _typed, run: widget.run)
        : await model.sendBack(brick.brick, note);
  }

  Future<void> _skip(BuildContext context) async {
    final s = context.s;
    final reason = await askEnvReason(
      context,
      title: s.skipTitle(brick.brick),
      label: s.skipReasonHint,
      confirm: s.skipBrick,
    );
    if (reason == null || reason.trim().isEmpty) return;
    final g = brick.awaitingGate;
    g != null && g.gate == 'approve_before'
        ? await model.decide(brick.brick, 'approve_before', 'cancel', comment: reason, run: widget.run)
        : await model.skip(brick.brick, reason);
  }

  Future<void> _retry() async => model.retry(brick.brick);

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final g = brick.awaitingGate;
    final busy = model.busyWith(brick.brick);
    final result = model.results[brick.brick];
    final next = brick.attempt + 1;
    final title = g != null ? s.brickGateTitle(g.gate) : s.whyInState(brick.state);
    final minutesOk = minutesValid(_minutes.text);
    final canDecide = !busy && minutesOk;
    final Widget primary;
    final List<Widget> others;
    if (g?.gate == 'approve_before') {
      primary = FilledButton.icon(
        key: const ValueKey('gate-approve'),
        onPressed: busy ? null : _approve,
        icon: NasaqIcon('play', size: 14, color: busy ? t.textSubtle : context.colors.onPrimary),
        label: Text(s.approveAndBuild),
      );
      others = [
        TextButton(
          key: const ValueKey('gate-skip'),
          onPressed: busy ? null : () => _skip(context),
          child: Text(s.skipBrick),
        ),
      ];
    } else if (g != null && g.afterMerge) {
      // Already in the run branch: approving ends the brick; cancelling isn't possible any more.
      primary = FilledButton.icon(
        key: const ValueKey('gate-approve'),
        onPressed: canDecide ? _approve : null,
        icon: NasaqIcon('check', size: 14, color: canDecide ? context.colors.onPrimary : t.textSubtle),
        label: Text(s.approveOutcome),
      );
      others = [
        OutlinedButton(
          key: const ValueKey('gate-send-back'),
          onPressed: canDecide ? () => _sendBack(context) : null,
          child: Text(s.sendBackFollowUp),
        ),
      ];
    } else if (g != null) {
      primary = FilledButton.icon(
        key: const ValueKey('gate-approve'),
        onPressed: canDecide ? _approve : null,
        icon: NasaqIcon('branch', size: 14, color: canDecide ? context.colors.onPrimary : t.textSubtle),
        label: Text(s.approveAndMerge(widget.runBranch)),
      );
      others = [
        OutlinedButton(
          key: const ValueKey('gate-send-back'),
          onPressed: canDecide ? () => _sendBack(context) : null,
          child: Text(s.sendBackToBanna),
        ),
        TextButton(
          key: const ValueKey('gate-skip'),
          onPressed: busy ? null : () => _skip(context),
          child: Text(s.skipBrick),
        ),
      ];
    } else {
      primary = FilledButton.icon(
        key: const ValueKey('brick-retry'),
        onPressed: busy ? null : _retry,
        icon: NasaqIcon('play', size: 14, color: busy ? t.textSubtle : context.colors.onPrimary),
        label: Text(s.startAttempt(next)),
      );
      others = [
        OutlinedButton(
          key: const ValueKey('brick-send-back'),
          onPressed: busy ? null : () => _sendBack(context),
          child: Text(s.sendBackToBanna),
        ),
        TextButton(
          key: const ValueKey('gate-skip'),
          onPressed: busy ? null : () => _skip(context),
          child: Text(s.skipBrick),
        ),
      ];
    }
    final reason = g == null ? brick.reason : (g.reason ?? (g.raisedForSameModel ? null : brick.reason));
    final merge = brick.merge;
    return PlanCard(
      key: const ValueKey('decision-card'),
      tone: t.warning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon(g == null ? 'warning' : 'user', size: 16, color: t.warning),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(title, style: context.text.titleSmall)),
              if (g != null) BrickGateChip(g),
            ],
          ),
          if (g != null && g.raisedForSameModel) ...[const SizedBox(height: NasaqSpace.s2), const SameModelNote()],
          if (g != null && g.afterMerge) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(
              s.approveAfterLead(widget.runBranch, merge == null ? '' : shortSha(merge)),
              key: const ValueKey('approve-after-lead'),
              textAlign: startAlign(context),
              style: context.text.bodySmall,
            ),
          ],
          if (reason != null && reason.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(
              reason,
              key: const ValueKey('decision-reason'),
              textDirection: directionOf(reason, Directionality.of(context)),
              textAlign: startAlign(context),
              style: context.text.bodySmall,
            ),
          ],
          if (g == null && brick.outcome != null) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(s.attemptOutcome(brick.outcome!), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ],
          if (g?.gate == 'review' || g == null) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(s.sendBackLead, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ],
          if (g != null && g.afterMerge) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(s.approveAfterSendBackLead, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ],
          if (g != null && (g.gate == 'review' || g.afterMerge)) ...[
            const SizedBox(height: NasaqSpace.s3),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: SizedBox(
                width: 320,
                child: TextField(
                  key: const ValueKey('review-minutes'),
                  controller: _minutes,
                  keyboardType: TextInputType.number,
                  onChanged: (_) => setState(() {}),
                  decoration: InputDecoration(
                    labelText: s.reviewMinutesField,
                    helperText: s.reviewMinutesHint,
                    helperMaxLines: 2,
                    errorText: minutesOk ? null : s.minutesRange,
                    isDense: true,
                  ),
                ),
              ),
            ),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Wrap(spacing: NasaqSpace.s2, runSpacing: NasaqSpace.s2, children: [primary, ...others]),
          if (result != null && !result.ok) ...[
            const SizedBox(height: NasaqSpace.s2),
            KeyedSubtree(
              key: ValueKey('decision-error-${result.code ?? 'failed'}'),
              child: InlineNote(executionRefusal(context, result)),
            ),
          ],
        ],
      ),
    );
  }
}

/// How a decided gate's review minutes came about, `7 min (measured) · estimate 5 min`.
String gateReviewText(BuildContext context, {int? minutes, String source = '', int? estimate}) {
  final s = context.s;
  return [
    if (minutes != null) s.reviewTook(minutes, s.minutesSource(source)),
    if (estimate != null) s.estimateMinutes(estimate),
  ].join(' · ');
}

/// The gates a person decided on a brick, each with who decided, how, and the minutes it took.
class GateHistory extends StatelessWidget {
  const GateHistory({super.key, required this.model, required this.brick});
  final ExecutionModel model;
  final BrickRun brick;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final rows = <Widget>[];
    for (final g in brick.gates) {
      final review = model.gateReviewOf(brick.brick, g.gate);
      for (final (i, d) in g.decisions.indexed) {
        final last = i == g.decisions.length - 1;
        final minutes = d.minutes ?? (last ? review?.minutes : null);
        final detail = gateReviewText(
          context,
          minutes: minutes,
          source: last ? (review?.source ?? '') : '',
          estimate: last ? review?.estimateMin : null,
        );
        rows.add(
          Padding(
            key: ValueKey('gate-history-${g.gate}-$i'),
            padding: const EdgeInsets.only(top: 2),
            child: Text(
              [
                s.humanGate(g.gate),
                s.gateDecision(d.decision),
                if (d.by.isNotEmpty) d.by,
                if (detail.isNotEmpty) detail,
              ].join(' · '),
              style: context.text.labelSmall?.copyWith(color: t.textMuted),
            ),
          ),
        );
      }
    }
    if (rows.isEmpty) return const SizedBox.shrink();
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: rows);
  }
}

/// The builder's request to run a command or write a file, at autonomy 2: allow it once, for the
/// rest of the brick, or deny it.
class BuildApprovalCard extends StatelessWidget {
  const BuildApprovalCard({super.key, required this.model, required this.brick, required this.step});
  final ExecutionModel model;
  final String brick;
  final BuildStep step;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final busy = model.busyWith(brick);
    return PlanCard(
      key: ValueKey('approval-${step.id}'),
      tone: t.warning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('help', size: 16, color: t.warning),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.askFirstTitle, style: context.text.titleSmall)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Container(
            padding: const EdgeInsets.all(NasaqSpace.s3),
            decoration: BoxDecoration(color: t.sunken, borderRadius: BorderRadius.circular(NasaqRadius.md)),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                MonoText(step.tool, size: 12, color: t.textMuted),
                MonoText(step.subject),
              ],
            ),
          ),
          if (step.reason.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(step.reason, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              FilledButton(
                key: const ValueKey('allow-once'),
                onPressed: busy ? null : () => model.answerStep(brick, step.id, ApprovalDecision.once),
                child: Text(s.allowOnce),
              ),
              OutlinedButton(
                key: const ValueKey('allow-always'),
                onPressed: busy ? null : () => model.answerStep(brick, step.id, ApprovalDecision.always),
                child: Text(s.allowAlways),
              ),
              TextButton(
                key: const ValueKey('deny-step'),
                onPressed: busy ? null : () => model.answerStep(brick, step.id, ApprovalDecision.deny),
                child: Text(s.denyStep),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// The bricks waiting for a person, oldest first: a click opens the brick.
class ReviewQueueList extends StatelessWidget {
  const ReviewQueueList({super.key, required this.items, required this.selected, required this.onSelect});
  final List<ReviewQueueItem> items;
  final String? selected;
  final ValueChanged<String> onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    if (items.isEmpty) {
      return Text(
        s.reviewQueueEmpty,
        key: const ValueKey('queue-empty'),
        style: context.text.bodySmall?.copyWith(color: t.textMuted),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final i in items)
          BrickListRow(
            key: ValueKey('queue-${i.brick}'),
            code: i.brick,
            title: i.title,
            selected: selected == i.brick,
            onTap: () => onSelect(i.brick),
            badges: [
              BrickGateChip(BrickGate(gate: i.gate, status: 'awaiting', source: i.sameModel ? 'same_model' : 'plan')),
              if (i.risk.isNotEmpty && i.risk != 'low') PlanRiskChip(i.risk),
              if (i.fitsToday == false)
                TagChip(s.notFitsToday, key: ValueKey('queue-over-${i.brick}'), bg: t.warningSoft, fg: t.warning),
            ],
            detail: [
              if (i.waitingFrom > 0) s.waitingSince(agoUnix(context, i.waitingFrom)),
              if (i.minutes != null) s.reviewMinutes(i.minutes!),
              if (i.merge != null) s.mergedAs(shortSha(i.merge)),
            ].join(' · '),
          ),
      ],
    );
  }
}

/// A brick as a row in a list: its code (Mono), title, badges and a line of detail.
class BrickListRow extends StatelessWidget {
  const BrickListRow({
    super.key,
    required this.code,
    this.title = '',
    this.selected = false,
    required this.onTap,
    this.badges = const [],
    this.detail = '',
  });
  final String code, title;
  final bool selected;
  final VoidCallback onTap;
  final List<Widget> badges;
  final String detail;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Padding(
      padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
      child: Material(
        color: selected ? t.primarySoft : t.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          side: BorderSide(color: selected ? context.colors.primary : t.border),
        ),
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          child: Padding(
            padding: const EdgeInsets.all(NasaqSpace.s2),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    MonoText(code, size: 12, weight: FontWeight.w500),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      child: Text(
                        title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        textDirection: directionOf(title, Directionality.of(context)),
                        textAlign: startAlign(context),
                        style: context.text.bodySmall?.copyWith(color: selected ? t.onPrimarySoft : t.text),
                      ),
                    ),
                  ],
                ),
                if (badges.isNotEmpty) ...[
                  const SizedBox(height: 3),
                  Wrap(spacing: NasaqSpace.s1, runSpacing: 2, children: badges),
                ],
                if (detail.isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: Text(detail, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
