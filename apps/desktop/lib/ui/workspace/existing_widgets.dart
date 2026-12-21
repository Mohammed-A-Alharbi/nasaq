import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/existing_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'assign_widgets.dart' show AssignDiffView;
import 'capabilities_view.dart' show TagChip;
import 'env_widgets.dart' show ToneBox;
import 'intake_widgets.dart' show InlineNote;
import 'plan_widgets.dart';

/// Aligns text to the start of the layout, whatever the text's own direction: an English title
/// in an Arabic view sits on the right.
TextAlign startAlign(BuildContext context) =>
    Directionality.of(context) == TextDirection.rtl ? TextAlign.right : TextAlign.left;

/// A small heading inside a card.
class SubHeading extends StatelessWidget {
  const SubHeading(this.text, {super.key, this.trailing});
  final String text;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: NasaqSpace.s3, bottom: NasaqSpace.s1),
    child: Row(
      children: [
        Expanded(child: Text(text, style: context.text.labelMedium)),
        ?trailing,
      ],
    ),
  );
}

/// A line of text that may be Arabic, English or mixed, as a bullet.
class BulletLine extends StatelessWidget {
  const BulletLine(this.text, {super.key, this.color});
  final String text;
  final Color? color;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
    child: Text(
      '• $text',
      textDirection: directionOf(text, Directionality.of(context)),
      textAlign: startAlign(context),
      style: context.text.bodySmall?.copyWith(color: color ?? context.tokens.text),
    ),
  );
}

/// A request's change type (`hotfix`, `addition`, `new_feature`…).
class ChangeTypeChip extends StatelessWidget {
  const ChangeTypeChip(this.type, {super.key});
  final String type;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg) = switch (type) {
      'hotfix' => (t.dangerSoft, t.danger),
      'new_feature' || 'new_project' => (t.infoSoft, t.info),
      'foundation_change' || 'scope_change' => (t.warningSoft, t.warning),
      _ => (t.raised, t.text),
    };
    return TagChip(context.s.changeType(type), key: ValueKey('change-type-$type'), bg: bg, fg: fg);
  }
}

/// The lane a request takes: `fast` (gates by policy) or `normal`.
class LaneChip extends StatelessWidget {
  const LaneChip(this.lane, {super.key});
  final String lane;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final fast = lane == 'fast';
    return TagChip(
      context.s.laneLabel(lane),
      key: ValueKey('lane-$lane'),
      bg: fast ? t.successSoft : t.raised,
      fg: fast ? t.success : t.textMuted,
    );
  }
}

/// How intake classified a request on an existing project: the type, the lane and why, who decided
/// the type, and the plan nodes its words match.
class ClassificationDetail extends StatelessWidget {
  const ClassificationDetail(this.c, {super.key, this.onOpenNode});
  final TaskClassification c;

  /// Opens a matched node in the Plan view.
  final ValueChanged<String>? onOpenNode;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final muted = context.text.bodySmall?.copyWith(color: t.textMuted);
    return Column(
      key: const ValueKey('classification-detail'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          runSpacing: NasaqSpace.s1,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            if (c.type.isNotEmpty) ...[Text(s.changeTypeTitle, style: muted), ChangeTypeChip(c.type)],
            if (c.lane != null) ...[
              const SizedBox(width: NasaqSpace.s2),
              Text(s.laneTitle, style: muted),
              LaneChip(c.lane!),
            ],
            if (c.decidedBy != null) ...[
              const SizedBox(width: NasaqSpace.s2),
              Text(s.decidedBy, style: muted),
              if (c.byModel)
                MonoText(c.decidedBy!.substring(6), size: 12, color: t.textMuted)
              else
                Text(s.decidedByRules, key: const ValueKey('decided-by-rules'), style: muted),
            ],
          ],
        ),
        if (c.laneWhy.isNotEmpty) ...[
          SubHeading(c.fastLane ? s.laneWhyFast : s.laneWhyNormal),
          for (final w in c.laneWhy) BulletLine(w, color: t.textMuted),
        ],
        if (c.matches.isNotEmpty) ...[
          SubHeading(s.matchesTitle),
          for (final m in c.matches)
            InkWell(
              key: ValueKey('match-${m.code}'),
              borderRadius: BorderRadius.circular(NasaqRadius.md),
              onTap: onOpenNode == null ? null : () => onOpenNode!(m.code),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 2, horizontal: NasaqSpace.s1),
                child: Row(
                  children: [
                    MonoText(m.code, size: 12, weight: FontWeight.w500),
                    const SizedBox(width: NasaqSpace.s2),
                    if (m.type.isNotEmpty) ...[PlanTypeChip(m.type), const SizedBox(width: NasaqSpace.s2)],
                    Expanded(
                      child: Text(
                        m.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        textDirection: directionOf(m.title, Directionality.of(context)),
                        textAlign: startAlign(context),
                        style: context.text.bodySmall,
                      ),
                    ),
                    if (m.score != null) Text(s.matchScore(m.score!), style: muted),
                  ],
                ),
              ),
            ),
        ],
      ],
    );
  }
}

