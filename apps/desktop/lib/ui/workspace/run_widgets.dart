import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/execution_model.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart' show BulletLine, SubHeading, startAlign;
import 'inspector.dart' show TerminalOutput;
import 'intake_widgets.dart' show InlineNote;
import 'plan_view.dart' show PlanCard;
import 'run_delivery.dart' show percentOf;
import 'run_hardening.dart';

/// Dollars as the app shows them, `$0.032`; a dash when unknown.
String money(BuildContext context, double? usd) => usd == null ? '–' : context.s.usdPrecise(usd);

/// A run's status as a chip, with an icon as well as a colour.
class RunStatusChip extends StatelessWidget {
  const RunStatusChip(this.status, {super.key});
  final String status;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg, icon) = switch (status) {
      'done' => (t.successSoft, t.success, 'check'),
      'waiting' => (t.warningSoft, t.warning, 'help'),
      'next_day' => (t.warningSoft, t.warning, 'clock'),
      'blocked' || 'stopped' || 'paused' => (t.warningSoft, t.warning, 'pause'),
      'failed' => (t.dangerSoft, t.danger, 'error'),
      _ => (t.infoSoft, t.info, 'runs'),
    };
    return Container(
      key: ValueKey('run-status-$status'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(icon, size: 11, color: fg),
          const SizedBox(width: 3),
          Flexible(
            child: Text(
              context.s.runStatus(status),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: context.text.labelSmall?.copyWith(color: fg),
            ),
          ),
        ],
      ),
    );
  }
}

/// A B-gate as a chip: its kind, its status, and where it came from.
class BrickGateChip extends StatelessWidget {
  const BrickGateChip(this.gate, {super.key});
  final BrickGate gate;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final (bg, fg, icon) = switch (gate.status) {
      'awaiting' => (t.warningSoft, t.warning, 'help'),
      'approved' => (t.successSoft, t.success, 'check'),
      'sent_back' => (t.warningSoft, t.warning, 'arrow-right'),
      'cancelled' => (t.dangerSoft, t.danger, 'close'),
      _ => (t.raised, t.textMuted, 'clock'),
    };
    return Container(
      key: ValueKey('brick-gate-${gate.gate}-${gate.status}'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(icon, size: 11, color: fg),
          const SizedBox(width: 3),
          Flexible(
            child: Text(
              '${s.humanGate(gate.gate)} · ${s.brickGateStatus(gate.status)} · ${s.gateSource(gate.source)}',
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: context.text.labelSmall?.copyWith(color: fg),
            ),
          ),
        ],
      ),
    );
  }
}

/// The brick's way through its states, the current one marked; rework, blocked and skipped show
/// beside the track, as they leave it.
class BrickStateTrack extends StatelessWidget {
  const BrickStateTrack({super.key, required this.state});
  final String state;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final at = brickRunStates.indexOf(state);
    final off = at < 0;
    Widget step(int i, String st) {
      final current = i == at;
      final passed = at >= 0 && i < at;
      final (bg, fg) = current
          ? (st == 'done' ? (t.successSoft, t.success) : (t.primarySoft, t.onPrimarySoft))
          : passed
          ? (t.raised, t.text)
          : (t.surface, t.textSubtle);
      return Container(
        key: ValueKey('track-$st${current ? '-current' : ''}'),
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 2),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(NasaqRadius.pill),
          border: Border.all(color: current ? fg : t.border),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (passed) ...[NasaqIcon('check', size: 11, color: t.success), const SizedBox(width: 3)],
            Text(s.nodeStatus(st), style: context.text.labelSmall?.copyWith(color: fg)),
          ],
        ),
      );
    }

    return Wrap(
      key: const ValueKey('state-track'),
      spacing: NasaqSpace.s1,
      runSpacing: NasaqSpace.s1,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        for (var i = 0; i < brickRunStates.length; i++) ...[
          step(i, brickRunStates[i]),
          if (i < brickRunStates.length - 1) NasaqIcon('chevron-right', size: 12, color: t.textSubtle),
        ],
        if (off) ...[
          const SizedBox(width: NasaqSpace.s2),
          Container(
            key: ValueKey('track-$state-current'),
            padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 2),
            decoration: BoxDecoration(
              color: state == 'skipped' ? t.raised : t.warningSoft,
              borderRadius: BorderRadius.circular(NasaqRadius.pill),
              border: Border.all(color: state == 'skipped' ? t.border : t.warning),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                NasaqIcon(
                  state == 'skipped' ? 'minus' : 'warning',
                  size: 11,
                  color: state == 'skipped' ? t.textMuted : t.warning,
                ),
                const SizedBox(width: 3),
                Text(
                  s.nodeStatus(state),
                  style: context.text.labelSmall?.copyWith(color: state == 'skipped' ? t.textMuted : t.warning),
                ),
              ],
            ),
          ),
        ],
      ],
    );
  }
}

