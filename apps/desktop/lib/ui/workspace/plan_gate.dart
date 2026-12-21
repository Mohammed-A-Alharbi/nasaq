import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/plan_model.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'existing_widgets.dart' show PlanDeltaSection;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_view.dart' show PlanCard, askSendBackComment;
import 'plan_widgets.dart';

/// Gate G1 (pipeline.md §4.4): what is being approved (the tree's size, assumptions, open
/// questions, the review budget, the validator's verdict) and the decision: *Approve*, *Approve
/// with edits* (edits are kept, then sent with the approval), *Send back* with a comment (the
/// planner runs again) or *Cancel*. When the engine refuses (an agent deciding on its own request)
/// it says why.
class PlanGateCard extends StatefulWidget {
  const PlanGateCard({super.key, required this.model, required this.plan, required this.validation, this.onOpenAssign});
  final PlanModel model;

  /// Opens the Assignment view (offered once G1 is approved).
  final VoidCallback? onOpenAssign;
  final MimarPlan plan;
  final PlanValidation validation;

  @override
  State<PlanGateCard> createState() => _PlanGateCardState();
}

class _PlanGateCardState extends State<PlanGateCard> {
  bool _details = false;

  PlanModel get model => widget.model;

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
        title: Text(s.cancelPlanTitle),
        content: Text(s.cancelPlanBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.keepPlan)),
          FilledButton(
            key: const ValueKey('confirm-cancel-plan'),
            style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.cancelPlan),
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
    final status = gate?.status ?? 'none';
    final awaiting = status == 'awaiting';
    final plan = widget.plan;
    final v = widget.validation;
    final draft = v.errors > 0;
    final busy = model.decidingGate;
    final p = plan.project;
    final last = gate?.decisions.isEmpty ?? true ? null : gate!.decisions.last;

    // One line of figures, so the tree keeps the room.
    Widget stat(String key, String label, String value, {Color? color}) => Row(
      key: ValueKey('g1-$key'),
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
        stat(
          'tree',
          s.g1Tree,
          s.treeSize(plan.count('pillar'), plan.count('feature'), plan.count('story'), plan.count('brick')),
        ),
        stat('assumptions', s.fieldAssumptions, '${p.assumptions.length}'),
        stat(
          'questions',
          s.fieldOpenQuestions,
          '${p.openQuestions.length}',
          color: p.openQuestions.isEmpty ? null : t.warning,
        ),
        stat('budget', s.g1Budget, s.reviewBudget(plan.reviewMinutes, plan.aiTurns)),
        stat(
          'validator',
          s.g1Validator,
          s.validatorStatus(draft, v.errors, v.warnings),
          color: draft ? t.danger : (v.warnings > 0 ? t.warning : t.success),
        ),
      ],
    );

    final actions = <Widget>[
      if (model.staging) ...[
        FilledButton.icon(
          key: const ValueKey('g1-approve-edits'),
          onPressed: busy || draft || model.staged.isEmpty ? null : () => model.decide('approve_with_edits'),
          icon: busy
              ? const NasaqMark(size: 16, loading: true)
              : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
          label: Text(s.approveWithNEdits(model.staged.length)),
        ),
        TextButton(
          key: const ValueKey('g1-stop-staging'),
          onPressed: () => model.setStaging(false),
          child: Text(s.stopStaging),
        ),
      ] else ...[
        FilledButton.icon(
          key: const ValueKey('g1-approve'),
          onPressed: busy || draft ? null : () => model.decide('approve'),
          icon: busy
              ? const NasaqMark(size: 16, loading: true)
              : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
          label: Text(s.approvePlan),
        ),
        OutlinedButton(
          key: const ValueKey('g1-with-edits'),
          onPressed: busy ? null : () => model.setStaging(true),
          child: Text(s.approveWithEdits),
        ),
        OutlinedButton(
          key: const ValueKey('g1-send-back'),
          onPressed: busy ? null : _sendBack,
          child: Text(s.sendBack),
        ),
        TextButton(
          key: const ValueKey('g1-cancel'),
          onPressed: busy ? null : _cancel,
          child: Text(s.cancelPlan, style: TextStyle(color: t.danger)),
        ),
      ],
    ];

    return PlanCard(
      key: const ValueKey('plan-gate'),
      tone: awaiting ? t.warning : null,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Wrap(
                  spacing: NasaqSpace.s2,
                  runSpacing: NasaqSpace.s1,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(s.g1Title, style: context.text.titleMedium),
                    GateStatusChip(status, auto: gate?.auto ?? false),
                    if (last != null)
                      Text(
                        s.lastDecision(last.decision, last.by, last.rev, agoUnix(context, last.unix)),
                        key: const ValueKey('g1-last'),
                        style: context.text.bodySmall?.copyWith(color: t.textMuted),
                      ),
                  ],
                ),
              ),
              if (status == 'approved' && widget.onOpenAssign != null)
                OutlinedButton.icon(
                  key: const ValueKey('g1-open-assign'),
                  onPressed: widget.onOpenAssign,
                  icon: NasaqIcon('agent', size: 14, color: t.text),
                  label: Text(s.openAssignment),
                ),
              TextButton(
                key: const ValueKey('g1-details'),
                onPressed: () => setState(() => _details = !_details),
                child: Text(_details ? s.hideDetails : s.showDetails),
              ),
            ],
          ),
          if (awaiting || _details) ...[const SizedBox(height: NasaqSpace.s2), summary],
          if ((awaiting || _details) && gate?.delta != null) PlanDeltaSection(delta: gate!.delta!, plan: plan),
          if (awaiting) ...[
            if (draft) ...[const SizedBox(height: NasaqSpace.s3), InlineNote(s.draftCantApprove)],
            if (model.staging) ...[
              const SizedBox(height: NasaqSpace.s3),
              Text(s.stagedTitle(model.staged.length), style: context.text.labelMedium),
              const SizedBox(height: NasaqSpace.s1),
              if (model.staged.isEmpty)
                Text(s.stagingNote, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              else
                for (var i = 0; i < model.staged.length; i++)
                  Row(
                    key: ValueKey('staged-$i'),
                    children: [
                      NasaqIcon('edit', size: 14, color: t.textMuted),
                      const SizedBox(width: NasaqSpace.s2),
                      Expanded(child: Text(model.staged[i].label, style: context.text.bodySmall)),
                      IconButton(
                        tooltip: s.removeItem,
                        onPressed: () => model.unstage(i),
                        icon: NasaqIcon('close', size: 14, color: t.textMuted),
                      ),
                    ],
                  ),
            ],
            const SizedBox(height: NasaqSpace.s3),
            Wrap(spacing: NasaqSpace.s2, runSpacing: NasaqSpace.s2, children: actions),
          ],
          if (_details) ...[
            const SizedBox(height: NasaqSpace.s3),
            Text(s.fieldAssumptions, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s1),
            PlanTextList(key: const ValueKey('g1-assumption-list'), items: p.assumptions, empty: s.noAssumptions),
            const SizedBox(height: NasaqSpace.s2),
            Text(s.fieldOpenQuestions, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s1),
            PlanTextList(items: p.openQuestions, empty: s.noOpenQuestions),
            if (v.findings.isNotEmpty) ...[
              const SizedBox(height: NasaqSpace.s2),
              Text(s.findings, style: context.text.labelMedium),
              for (final f in v.findings) FindingRow(f),
            ],
          ],
          if (model.gateError != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            Container(
              key: const ValueKey('g1-error'),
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
}