/// What a request touches: plan nodes by level with why, files and contracts (Mono), and the
/// conflicts with bricks in flight.
class ImpactView extends StatelessWidget {
  const ImpactView({super.key, required this.impact, this.onOpenNode});
  final ImpactAnalysis impact;
  final ValueChanged<String>? onOpenNode;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final i = impact;
    if (i.isEmpty) return Text(s.impactEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    Widget node(ImpactNode n, String type) => InkWell(
      key: ValueKey('impact-node-${n.code}'),
      borderRadius: BorderRadius.circular(NasaqRadius.md),
      onTap: onOpenNode == null ? null : () => onOpenNode!(n.code),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 3, horizontal: NasaqSpace.s1),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(width: 72, child: MonoText(n.code, size: 12, weight: FontWeight.w500)),
            PlanTypeChip(type),
            const SizedBox(width: NasaqSpace.s2),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Flexible(
                        child: Text(
                          n.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          textDirection: directionOf(n.title, Directionality.of(context)),
                          textAlign: startAlign(context),
                          style: context.text.bodySmall?.copyWith(color: t.text),
                        ),
                      ),
                      if (n.status != null) ...[const SizedBox(width: NasaqSpace.s2), NodeStatusChip(n.status!)],
                    ],
                  ),
                  if (n.why.isNotEmpty)
                    Text(
                      n.why,
                      textDirection: directionOf(n.why, Directionality.of(context)),
                      textAlign: startAlign(context),
                      style: context.text.labelSmall?.copyWith(color: t.textMuted),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
    return Column(
      key: const ValueKey('impact-view'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s4,
          runSpacing: NasaqSpace.s1,
          children: [
            Text(s.impactCounts(i.nodes.length, i.files.length, i.contracts.length), style: context.text.labelMedium),
            if (i.baseRev != null && i.rev != null)
              Text(s.deltaOf(i.baseRev!, i.rev!), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
        ),
        if (i.nodes.isNotEmpty) ...[
          SubHeading(s.impactNodes),
          for (final n in i.pillars) node(n, 'pillar'),
          for (final n in i.features) node(n, 'feature'),
          for (final n in i.stories) node(n, 'story'),
          for (final n in i.bricks) node(n, 'brick'),
        ],
        if (i.files.isNotEmpty) ...[SubHeading(s.impactFiles), PathList(i.files, keyPrefix: 'impact-file')],
        if (i.contracts.isNotEmpty) ...[
          SubHeading(s.impactContracts),
          PathList(i.contracts, keyPrefix: 'impact-contract'),
        ],
        if (i.conflicts.isNotEmpty) ...[SubHeading(s.conflictsTitle(i.conflicts.length)), ConflictList(i.conflicts)],
      ],
    );
  }
}

/// Paths, ids or commands in Mono, left to right, one per line.
class PathList extends StatelessWidget {
  const PathList(this.items, {super.key, this.keyPrefix = 'path', this.color});
  final List<String> items;
  final String keyPrefix;
  final Color? color;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      for (final p in items)
        Padding(
          key: ValueKey('$keyPrefix-$p'),
          padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
          child: MonoText(p, size: 12, color: color),
        ),
    ],
  );
}