/// The builder's model next to the reviewer's, with the autonomy, and the note when the review
/// ran on the builder's own model (which raised the gate to a person's review).
class ModelPair extends StatelessWidget {
  const ModelPair({super.key, required this.builder, required this.verifier});
  final BrickBuilder builder;
  final BrickVerifier verifier;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    Widget side(String key, String label, String model, String detail) => Expanded(
      child: Column(
        key: ValueKey(key),
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: 2),
          MonoText(model.isEmpty ? '–' : model, size: 12, maxLines: 1),
          if (detail.isNotEmpty) Text(detail, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
        ],
      ),
    );
    return Column(
      key: const ValueKey('models-row'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            side(
              'builder-model',
              s.builderRole,
              builder.model,
              [
                if (builder.route != null) builder.route!,
                s.autonomyMode(builder.autonomy, builder.mode),
              ].where((e) => e.isNotEmpty).join(' · '),
            ),
            const SizedBox(width: NasaqSpace.s3),
            side('reviewer-model', s.reviewerRole, verifier.model, ''),
          ],
        ),
        if (verifier.sameModel) ...[const SizedBox(height: NasaqSpace.s2), SameModelNote(reason: verifier.reason)],
      ],
    );
  }
}

/// The review ran on the builder's model because only one model is connected: a person reviews it.
class SameModelNote extends StatelessWidget {
  const SameModelNote({super.key, this.reason});
  final String? reason;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Container(
      key: const ValueKey('same-model-note'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: NasaqIcon('users', size: 14, color: t.warning),
          ),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(s.sameModelTitle, style: context.text.labelMedium?.copyWith(color: t.warning)),
                const SizedBox(height: 2),
                Text(s.sameModelLead, style: context.text.bodySmall?.copyWith(color: t.text)),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// One bar of the budget: what was used of a limit.
class _Meter extends StatelessWidget {
  const _Meter({super.key, required this.label, required this.text, required this.fraction});
  final String label, text;
  final double? fraction;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final f = fraction?.clamp(0.0, 1.0);
    final tone = f == null ? t.textMuted : (f >= 0.9 ? t.danger : (f >= 0.7 ? t.warning : t.info));
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: context.text.labelSmall?.copyWith(color: t.textMuted),
              ),
            ),
            const SizedBox(width: NasaqSpace.s2),
            Flexible(
              flex: 2,
              child: Text(
                text,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textAlign: TextAlign.end,
                style: context.text.labelSmall?.copyWith(color: t.text),
              ),
            ),
          ],
        ),
        const SizedBox(height: 3),
        ClipRRect(
          borderRadius: BorderRadius.circular(NasaqRadius.pill),
          child: LinearProgressIndicator(
            value: f ?? 0,
            minHeight: 4,
            backgroundColor: t.raised,
            valueColor: AlwaysStoppedAnimation(tone),
          ),
        ),
      ],
    );
  }
}

