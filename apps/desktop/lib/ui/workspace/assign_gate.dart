import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/assign_model.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'existing_widgets.dart' show AssignDeltaSection;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_view.dart' show PlanCard, askSendBackComment;
import 'plan_widgets.dart';

/// Gate G2 (pipeline.md §4.4): what is being approved (bricks, waves, the most in parallel, the
/// estimate against the cap, what can't be assigned, what Stage 3 sets up), why *Approve* would be
/// refused now, and the decision: *Approve*, *Approve with changes* (pins and a budget option are
/// kept, then sent with the approval), *Send back to the planner* with a reason, or *Cancel*. When
/// the engine refuses (an agent deciding on its own request) it says why.
class AssignGateCard extends StatefulWidget {
  const AssignGateCard({super.key, required this.model, required this.plus, this.onOpenEnv});
  final AssignModel model;
  final MimarPlus plus;

  /// Opens the Environment view (offered once G2 is approved).
  final VoidCallback? onOpenEnv;

  @override
  State<AssignGateCard> createState() => _AssignGateCardState();
}

class _AssignGateCardState extends State<AssignGateCard> {
  AssignModel get model => widget.model;

  Future<void> _sendBack() async {
    final comment = await askSendBackComment(context);
    if (comment == null || comment.isEmpty) return;
    await model.decide('send_back', comment: comment);
  }