/// Conflicts between new or changed bricks and bricks in flight, with how each is resolved.
class ConflictList extends StatelessWidget {
  const ConflictList(this.conflicts, {super.key});
  final List<ImpactConflict> conflicts;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final c in conflicts)
          Container(
            key: ValueKey('conflict-${c.brick}-${c.inFlight}'),
            margin: const EdgeInsets.only(top: NasaqSpace.s1),
            padding: const EdgeInsets.all(NasaqSpace.s2),
            decoration: BoxDecoration(
              color: c.open ? t.warningSoft : t.sunken,
              borderRadius: BorderRadius.circular(NasaqRadius.md),
              border: Border.all(color: c.open ? t.warning : t.border),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Wrap(
                  spacing: NasaqSpace.s2,
                  runSpacing: NasaqSpace.s1,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    MonoText(c.brick, size: 12, weight: FontWeight.w500),
                    Text(s.overlapsInFlight, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                    MonoText(c.inFlight, size: 12, weight: FontWeight.w500),
                    if (c.status.isNotEmpty) NodeStatusChip(c.status),
                    TagChip(
                      s.conflictResolution(c.resolution, c.applied, c.inFlight),
                      key: ValueKey('resolution-${c.brick}'),
                      bg: c.open ? t.bg : t.successSoft,
                      fg: c.open ? t.warning : t.success,
                    ),
                  ],
                ),
                if (c.overlap.isNotEmpty) ...[
                  const SizedBox(height: 2),
                  Row(
                    children: [
                      Text(s.overlapOn, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                      const SizedBox(width: NasaqSpace.s1),
                      Flexible(child: MonoText(c.overlap.join(', '), size: 12, color: t.textMuted)),
                    ],
                  ),
                ],
              ],
            ),
          ),
      ],
    );
  }
}

/// Whether policy may approve this gate on the fast lane, and each check.
class FastLaneNote extends StatelessWidget {
  const FastLaneNote(this.check, {super.key});
  final FastLaneCheck check;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return ToneBox(
      key: ValueKey('fast-lane-${check.eligible}'),
      bg: check.eligible ? t.successSoft : t.sunken,
      fg: check.eligible ? t.success : t.textMuted,
      title: check.eligible ? s.fastLaneEligible : s.fastLaneNotEligible,
      children: [for (final w in check.why) BulletLine(w, color: t.text)],
    );
  }
}

/// G1 on a delta revision: the tree diff from the live revision, what the request touches, the
/// conflicts that wait for you, and the fast lane's verdict.
class PlanDeltaSection extends StatelessWidget {
  const PlanDeltaSection({super.key, required this.delta, this.plan, this.onSelect});
  final PlanGateDelta delta;
  final MimarPlan? plan;
  final ValueChanged<String>? onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final d = delta;
    return Column(
      key: const ValueKey('g1-delta'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SubHeading(d.from == null ? s.deltaTitle : s.deltaFrom(d.from!)),
        PlanDiffView(diff: d.diff, plan: plan, onTapNode: onSelect),
        if (d.conflicts.isNotEmpty) ...[SubHeading(s.openConflicts(d.conflicts.length)), ConflictList(d.conflicts)],
        if (d.impact != null && !d.impact!.isEmpty) ...[
          SubHeading(s.impactTitle),
          Text(
            s.impactCounts(d.impact!.nodes.length, d.impact!.files.length, d.impact!.contracts.length),
            style: context.text.bodySmall,
          ),
          if (d.impact!.files.isNotEmpty) PathList(d.impact!.files, keyPrefix: 'g1-file'),
        ],
        if (d.fastLane != null) ...[const SizedBox(height: NasaqSpace.s3), FastLaneNote(d.fastLane!)],
      ],
    );
  }
}

/// G2 on a delta assignment: the added cost, the bricks assigned again, what is newly required,
/// and the fast lane's verdict.
class AssignDeltaSection extends StatelessWidget {
  const AssignDeltaSection({super.key, required this.delta, this.diff});
  final AssignGateDelta delta;