/// What the attempt used of its limits: turns, cost and time, from the latest `budget`, else the
/// brick run's own counts.
class BrickBudget extends StatelessWidget {
  const BrickBudget({super.key, required this.brick, this.budget});
  final BrickRun brick;
  final BudgetMessage? budget;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final b = budget;
    final turns = b?.turns ?? brick.used.turns;
    final maxTurns = b?.maxTurns ?? brick.limits.turns;
    final usd = b?.brickUsd ?? brick.used.costUsd;
    final cap = b?.brickCapUsd ?? brick.limits.costUsd;
    final secs = b?.secs ?? brick.used.secs;
    final maxSecs = b?.maxSecs ?? (brick.limits.minutes == null ? null : brick.limits.minutes! * 60);
    double? frac(num? used, num? max) => used == null || max == null || max <= 0 ? null : used / max;
    return Column(
      key: const ValueKey('budget-card'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Meter(
          key: const ValueKey('budget-turns'),
          label: s.turnsLabel,
          text: s.ofMax('$turns', maxTurns?.toString()),
          fraction: frac(turns, maxTurns),
        ),
        const SizedBox(height: NasaqSpace.s2),
        _Meter(
          key: const ValueKey('budget-cost'),
          label: s.costLabelShort,
          text: s.ofMax(money(context, usd), cap == null ? null : money(context, cap)),
          fraction: frac(usd, cap),
        ),
        const SizedBox(height: NasaqSpace.s2),
        _Meter(
          key: const ValueKey('budget-time'),
          label: s.timeLabel,
          text: s.ofMax(s.secsShort(secs), maxSecs == null ? null : s.secsShort(maxSecs)),
          fraction: frac(secs, maxSecs),
        ),
        if (brick.used.inputTokens > 0) ...[
          const SizedBox(height: NasaqSpace.s2),
          Text(
            s.tokensInOut(compactCount(brick.used.inputTokens), compactCount(brick.used.outputTokens)),
            style: context.text.labelSmall?.copyWith(color: t.textSubtle),
          ),
        ],
        if (b?.unpriced ?? false) ...[
          const SizedBox(height: NasaqSpace.s1),
          InlineNote(s.unpricedRunNote, danger: false),
        ],
      ],
    );
  }
}

/// The builder's live steps: its text, tool calls (start, then end), commits, refused writes,
/// retries, limits, the guard's records, compaction and the hand-over. Tool calls show once, at
/// their latest phase.
class BuildStepList extends StatelessWidget {
  const BuildStepList({super.key, required this.steps});
  final List<BuildStep> steps;