  Future<void> _cancel() async {
    final s = context.s;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.cancelAssignTitle),
        content: Text(s.cancelAssignBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.keepAssignment)),
          FilledButton(
            key: const ValueKey('confirm-cancel-assign'),
            style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.cancelAssign),
          ),
        ],
      ),
    );
    if (ok == true) await model.decide('cancel');
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final gate = model.gate;
    final status = gate?.status ?? model.current?.gate ?? 'none';
    final awaiting = status == 'awaiting';
    final p = widget.plus;
    final b = p.budget;
    final busy = model.decidingGate;
    final blocked = gate?.blocked ?? const <String>[];
    final last = gate == null || gate.decisions.isEmpty ? null : gate.decisions.last;
    final bricks = p.assignments.length + p.unassignable.length;

    Widget stat(String key, String label, String value, {Color? color}) => Row(
      key: ValueKey('g2-$key'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.baseline,
      textBaseline: TextBaseline.alphabetic,
      children: [
        Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
        const SizedBox(width: NasaqSpace.s1),
        Text(value, style: context.text.labelMedium?.copyWith(color: color ?? t.text)),
      ],
    );

    final summary = Wrap(
      spacing: NasaqSpace.s5,
      runSpacing: NasaqSpace.s1,
      children: [
        stat('bricks', s.g2Bricks, '$bricks'),
        stat('waves', s.g2Waves, '${p.waves.length}'),
        stat('parallel', s.g2Parallel, s.parallelValue(p.maxParallel, b.maxParallelAgents)),
        stat(
          'cost',
          s.g2Cost,
          s.costVsCap(b.estimatedUsd, b.capUsd, complete: b.complete),
          color: b.over ? t.danger : (b.complete ? null : t.warning),
        ),
        stat(
          'unassignable',
          s.g2Unassignable,
          '${p.unassignable.length}',
          color: p.unassignable.isEmpty ? null : t.danger,
        ),
        stat('requirements', s.g2Requirements, '${p.requirements.count}'),
      ],
    );

    final actions = <Widget>[
      if (model.staging) ...[
        FilledButton.icon(
          key: const ValueKey('g2-approve-edits'),
          onPressed: busy || model.stagedCount == 0 ? null : () => model.decide('approve_with_edits'),
          icon: busy
              ? const NasaqMark(size: 16, loading: true)
              : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
          label: Text(s.approveWithNChanges(model.stagedCount)),
        ),
        TextButton(
          key: const ValueKey('g2-stop-staging'),
          onPressed: () => model.setStaging(false),
          child: Text(s.dropKeptChanges),
        ),
      ] else ...[
        FilledButton.icon(
          key: const ValueKey('g2-approve'),
          onPressed: busy || blocked.isNotEmpty ? null : () => model.decide('approve'),
          icon: busy
              ? const NasaqMark(size: 16, loading: true)
              : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
          label: Text(s.approveAssignment),
        ),
        OutlinedButton(
          key: const ValueKey('g2-with-changes'),
          onPressed: busy ? null : () => model.setStaging(true),
          child: Text(s.approveWithChanges),
        ),
        OutlinedButton(
          key: const ValueKey('g2-send-back'),
          onPressed: busy ? null : _sendBack,
          child: Text(s.sendBackToPlanner),
        ),
        TextButton(
          key: const ValueKey('g2-cancel'),
          onPressed: busy ? null : _cancel,
          child: Text(s.cancelAssign, style: TextStyle(color: t.danger)),
        ),
      ],
    ];

    return PlanCard(
      key: const ValueKey('assign-gate'),
      tone: awaiting ? t.warning : null,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.g2Title, style: context.text.titleMedium),
              GateStatusChip(status, auto: gate?.auto ?? false, gate: 'G2'),
              if (status == 'approved' && widget.onOpenEnv != null)
                OutlinedButton.icon(
                  key: const ValueKey('g2-open-env'),
                  onPressed: widget.onOpenEnv,
                  icon: NasaqIcon('terminal', size: 14, color: t.text),
                  label: Text(s.openEnvironment),
                ),
              if (last != null)
                Text(
                  s.lastDecision(last.decision, last.by, last.rev, agoUnix(context, last.unix)),
                  key: const ValueKey('g2-last'),
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          summary,
          if (gate?.delta != null && (awaiting || gate!.auto)) AssignDeltaSection(delta: gate!.delta!),
          if (awaiting) ...[
            if (blocked.isNotEmpty && !model.staging) ...[
              const SizedBox(height: NasaqSpace.s3),
              Container(
                key: const ValueKey('g2-blocked'),
                padding: const EdgeInsets.all(NasaqSpace.s3),
                decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(s.g2BlockedTitle, style: context.text.labelMedium?.copyWith(color: t.warning)),
                    const SizedBox(height: NasaqSpace.s1),
                    for (final why in blocked)
                      Text(
                        '• $why',
                        textDirection: directionOf(why, Directionality.of(context)),
                        style: context.text.bodySmall?.copyWith(color: t.text),
                      ),
                  ],
                ),
              ),
            ],
            if (model.staging) ...[
              const SizedBox(height: NasaqSpace.s3),
              Text(s.keptChangesTitle(model.stagedCount), style: context.text.labelMedium),
              const SizedBox(height: NasaqSpace.s1),
              if (model.stagedCount == 0)
                Text(s.assignStagingNote, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              else ...[
                for (final e in model.stagedPins.entries)
                  _keptRow(
                    context,
                    'staged-pin-${e.key}',
                    e.value == null ? s.keptUnpin(e.key) : s.keptPin(e.key, e.value!),
                    () => model.unstage(e.key),
                  ),
                if (model.stagedOption != null)
                  _keptRow(context, 'staged-option', s.keptOption(model.stagedOption!), () => model.unstage(null)),
              ],
            ],
            const SizedBox(height: NasaqSpace.s3),
            Wrap(spacing: NasaqSpace.s2, runSpacing: NasaqSpace.s2, children: actions),
          ],
          if (model.gateError != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            Container(
              key: const ValueKey('g2-error'),
              padding: const EdgeInsets.all(NasaqSpace.s3),
              decoration: BoxDecoration(
                color: model.gateNotAllowed ? t.warningSoft : t.dangerSoft,
                borderRadius: BorderRadius.circular(NasaqRadius.md),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (model.gateNotAllowed) ...[
                    Text(s.gateNotAllowedTitle, style: context.text.labelMedium?.copyWith(color: t.warning)),
                    const SizedBox(height: NasaqSpace.s1),
                    Text(s.gateNotAllowedLead, style: context.text.bodySmall?.copyWith(color: t.text)),
                    const SizedBox(height: NasaqSpace.s1),
                  ],
                  InlineNote(model.gateError!, danger: !model.gateNotAllowed),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _keptRow(BuildContext context, String key, String label, VoidCallback onRemove) {
    final t = context.tokens;
    return Row(
      key: ValueKey(key),
      children: [
        NasaqIcon('edit', size: 14, color: t.textMuted),
        const SizedBox(width: NasaqSpace.s2),
        Expanded(child: Text(label, style: context.text.bodySmall)),
        IconButton(
          tooltip: context.s.removeItem,
          onPressed: onRemove,
          icon: NasaqIcon('close', size: 14, color: t.textMuted),
        ),
      ],
    );
  }
}