  /// The full diff from the last approved revision, when read.
  final AssignDiff? diff;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final d = delta;
    final b = d.bricks;
    Widget codes(String label, List<String> items) => items.isEmpty
        ? const SizedBox.shrink()
        : Padding(
            padding: const EdgeInsets.only(top: 2),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(
                  width: 110,
                  child: Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                ),
                Flexible(child: MonoText(items.join(', '), size: 12)),
              ],
            ),
          );
    return Column(
      key: const ValueKey('g2-delta'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SubHeading(d.from == null ? s.deltaTitle : s.assignDeltaFrom(d.from!)),
        Wrap(
          spacing: NasaqSpace.s5,
          runSpacing: NasaqSpace.s1,
          children: [
            if (d.addedUsd != null)
              Text(
                s.addedCost(d.addedUsd!),
                key: const ValueKey('g2-added-cost'),
                style: context.text.labelMedium?.copyWith(color: d.addedUsd! > 0 ? t.warning : t.text),
              ),
            if (d.estimatedUsd != null) Text(s.estimatedNow(d.estimatedUsd!), style: context.text.bodySmall),
            Text(s.keptBricks(b.kept), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
        ),
        codes(s.deltaNew, b.added),
        codes(s.deltaChanged, b.changed),
        codes(s.deltaReassigned, b.reassigned),
        SubHeading(s.newRequirements),
        if (d.nothingNew)
          Text(s.nothingNewRequired, style: context.text.bodySmall?.copyWith(color: t.textMuted))
        else
          for (final e in d.newRequirements.entries) codes(s.requirementKind(e.key), e.value),
        if (diff != null && !diff!.isEmpty) ...[SubHeading(s.fullDiff), AssignDiffView(diff: diff!)],
        if (d.fastLane != null) ...[const SizedBox(height: NasaqSpace.s3), FastLaneNote(d.fastLane!)],
      ],
    );
  }
}

/// An environment plan as §9.5 lines: drift fixes (`~`) first, then what is new (`+`), then what
/// stays (`=`). Signs and step ids in Mono.
class EnvDiffLines extends StatelessWidget {
  const EnvDiffLines(this.lines, {super.key});
  final List<EnvDiffLine> lines;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Column(
      key: const ValueKey('env-diff'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final l in lines)
          Padding(
            key: ValueKey('env-diff-${l.step ?? l.text}'),
            padding: const EdgeInsets.only(top: 2),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Container(
                  width: 22,
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: switch (l.sign) {
                      '~' => t.warningSoft,
                      '+' => t.successSoft,
                      _ => t.raised,
                    },
                    borderRadius: BorderRadius.circular(NasaqRadius.xs),
                  ),
                  child: Text(
                    l.sign,
                    style: context.mono(
                      size: 12,
                      weight: FontWeight.w500,
                      color: switch (l.sign) {
                        '~' => t.warning,
                        '+' => t.success,
                        _ => t.textMuted,
                      },
                    ),
                  ),
                ),
                const SizedBox(width: NasaqSpace.s2),
                Flexible(child: MonoText(l.text, size: 12, color: l.sign == '=' ? t.textMuted : t.text)),
              ],
            ),
          ),
      ],
    );
  }
}

/// Milliseconds as `6.2 s` or `1 m 4 s`.
String durationText(BuildContext context, int ms) {
  final s = context.s;
  if (ms < 60000) return s.seconds((ms / 1000).toStringAsFixed(1));
  final m = ms ~/ 60000;
  return s.minutesSeconds(m, (ms % 60000) ~/ 1000);
}

/// *Run to ready* for a request: each stage of the flow as it runs (progress from the stage's own
/// messages), its time, time in model calls and cost, its gate (approved by policy or waiting), and
/// where it stopped.
class FlowCard extends StatelessWidget {
  const FlowCard({super.key, required this.session, required this.flow, this.onOpenGate});
  final WorkspaceSession session;
  final FlowProgress flow;

  /// Opens the view of a gate that waits (`G1`, `G2`, `G3`).
  final ValueChanged<String>? onOpenGate;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final f = flow;
    final result = f.result;
    final done = {for (final st in f.steps) st.stage: st};
    final stages = [
      for (final st in flowStages)
        if (done.containsKey(st) || st != 'istilam') st,
    ];
    final stoppedAt = result?.waiting?.stage ?? (result != null && !result.ready ? f.steps.lastOrNull?.stage : null);
    final runningStage = f.running ? stages.where((st) => !done.containsKey(st)).firstOrNull : null;
    final muted = context.text.bodySmall?.copyWith(color: t.textMuted);