  /// The steps with each tool's start replaced by its end.
  static List<BuildStep> folded(List<BuildStep> steps) {
    final out = <BuildStep>[];
    final at = <String, int>{};
    for (final st in steps) {
      if (st.kind == 'tool' && st.id.isNotEmpty && at.containsKey(st.id)) {
        out[at[st.id]!] = st;
        continue;
      }
      if (st.kind == 'tool' && st.id.isNotEmpty) at[st.id] = out.length;
      // An approval's tool end lands on the approval itself.
      if (st.kind == 'approval' && st.id.isNotEmpty) at[st.id] = out.length;
      out.add(st);
    }
    return out;
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final list = folded(steps);
    if (list.isEmpty) {
      return Text(s.buildStepsEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    }
    return Column(
      key: const ValueKey('build-steps'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [for (var i = 0; i < list.length; i++) _StepRow(key: ValueKey('step-$i'), step: list[i])],
    );
  }
}

class _StepRow extends StatelessWidget {
  const _StepRow({super.key, required this.step});
  final BuildStep step;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final st = step;
    final (icon, tone) = switch (st.kind) {
      'tool' when st.phase == 'start' => ('clock', t.textMuted),
      'tool' => (st.ok == false ? 'error' : 'check', st.ok == false ? t.danger : t.success),
      'commit' => ('checkpoint', t.info),
      'approval' => ('help', t.warning),
      'refused' => ('shield', t.danger),
      'guard' => ('shield', guardTone(context, st.guard)),
      'compacted' => ('memory', t.info),
      'approval_decided' => (st.decision == 'deny' ? 'close' : 'check', st.decision == 'deny' ? t.danger : t.success),
      'retry' => ('clock', t.warning),
      'limit' => ('warning', t.danger),
      'report' => ('success', t.success),
      _ => ('agent', t.textMuted),
    };
    final Widget body = switch (st.kind) {
      'text' => Text(
        st.text,
        textDirection: directionOf(st.text, Directionality.of(context)),
        textAlign: startAlign(context),
        style: context.text.bodySmall,
      ),
      'tool' || 'approval' => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          MonoText('${st.tool} ${st.subject}', size: 12, maxLines: 1),
          if (st.output.isNotEmpty) MonoText(st.output, size: 11, color: t.textMuted, maxLines: 2),
        ],
      ),
      'commit' => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(s.committed(st.shortSha), style: context.text.labelMedium?.copyWith(color: t.info)),
          MonoText(st.message, size: 11, color: t.textMuted, maxLines: 1),
        ],
      ),
      'refused' => Text(s.refusedStep(st.subject, st.reason), style: context.text.bodySmall?.copyWith(color: t.danger)),
      'guard' => Column(
        key: ValueKey('guard-step-${st.guard}'),
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(s.guardKind(st.guard), style: context.text.labelMedium?.copyWith(color: guardTone(context, st.guard))),
          if (st.tool.isNotEmpty || st.subject.isNotEmpty)
            MonoText('${st.tool} ${st.subject}'.trim(), size: 12, maxLines: 1),
          if (st.detail.isNotEmpty)
            Text(
              st.detail,
              textDirection: directionOf(st.detail, Directionality.of(context)),
              textAlign: startAlign(context),
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
        ],
      ),
      'compacted' => Column(
        key: const ValueKey('compacted-step'),
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(s.compactedStep, style: context.text.labelMedium?.copyWith(color: t.info)),
          if (st.detail.isNotEmpty)
            Text(
              st.detail,
              textDirection: directionOf(st.detail, Directionality.of(context)),
              textAlign: startAlign(context),
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
        ],
      ),
      'approval_decided' => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(s.approvalDecided(st.decision), style: context.text.bodySmall),
          if (st.tool.isNotEmpty || st.subject.isNotEmpty)
            MonoText('${st.tool} ${st.subject}'.trim(), size: 11, color: t.textMuted, maxLines: 2),
        ],
      ),
      'retry' => Text(s.buildRetryStep(st.attempt, st.waitSecs, st.error), style: context.text.bodySmall),
      'limit' => Text(s.limitReached(st.limit), style: context.text.bodySmall?.copyWith(color: t.danger)),
      'report' => Text(
        st.report?.summary.isNotEmpty ?? false ? '${s.handedOver}: ${st.report!.summary}' : s.handedOver,
        style: context.text.bodySmall?.copyWith(color: t.success),
      ),
      _ => Text(st.kind, style: context.text.bodySmall),
    };
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: NasaqIcon(icon, size: 13, color: tone),
          ),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(child: body),
        ],
      ),
    );
  }
}

/// Check results as rows: what was checked, how it ended, the command (Mono, left to right), the
/// exit code and time, findings with their place, and the output's tail on demand.
class CheckList extends StatelessWidget {
  const CheckList({super.key, required this.layer, required this.checks});

  /// `self` or `1`, for the rows' keys.
  final String layer;
  final List<CheckResult> checks;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [for (final c in checks) CheckRow(key: ValueKey('check-$layer-${c.id}'), check: c)],
  );
}

/// One check result.
class CheckRow extends StatefulWidget {
  const CheckRow({super.key, required this.check});
  final CheckResult check;

  @override
  State<CheckRow> createState() => _CheckRowState();
}

