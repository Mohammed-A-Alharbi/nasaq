import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/editor_tabs.dart';
import '../../state/env_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'env_canvas.dart' show envKindIcon;
import 'env_widgets.dart';
import 'inspector.dart' show TerminalOutput;
import 'intake_widgets.dart' show InlineNote;

/// The step kinds that come from a requirement (MIMAR+ or `env.toml`), not from NASAQ's own layout.
const _requirementKinds = {'runtime', 'tool', 'hirfa', 'connection', 'mcp', 'service'};

/// The selected step in full: what it does, why it is needed and how it is checked, its live
/// output while it runs, what it found or why it failed with the `muassis` role's diagnosis, and
/// what a person has to do (a guided install with the commands for Windows and Linux, a secret to
/// enter in Connections). *Retry this step* applies again from it; *Skip* asks for a reason.
class EnvSidePanel extends StatelessWidget {
  const EnvSidePanel({super.key, required this.session, required this.step, this.onOpenView});
  final WorkspaceSession session;
  final EnvStep step;

  /// Opens a workspace view (Connections for a secret, Settings for a provider).
  final ValueChanged<WorkspaceView>? onOpenView;

  EnvModel get model => session.env;

  Future<void> _skip(BuildContext context) async {
    final s = context.s;
    final reason = await askEnvReason(
      context,
      title: s.skipStepTitle(step.id),
      label: s.skipReason,
      confirm: s.skipStep,
    );
    if (reason == null || reason.isEmpty) return;
    await model.skip(step.id, reason);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final st = model.stateOf(step.id);
    final plan = model.plan;
    final family = model.detection?.os.family ?? 'windows';
    final busy = model.stepBusy.contains(step.id);
    final result = model.stepResults[step.id];
    final approved = model.gateStatus == 'approved';
    final canRetry = approved && !model.applying && !busy && (st.stopped || st.skipped || st.state == 'running');
    final unskippable = envUnskippable.contains(step.kind);
    final canSkip = !busy && !st.done && !st.skipped && !unskippable && st.state != 'running';
    final guide = st.ask?.guide ?? step.guide;
    final appDir = Directionality.of(context);
    final why =
        step.requirement ??
        (_requirementKinds.contains(step.kind)
            ? (plan?.request != null && plan?.assignRev != null
                  ? s.requiredByPlus(plan!.request!, plan.assignRev!)
                  : s.requiredByEnvToml)
            : s.requiredByNasaq);
    return SingleChildScrollView(
      key: ValueKey('env-panel-${step.id}'),
      padding: const EdgeInsets.all(NasaqSpace.s4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.envStep, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
          const SizedBox(height: NasaqSpace.s1),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              NasaqIcon(envKindIcon(step.kind), size: 16, color: t.textMuted),
              MonoText(step.id, size: 15, weight: FontWeight.w500),
              EnvChangeMark(step.change),
              EnvStateChip(st.state, live: false),
              if (step.risk != 'low') TagChip(s.riskLabel(step.risk), bg: t.warningSoft, fg: t.warning),
              if (step.needsApproval) TagChip(s.needsApproval, bg: t.infoSoft, fg: t.info),
              if (!step.canAuto) TagChip(s.byYou, bg: t.raised, fg: t.text),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          if (step.title.isNotEmpty)
            Text(step.title, textDirection: directionOf(step.title, appDir), style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s3),
          if (step.detail.isNotEmpty)
            EnvField(
              label: s.whatItDoes,
              child: Text(
                step.detail,
                textDirection: directionOf(step.detail, appDir),
                style: context.text.bodySmall?.copyWith(color: t.text),
              ),
            ),
          EnvField(
            label: s.whyNeeded,
            child: Column(
              key: const ValueKey('env-why'),
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(why, textDirection: directionOf(why, appDir), style: context.text.bodySmall),
                if (step.target.want != null || step.target.have != null) ...[
                  const SizedBox(height: 2),
                  Wrap(
                    spacing: NasaqSpace.s3,
                    children: [
                      if (step.target.want != null) _kv(context, s.wanted, step.target.want!),
                      _kv(context, s.foundNow, step.target.have ?? s.nothingFound, mono: step.target.have != null),
                    ],
                  ),
                ],
              ],
            ),
          ),
          EnvField(
            label: s.itsCheck,
            child: Text(step.check ?? s.envCheckFor(step.kind), style: context.text.bodySmall),
          ),
          if (step.needs.isNotEmpty)
            EnvField(
              label: s.stepNeeds,
              child: Wrap(
                spacing: NasaqSpace.s1,
                runSpacing: NasaqSpace.s1,
                children: [for (final n in step.needs) TagChip(s.envNeed(n), bg: t.raised, fg: t.text)],
              ),
            ),
          ..._state(context, st, guide, family),
          if (model.staging && !unskippable && !st.done) ...[
            const SizedBox(height: NasaqSpace.s2),
            Material(
              type: MaterialType.transparency,
              child: CheckboxListTile(
                key: const ValueKey('env-leave-out'),
                contentPadding: EdgeInsets.zero,
                controlAffinity: ListTileControlAffinity.leading,
                value: model.stagedRemove.contains(step.id),
                onChanged: (_) => model.toggleLeaveOut(step.id),
                title: Text(s.leaveOutStep, style: context.text.bodyMedium),
                subtitle: Text(s.leaveOutLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
              ),
            ),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              if (st.stopped)
                FilledButton.icon(
                  key: const ValueKey('env-retry'),
                  onPressed: canRetry ? () => model.retry(step.id) : null,
                  icon: busy
                      ? const NasaqMark(size: 16, loading: true)
                      : NasaqIcon('runs', size: 14, color: context.colors.onPrimary),
                  label: Text(s.retryStep),
                )
              else if (st.skipped || st.state == 'running')
                OutlinedButton.icon(
                  key: const ValueKey('env-retry'),
                  onPressed: canRetry ? () => model.retry(step.id) : null,
                  icon: NasaqIcon('runs', size: 14, color: canRetry ? t.text : t.textSubtle),
                  label: Text(st.skipped ? s.runStepAgain : s.resumeHere),
                ),
              Tooltip(
                message: unskippable ? s.cantSkip(step.kind) : (st.done ? s.cantSkipDone : ''),
                child: OutlinedButton(
                  key: const ValueKey('env-skip'),
                  onPressed: canSkip ? () => _skip(context) : null,
                  child: Text(s.skipStep),
                ),
              ),
            ],
          ),
          if (!approved && (st.stopped || st.skipped)) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.retryNeedsG3, danger: false),
          ],
          if (result != null && !result.ok) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(result.error!, key: const ValueKey('env-step-error'), danger: !result.notAllowed),
          ],
        ],
      ),
    );
  }

  /// What the journal says: the live output, the evidence, the reason it was skipped, or the
  /// failure with its diagnosis and what a person has to do.
  List<Widget> _state(BuildContext context, EnvStepState st, EnvGuide? guide, String family) {
    final s = context.s;
    final t = context.tokens;
    final appDir = Directionality.of(context);
    final out = <Widget>[];
    switch (st.state) {
      case 'running':
        out.add(
          EnvField(
            label: s.runningNow,
            child: Column(
              key: const ValueKey('env-live'),
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    const LiveDot(size: 7),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      child: Text(
                        st.message ?? s.stepStarting,
                        textDirection: directionOf(st.message ?? '', appDir),
                        style: context.text.bodySmall,
                      ),
                    ),
                  ],
                ),
                if (st.outputTail != null) ...[const SizedBox(height: NasaqSpace.s2), TerminalOutput(st.outputTail!)],
              ],
            ),
          ),
        );
      case 'done':
        if (st.evidence != null) {
          out.add(
            EnvField(
              label: s.evidence,
              child: MonoText(st.evidence!, key: const ValueKey('env-evidence'), size: 12),
            ),
          );
        }
      case 'skipped':
        out.add(
          EnvField(
            label: s.skippedBecause,
            child: Text(st.reason ?? '', key: const ValueKey('env-skip-reason'), style: context.text.bodySmall),
          ),
        );
      case 'failed':
        out.add(
          ToneBox(
            key: const ValueKey('env-failure'),
            bg: t.dangerSoft,
            fg: t.danger,
            title: st.attempts > 1 ? s.stepFailedAttempts(st.attempts) : s.stepFailed,
            children: [
              if (st.error != null)
                Text(
                  st.error!,
                  textDirection: directionOf(st.error!, appDir),
                  style: context.text.bodySmall?.copyWith(color: t.text),
                ),
            ],
          ),
        );
        if (st.outputTail != null) {
          out.addAll([
            const SizedBox(height: NasaqSpace.s3),
            EnvField(label: s.outputTail, child: TerminalOutput(st.outputTail!)),
          ]);
        }
      case 'needs_input':
        out.add(
          ToneBox(
            key: const ValueKey('env-needs-you'),
            bg: t.warningSoft,
            fg: t.warning,
            title: s.stepNeedsYou,
            children: [
              if (st.ask?.text.isNotEmpty ?? false)
                Text(
                  st.ask!.text,
                  textDirection: directionOf(st.ask!.text, appDir),
                  style: context.text.bodySmall?.copyWith(color: t.text),
                ),
            ],
          ),
        );
    }
    if (st.diagnosis case final d?) {
      out.addAll([const SizedBox(height: NasaqSpace.s3), _diagnosis(context, d, family)]);
    }
    // A secret: entered in Connections, never here.
    if (step.secrets.isNotEmpty && !st.done) {
      out.addAll([
        const SizedBox(height: NasaqSpace.s3),
        Text(s.secretLead(step.secrets.join(', ')), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
        const SizedBox(height: NasaqSpace.s1),
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: OutlinedButton.icon(
            key: const ValueKey('env-open-connections'),
            onPressed: onOpenView == null ? null : () => onOpenView!(WorkspaceView.capabilities),
            icon: NasaqIcon('key', size: 14, color: t.text),
            label: Text(s.openConnections),
          ),
        ),
      ]);
    }
    if (st.ask?.engineCommand case final c?) {
      out.addAll([
        const SizedBox(height: NasaqSpace.s2),
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: OutlinedButton(
            key: const ValueKey('env-ask-command'),
            onPressed: () => model.send(c),
            child: Text(s.askCommandLabel(c.cmd)),
          ),
        ),
      ]);
    }
    if (guide != null && !st.done && !st.skipped) {
      out.addAll([
        const SizedBox(height: NasaqSpace.s3),
        EnvField(
          label: s.doItYourself,
          child: GuideBlock(guide: guide, id: step.id, family: family),
        ),
      ]);
    }
    return out;
  }

  Widget _diagnosis(BuildContext context, EnvDiagnosis d, String family) {
    final s = context.s;
    final t = context.tokens;
    final appDir = Directionality.of(context);
    if (d.error != null && d.cause.isEmpty) {
      return InlineNote(s.diagnosisFailed(d.error!), key: const ValueKey('env-diagnosis'), danger: false);
    }
    final win = d.commands.where((c) => c.os == 'windows').firstOrNull?.command;
    final lin = d.commands.where((c) => c.os == 'linux').firstOrNull?.command;
    return Container(
      key: const ValueKey('env-diagnosis'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.borderStrong),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('sparkle', size: 14, color: t.onPrimarySoft),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.diagnosisTitle, style: context.text.labelMedium)),
              if (d.confidence != null) TagChip(s.confidenceLabel(d.confidence!), bg: t.raised, fg: t.textMuted),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          if (d.cause.isNotEmpty)
            Text(d.cause, textDirection: directionOf(d.cause, appDir), style: context.text.bodySmall),
          if (d.fix.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(
              s.suggestedFix(d.fix),
              textDirection: directionOf(d.fix, appDir),
              style: context.text.bodySmall?.copyWith(color: t.text),
            ),
          ],
          if (win != null || lin != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            ...osCommands(context, windows: win, linux: lin, id: 'diag-${step.id}', family: family),
          ],
          Text(
            [
              s.diagnosisNeverRun,
              if (d.retry) s.diagnosisRetry,
              if (d.model != null) d.model!,
              if (d.costUsd != null) s.usd(d.costUsd!),
            ].join(' · '),
            style: context.text.labelSmall?.copyWith(color: t.textMuted),
          ),
        ],
      ),
    );
  }

  /// A label and a value: versions in Mono, words (`none`) in the reader's font.
  Widget _kv(BuildContext context, String k, String v, {bool mono = true}) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      Text('$k ', style: context.text.labelSmall?.copyWith(color: context.tokens.textMuted)),
      if (mono) MonoText(v, size: 12) else Text(v, style: context.text.bodySmall),
    ],
  );
}