    Widget row(String stage) {
      final st = done[stage];
      final run = session.stageRuns[stage];
      final live = stage == runningStage && run != null && run.status == StageStatus.running;
      final gate = st?.gate;
      final waits = gate != null && !gate.approved;
      final skipped = st == null && !f.running && stage != runningStage;
      final Widget icon = st != null
          ? (waits
                ? NasaqIcon('pause', size: 16, color: t.warning)
                : st.outcome == 'done'
                ? NasaqIcon('check', size: 16, color: t.success)
                : NasaqIcon('error', size: 16, color: t.danger))
          : stage == runningStage
          ? const NasaqMark(size: 16, loading: true)
          : NasaqIcon('minus', size: 16, color: t.textSubtle);
      return Padding(
        key: ValueKey('flow-stage-$stage'),
        padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s1),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(width: 20, child: icon),
            const SizedBox(width: NasaqSpace.s2),
            SizedBox(
              width: 120,
              child: Text(
                s.flowStage(stage),
                style: context.text.labelMedium?.copyWith(color: skipped ? t.textSubtle : t.text),
              ),
            ),
            Expanded(
              child: Wrap(
                spacing: NasaqSpace.s3,
                runSpacing: 2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (st != null) ...[
                    Text(durationText(context, st.ms), key: ValueKey('flow-ms-$stage'), style: muted),
                    if (st.modelMs > 0) Text(s.inModels(durationText(context, st.modelMs)), style: muted),
                    if (st.costUsd != null) Text(s.usdPrecise(st.costUsd!), style: muted),
                    if (gate != null) GateStatusChip(gate.status, auto: gate.auto, gate: gate.id),
                  ] else if (live)
                    Text(
                      run.message.isEmpty ? s.flowRunning : run.message,
                      style: muted,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    )
                  else if (stage == runningStage)
                    Text(s.flowRunning, style: muted)
                  else if (skipped)
                    Text(s.flowNotReached, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
                ],
              ),
            ),
          ],
        ),
      );
    }

    final waiting = result?.waiting;
    return Container(
      key: ValueKey('flow-${f.request}'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(
          color: result == null
              ? t.border
              : result.ready
              ? t.success
              : t.warning,
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.flowTitle, style: context.text.labelLarge),
              if (f.run != null) MonoText(f.run!, size: 12, color: t.textMuted),
              if (result != null && result.lane.isNotEmpty) LaneChip(result.lane),
              if (result != null)
                TagChip(
                  s.flowOutcome(result.outcome),
                  key: ValueKey('flow-outcome-${result.outcome}'),
                  bg: result.ready ? t.successSoft : t.warningSoft,
                  fg: result.ready ? t.success : t.warning,
                ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          for (final st in stages) row(st),
          if (result != null) ...[
            const Divider(height: NasaqSpace.s5),
            Text(
              s.flowTotals(
                durationText(context, result.ms),
                durationText(context, result.modelMs),
                result.costUsd ?? 0,
              ),
              key: const ValueKey('flow-totals'),
              style: context.text.bodySmall,
            ),
            if (result.ready && result.allAuto) ...[
              const SizedBox(height: NasaqSpace.s1),
              Text(s.flowAllByPolicy, style: context.text.bodySmall?.copyWith(color: t.success)),
            ],
          ],
          if (waiting != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            ToneBox(
              key: const ValueKey('flow-waiting'),
              bg: t.warningSoft,
              fg: t.warning,
              title: waiting.gate != null
                  ? s.flowStoppedAtGate(waiting.gate!, s.flowStage(waiting.stage))
                  : s.flowStoppedAt(s.flowStage(stoppedAt ?? waiting.stage)),
              children: [
                if (waiting.why.isNotEmpty) BulletLine(waiting.why),
                for (final q in waiting.questions) BulletLine(q),
                if (waiting.gate != null && onOpenGate != null) ...[
                  const SizedBox(height: NasaqSpace.s2),
                  Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: OutlinedButton(
                      key: const ValueKey('flow-open-gate'),
                      onPressed: () => onOpenGate!(waiting.gate!),
                      child: Text(s.reviewGate(waiting.gate!)),
                    ),
                  ),
                ],
              ],
            ),
          ],
          if (result?.error != null || f.error != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(result?.error ?? f.error!, key: const ValueKey('flow-error')),
          ],
        ],
      ),
    );
  }
}