class _CheckRowState extends State<CheckRow> {
  bool _open = false;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = widget.check;
    final (icon, tone) = c.ok
        ? ('check', t.success)
        : c.warned
        ? ('warning', t.warning)
        : ('error', t.danger);
    final kindLabel = c.id.contains(':')
        ? '${s.checkKind(c.kind)} ${c.id.substring(c.id.indexOf(':') + 1)}'
        : s.checkKind(c.kind);
    final meta = [
      if (c.exitCode != null) s.exitCode(c.exitCode!),
      if (c.timedOut) s.timedOut,
      if (c.ms > 0) s.secsShort((c.ms / 1000).round()),
    ].join(' · ');
    return InkWell(
      onTap: c.outputTail.isEmpty ? null : () => setState(() => _open = !_open),
      borderRadius: BorderRadius.circular(NasaqRadius.md),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s1, horizontal: 2),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsets.only(top: 2),
                  child: NasaqIcon(icon, size: 14, color: tone),
                ),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(kindLabel, style: context.text.labelMedium),
                      if (c.text.isNotEmpty)
                        Text(
                          c.text,
                          textDirection: directionOf(c.text, Directionality.of(context)),
                          textAlign: startAlign(context),
                          style: context.text.bodySmall?.copyWith(color: t.textMuted),
                        ),
                      if (c.command != null) MonoText(c.command!, size: 11, color: t.textMuted, maxLines: 1),
                    ],
                  ),
                ),
                const SizedBox(width: NasaqSpace.s2),
                Column(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: [
                    Text(
                      s.checkOutcome(ok: c.ok, warning: c.warned),
                      style: context.text.labelSmall?.copyWith(color: tone),
                    ),
                    if (meta.isNotEmpty) Text(meta, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
                  ],
                ),
              ],
            ),
            for (final f in c.findings)
              Padding(
                padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s6, top: 2),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    MonoText(f.where, size: 11, color: tone),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(child: Text(f.message, style: context.text.bodySmall)),
                  ],
                ),
              ),
            if (_open && c.outputTail.isNotEmpty) ...[
              const SizedBox(height: NasaqSpace.s1),
              TerminalOutput(c.outputTail),
            ],
          ],
        ),
      ),
    );
  }
}

/// The checks of an attempt: the builder's self-check, then layer 1 in a clean checkout.
class ChecksPanel extends StatelessWidget {
  const ChecksPanel({super.key, this.self = const [], this.layer1 = const []});
  final List<CheckResult> self, layer1;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    if (self.isEmpty && layer1.isEmpty) {
      return Text(s.checksPending, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    }
    String summary(List<CheckResult> l) =>
        s.checksSummary(l.where((c) => c.ok).length, l.where((c) => c.failed).length, l.where((c) => c.warned).length);
    return Column(
      key: const ValueKey('checks-panel'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (self.isNotEmpty) ...[
          SubHeading(s.selfCheck, trailing: Text(summary(self), style: context.text.labelSmall)),
          CheckList(layer: 'self', checks: self),
        ],
        if (layer1.isNotEmpty) ...[
          SubHeading(s.cleanCheckout, trailing: Text(summary(layer1), style: context.text.labelSmall)),
          CheckList(layer: '1', checks: layer1),
        ],
      ],
    );
  }
}

/// Layer 2: the reviewer's verdict, per acceptance item, risks, missing tests, a suspected false
/// fix and its reasons; the reviewer's model next to the builder's.
class ReviewPanel extends StatelessWidget {
  const ReviewPanel({super.key, required this.review, this.builderModel = ''});
  final BrickReview review;
  final String builderModel;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = review;
    if (r.skipped != null) {
      return Text(
        s.reviewSkipped(r.skipped!),
        key: const ValueKey('review-skipped'),
        style: context.text.bodySmall?.copyWith(color: t.textMuted),
      );
    }
    final tone = r.passed ? t.success : t.warning;
    return Column(
      key: ValueKey('review-verdict-${r.verdict}'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            NasaqIcon(r.passed ? 'check' : 'warning', size: 14, color: tone),
            const SizedBox(width: NasaqSpace.s2),
            Expanded(
              child: Text(s.reviewVerdict(r.verdict), style: context.text.titleSmall?.copyWith(color: tone)),
            ),
            if (r.costUsd != null) Text(money(context, r.costUsd), style: context.text.labelSmall),
          ],
        ),
        const SizedBox(height: 2),
        Directionality(
          textDirection: Directionality.of(context),
          child: Text(
            s.builtAndReviewed(builderModel.isEmpty ? '–' : builderModel, r.model.isEmpty ? '–' : r.model),
            style: context.mono(color: t.textMuted, size: 11),
          ),
        ),
        if (r.sameModel) ...[const SizedBox(height: NasaqSpace.s2), const SameModelNote()],
        for (final a in r.acceptance)
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s1),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                TagChip(
                  '${s.acceptanceItem(a.item)} · ${s.acceptanceVerdict(a.verdict)}',
                  bg: a.verdict == 'met' ? t.successSoft : t.warningSoft,
                  fg: a.verdict == 'met' ? t.success : t.warning,
                ),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(child: MonoText(a.evidence, size: 11, color: t.textMuted)),
              ],
            ),
          ),
        if (r.falseFix) ...[
          const SizedBox(height: NasaqSpace.s2),
          InlineNote('${s.falseFixSuspected}${r.falseFixWhy.isEmpty ? '' : ': ${r.falseFixWhy}'}'),
        ],
        if (r.missingTests.isNotEmpty) ...[SubHeading(s.missingTests), for (final m in r.missingTests) BulletLine(m)],
        if (r.risks.isNotEmpty) ...[SubHeading(s.reviewRisks), for (final m in r.risks) BulletLine(m)],
        if (r.reasons.isNotEmpty) ...[SubHeading(s.why), for (final m in r.reasons) BulletLine(m, color: t.textMuted)],
      ],
    );
  }
}

/// The evidence pack: the diff by file, the commits, the patch on demand, the builder's report,
/// the cost split between builder and reviewer with the cache, the timings, the tier it ran in,
/// the guard's records and the attempts. Paths, shas and the
/// patch are Mono and left to right.
class EvidencePanel extends StatelessWidget {
  const EvidencePanel({super.key, required this.message, this.onShowPatch, this.patchOpen = false});
  final EvidenceMessage message;
  final VoidCallback? onShowPatch;
  final bool patchOpen;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final e = message.evidence;
    if (e == null) {
      return Text(s.evidenceNone, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    }
    final d = e.diff;
    return Column(
      key: const ValueKey('evidence-panel'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                s.diffSummary(d.files.length, d.added, d.removed),
                key: const ValueKey('diff-summary'),
                style: context.text.labelMedium,
              ),
            ),
            TagChip(
              s.attemptOutcome(e.outcome),
              bg: e.outcome == 'passed' ? t.successSoft : t.warningSoft,
              fg: e.outcome == 'passed' ? t.success : t.warning,
            ),
          ],
        ),
        const SizedBox(height: NasaqSpace.s1),
        for (final f in d.files)
          Padding(
            key: ValueKey('diff-file-${f.path}'),
            padding: const EdgeInsets.symmetric(vertical: 1),
            child: Row(
              children: [
                Expanded(child: MonoText(f.path, size: 12, maxLines: 1)),
                const SizedBox(width: NasaqSpace.s2),
                Text(s.diffStatus(f.status), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                const SizedBox(width: NasaqSpace.s2),
                MonoText('+${f.added}', size: 11, color: t.success),
                const SizedBox(width: NasaqSpace.s1),
                MonoText('−${f.removed}', size: 11, color: t.danger),
              ],
            ),
          ),
        if (e.commits.list.isNotEmpty) ...[
          SubHeading(s.commitsTitle),
          for (final c in e.commits.list)
            Row(
              children: [
                MonoText(c.shortSha, size: 11, color: t.info),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(child: MonoText(c.message, size: 11, maxLines: 1)),
              ],
            ),
        ],
        const SizedBox(height: NasaqSpace.s2),
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: TextButton.icon(
            key: const ValueKey('show-patch'),
            onPressed: onShowPatch,
            icon: NasaqIcon('diff', size: 14, color: onShowPatch == null ? t.textSubtle : t.text),
            label: Text(patchOpen ? s.hidePatch : s.showPatch),
          ),
        ),
        if (patchOpen && message.diff != null) ...[
          if (d.truncated) InlineNote(s.patchTruncated, danger: false),
          ConstrainedBox(
            constraints: const BoxConstraints(maxHeight: 360),
            child: SingleChildScrollView(
              child: KeyedSubtree(key: const ValueKey('patch-text'), child: TerminalOutput(message.diff!)),
            ),
          ),
        ],
        if (e.report != null) ...[
          SubHeading(s.reportTitle),
          Text(
            e.report!.summary,
            textDirection: directionOf(e.report!.summary, Directionality.of(context)),
            textAlign: startAlign(context),
            style: context.text.bodySmall,
          ),
          for (final c in e.report!.changes)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  MonoText(c.path, size: 11, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(child: Text(c.why, style: context.text.bodySmall)),
                ],
              ),
            ),
          for (final r in e.report!.risks) BulletLine(r, color: t.warning),
        ],
        SubHeading(s.costLabelShort),
        Text(
          s.costSplit(
            money(context, e.cost.builderUsd),
            money(context, e.cost.verifierUsd),
            money(context, e.cost.totalUsd),
          ),
          key: const ValueKey('evidence-cost'),
          style: context.text.bodySmall,
        ),
        if (e.cost.cache?.hitRatio case final r?)
          Text(
            s.cacheOfInput(percentOf(context, r)),
            key: const ValueKey('evidence-cache'),
            style: context.text.bodySmall?.copyWith(color: t.textMuted),
          ),
        Text(
          s.timingsLine(
            s.secsShort(e.timings.buildSecs),
            s.secsShort(e.timings.verifySecs),
            s.secsShort(e.timings.reviewSecs),
          ),
          key: const ValueKey('evidence-timings'),
          style: context.text.bodySmall?.copyWith(color: t.textMuted),
        ),
        if (e.isolation case final iso?) ...[
          SubHeading(s.isolationTitle),
          Wrap(
            key: const ValueKey('evidence-isolation'),
            spacing: NasaqSpace.s2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              TierChip(iso),
              if (iso.image != null) MonoText(iso.image!, size: 11, color: t.textMuted, maxLines: 1),
              if (iso.egress.applied.isNotEmpty)
                Text(
                  '${s.egressLabel}: ${s.egressValue(iso.egress.applied)}',
                  style: context.text.labelSmall?.copyWith(color: t.textMuted),
                ),
            ],
          ),
        ],
        if (e.guard.isNotEmpty) ...[
          SubHeading(
            s.guardTitle,
            trailing: Text(s.guardCount(e.guard.length), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ),
          GuardRecordList(records: e.guard),
        ],
        if (e.context.cut.isNotEmpty) ...[
          SubHeading(s.contextCut),
          for (final c in e.context.cut) MonoText(c, size: 11, color: t.textMuted),
        ],
        if (e.attempts.length > 1) ...[
          SubHeading(s.attemptsTitle),
          for (final a in e.attempts)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Text(
                '${s.brickAttemptOf(a.attempt, null)} · ${s.attemptOutcome(a.outcome)}${a.reason == null ? '' : ' · ${a.reason}'}',
                style: context.text.bodySmall?.copyWith(color: a.outcome == 'passed' ? t.success : t.textMuted),
              ),
            ),
        ],
        const SizedBox(height: NasaqSpace.s2),
        MonoText(message.path, size: 11, color: t.textSubtle),
      ],
    );
  }
}

/// A titled card in the Run view.
class RunSection extends StatelessWidget {
  const RunSection({super.key, required this.title, required this.child, this.trailing, this.tone});
  final String title;
  final Widget child;
  final Widget? trailing;
  final Color? tone;

  @override
  Widget build(BuildContext context) => PlanCard(
    tone: tone,
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(child: Text(title, style: context.text.titleSmall)),
            ?trailing,
          ],
        ),
        const SizedBox(height: NasaqSpace.s2),
        child,
      ],
    ),
  );
}

/// The latest checks of [brick]: live ones of the current attempt, else the evidence's.
(List<CheckResult>, List<CheckResult>) brickChecks(ExecutionModel m, String brick) {
  final live = m.liveOf(brick);
  final self = live?.layer('self') ?? const <CheckResult>[];
  final layer1 = live?.layer('1') ?? const <CheckResult>[];
  if (self.isNotEmpty || layer1.isNotEmpty) return (self, layer1);
  final pack = m.evidence[brick]?.evidence;
  final details = m.details[brick];
  return (const [], pack?.checks ?? details?.checks ?? const []);
}
