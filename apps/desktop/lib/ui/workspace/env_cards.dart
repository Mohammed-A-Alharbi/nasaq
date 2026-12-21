import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/env_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'env_widgets.dart';
import 'existing_widgets.dart' show EnvDiffLines, SubHeading;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart' show GateStatusChip;

Future<bool> _confirm(
  BuildContext context, {
  required String title,
  required String body,
  required String keep,
  required String go,
  required String goKey,
  bool danger = false,
}) async {
  final ok = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(title),
      content: SizedBox(width: 440, child: Text(body)),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: Text(keep)),
        FilledButton(
          key: ValueKey(goKey),
          style: danger
              ? FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg)
              : null,
          onPressed: () => Navigator.pop(context, true),
          child: Text(go),
        ),
      ],
    ),
  );
  return ok == true;
}

/// Asks before cancelling the environment setup, then cancels it at G3.
Future<void> cancelEnvSetup(BuildContext context, EnvModel model) async {
  final s = context.s;
  final ok = await _confirm(
    context,
    title: s.cancelEnvTitle,
    body: s.cancelEnvBody,
    keep: s.keepEnvPlan,
    go: s.cancelEnv,
    goKey: 'confirm-cancel-env',
    danger: true,
  );
  if (ok) await model.decide('cancel');
}

/// Asks before lowering isolation to the host tier, then sets it with `confirm` and plans again.
/// NASAQ never lowers isolation on its own: only this, after a person says so, does.
Future<void> switchToHost(BuildContext context, EnvModel model) async {
  final s = context.s;
  final ok = await _confirm(
    context,
    title: s.switchToHostTitle,
    body: s.switchToHostBody(model.isolation.source == 'plan'),
    keep: s.keepContainer,
    go: s.useHostTier,
    goKey: 'confirm-switch-host',
  );
  if (!ok) return;
  await model.setIsolation('host', confirm: true);
}

/// *Plan the environment*: what Al-Muassis does, and the start. MIMAR+ approved at G2 is what it
/// plans from; without it the engine plans from `env.toml` alone, or says why it can't.
class EnvStartCard extends StatelessWidget {
  const EnvStartCard({super.key, required this.model, required this.g2, this.onOpenAssign});
  final EnvModel model;

  /// G2's status for MIMAR+.
  final String? g2;
  final VoidCallback? onOpenAssign;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    // With no MIMAR+ (`g2` null) the engine plans from env.toml; a MIMAR+ waiting at G2 blocks it.
    final approved = g2 == null || g2 == 'none' || g2 == 'approved';
    return PlanCard(
      key: const ValueKey('env-start'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.envStartTitle, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s2),
          Text(s.envStartLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          if (!approved) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(s.envNeedsG2, danger: false),
            if (onOpenAssign != null)
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton(
                  key: const ValueKey('env-open-assign'),
                  onPressed: onOpenAssign,
                  child: Text(s.openAssignment),
                ),
              ),
          ],
          if (model.planError != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(model.planError!, key: const ValueKey('env-plan-error')),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: FilledButton.icon(
              key: const ValueKey('env-make-plan'),
              onPressed: model.planning ? null : () => model.makePlan(),
              icon: model.planning
                  ? const NasaqMark(size: 16, loading: true)
                  : NasaqIcon('play', size: 16, color: context.colors.onPrimary),
              label: Text(s.planEnvironment),
            ),
          ),
        ],
      ),
    );
  }
}

/// Gate G3 (pipeline.md §4.4): what the plan sets up (steps to add, fix and check, what needs
/// approval, what you do yourself, the secrets it needs, the isolation), why *Approve* is refused
/// now, and the decision: *Approve*, *Approve with changes* (steps left out), *Send back* with a
/// reason (MIMAR+'s requirements change) or *Cancel*. Agents can't decide it; the engine says why.
class EnvGateCard extends StatelessWidget {
  const EnvGateCard({super.key, required this.model, required this.plan});
  final EnvModel model;
  final EnvPlan plan;

  Future<void> _sendBack(BuildContext context) async {
    final s = context.s;
    final comment = await askEnvReason(
      context,
      title: s.sendBackEnvTitle,
      label: s.sendBackEnvComment,
      confirm: s.sendBackToAssigner,
    );
    if (comment == null || comment.isEmpty) return;
    await model.decide('send_back', comment: comment);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final gate = model.gate;
    final status = model.gateStatus;
    final awaiting = status == 'awaiting';
    final busy = model.decidingGate;
    final blocked = model.blocked;
    final sum = plan.summary;
    final last = gate == null || gate.decisions.isEmpty ? null : gate.decisions.last;
    final secrets = gate?.secrets.isNotEmpty ?? false ? gate!.secrets : sum.secrets;
    final diff = gate?.diff.isNotEmpty ?? false ? gate!.diff : plan.diff;

    Widget stat(String key, String label, String value, {Color? color}) => Row(
      key: ValueKey('g3-$key'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.baseline,
      textBaseline: TextBaseline.alphabetic,
      children: [
        Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
        const SizedBox(width: NasaqSpace.s1),
        Text(value, style: context.text.labelMedium?.copyWith(color: color ?? t.text)),
      ],
    );

    final actions = <Widget>[
      if (model.staging) ...[
        FilledButton.icon(
          key: const ValueKey('g3-approve-edits'),
          onPressed: busy || model.stagedRemove.isEmpty ? null : () => model.decide('approve_with_edits'),
          icon: busy
              ? const NasaqMark(size: 16, loading: true)
              : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
          label: Text(s.approveLeavingOut(model.stagedRemove.length)),
        ),
        TextButton(
          key: const ValueKey('g3-stop-staging'),
          onPressed: () => model.setStaging(false),
          child: Text(s.dropKeptChanges),
        ),
      ] else ...[
        FilledButton.icon(
          key: const ValueKey('g3-approve'),
          onPressed: busy || blocked.isNotEmpty ? null : () => model.decide('approve'),
          icon: busy
              ? const NasaqMark(size: 16, loading: true)
              : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
          label: Text(s.approveEnvPlan),
        ),
        OutlinedButton(
          key: const ValueKey('g3-with-changes'),
          onPressed: busy ? null : () => model.setStaging(true),
          child: Text(s.approveWithChanges),
        ),
        OutlinedButton(
          key: const ValueKey('g3-send-back'),
          onPressed: busy ? null : () => _sendBack(context),
          child: Text(s.sendBackToAssigner),
        ),
        TextButton(
          key: const ValueKey('g3-cancel'),
          onPressed: busy ? null : () => cancelEnvSetup(context, model),
          child: Text(s.cancelEnv, style: TextStyle(color: t.danger)),
        ),
      ],
    ];

    return PlanCard(
      key: const ValueKey('env-gate'),
      tone: awaiting ? t.warning : null,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.g3Title, style: context.text.titleMedium),
              GateStatusChip(status, auto: gate?.auto ?? false, gate: 'G3'),
              if (last != null)
                Text(
                  s.lastEnvDecision(last.decision, last.by, last.rev, agoUnix(context, last.unix)),
                  key: const ValueKey('g3-last'),
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s5,
            runSpacing: NasaqSpace.s1,
            children: [
              stat('steps', s.g3Steps, '${plan.steps.length}'),
              stat('add', s.g3Add, '${sum.add}', color: sum.add > 0 ? t.success : null),
              stat('fix', s.g3Fix, '${sum.fix}', color: sum.fix > 0 ? t.warning : null),
              stat('check', s.g3Check, '${sum.check}'),
              stat('approval', s.g3NeedsApproval, '${sum.needsApproval}'),
              stat('guided', s.g3ByYou, '${sum.guided}'),
              stat('isolation', s.isolation, s.tierLabel(plan.isolation.tier)),
            ],
          ),
          if (diff.isNotEmpty) ...[SubHeading(s.envDiffTitle), EnvDiffLines(diff)],
          if (secrets.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Row(
              key: const ValueKey('g3-secrets'),
              children: [
                NasaqIcon('key', size: 14, color: t.textMuted),
                const SizedBox(width: NasaqSpace.s2),
                Text(s.g3Secrets, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                const SizedBox(width: NasaqSpace.s2),
                Flexible(child: MonoText(secrets.join(', '), size: 12)),
              ],
            ),
          ],
          if (plan.unchanged.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Tooltip(
              message: plan.unchanged.join('\n'),
              child: Text(
                s.alreadyThere(plan.unchanged.length),
                key: const ValueKey('g3-unchanged'),
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
            ),
          ],
          if (gate?.auto ?? false) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(s.g3ByPolicy, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
          if (awaiting) ...[
            if (blocked.isNotEmpty && !model.staging) ...[
              const SizedBox(height: NasaqSpace.s3),
              ToneBox(
                key: const ValueKey('g3-blocked'),
                bg: t.warningSoft,
                fg: t.warning,
                title: s.g3BlockedTitle,
                children: [
                  for (final why in blocked)
                    Text(
                      '• $why',
                      textDirection: directionOf(why, Directionality.of(context)),
                      style: context.text.bodySmall?.copyWith(color: t.text),
                    ),
                ],
              ),
            ],
            if (model.staging) ...[
              const SizedBox(height: NasaqSpace.s3),
              Text(s.leftOutTitle(model.stagedRemove.length), style: context.text.labelMedium),
              const SizedBox(height: NasaqSpace.s1),
              if (model.stagedRemove.isEmpty)
                Text(s.envStagingNote, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              else
                for (final id in model.stagedRemove)
                  Row(
                    key: ValueKey('staged-remove-$id'),
                    children: [
                      NasaqIcon('minus', size: 14, color: t.textMuted),
                      const SizedBox(width: NasaqSpace.s2),
                      Expanded(child: MonoText(id, size: 12)),
                      IconButton(
                        tooltip: s.putBack,
                        onPressed: () => model.toggleLeaveOut(id),
                        icon: NasaqIcon('close', size: 14, color: t.textMuted),
                      ),
                    ],
                  ),
            ],
            const SizedBox(height: NasaqSpace.s3),
            Wrap(spacing: NasaqSpace.s2, runSpacing: NasaqSpace.s2, children: actions),
          ],
          if (model.gateError != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            Container(
              key: const ValueKey('g3-error'),
              padding: const EdgeInsets.all(NasaqSpace.s3),
              decoration: BoxDecoration(
                color: model.gateNotAllowed ? t.warningSoft : t.dangerSoft,
                borderRadius: BorderRadius.circular(NasaqRadius.md),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (model.gateNotAllowed) ...[
                    Text(s.g3RefusedTitle, style: context.text.labelMedium?.copyWith(color: t.warning)),
                    const SizedBox(height: NasaqSpace.s1),
                    Text(s.g3RefusedLead, style: context.text.bodySmall?.copyWith(color: t.text)),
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

/// Starting the setup, following it live, and picking it up again: after a crash (a step the
/// journal says was running), at a step that failed or waits for you, or after G3.
class EnvApplyCard extends StatelessWidget {
  const EnvApplyCard({super.key, required this.session, required this.plan, required this.onSelect});
  final WorkspaceSession session;
  final EnvPlan plan;
  final ValueChanged<String> onSelect;

  EnvModel get model => session.env;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final approved = model.gateStatus == 'approved';
    final total = plan.steps.length;
    final settled = model.settledCount;
    final running = model.runningStep == null ? null : plan.step(model.runningStep!);
    final interrupted = model.interrupted;
    final stopped = model.stoppedAt;
    final label = settled == 0 && interrupted == null
        ? s.startSetup
        : (model.allSettled ? s.checkAgain : s.resumeSetup);
    final run = session.stageRuns[envStageId];
    final since = model.applyStartedAt;
    final stage = run != null && (since == null || !run.startedAt.isBefore(since.subtract(const Duration(seconds: 1))))
        ? run
        : null;
    final progress = total == 0 ? 0.0 : settled / total;
    return PlanCard(
      key: const ValueKey('env-apply'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              if (model.applying) ...[const LiveDot(size: 8), const SizedBox(width: NasaqSpace.s2)],
              Expanded(child: Text(model.applying ? s.settingUp : s.applyTitle, style: context.text.titleMedium)),
              Text(
                s.stepsSettled(settled, total),
                key: const ValueKey('env-progress-count'),
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          ClipRRect(
            borderRadius: BorderRadius.circular(NasaqRadius.pill),
            child: LinearProgressIndicator(
              key: const ValueKey('env-progress'),
              value: progress,
              minHeight: 4,
              color: model.ready ? t.success : t.dot,
              backgroundColor: t.sunken,
            ),
          ),
          const SizedBox(height: NasaqSpace.s2),
          if (model.applying)
            Text(
              running != null
                  ? s.runningStep(running.id, model.stateOf(running.id).message ?? running.title)
                  : (stage?.message.isNotEmpty ?? false ? stage!.message : s.setupStarting),
              key: const ValueKey('env-progress-message'),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            )
          else if (model.ready)
            ToneBox(
              key: const ValueKey('env-ready'),
              bg: t.successSoft,
              fg: t.success,
              title: s.projectReady,
              children: [Text(s.projectReadyLead, style: context.text.bodySmall?.copyWith(color: t.text))],
            )
          else if (model.pausedBefore != null)
            ToneBox(
              key: const ValueKey('env-paused'),
              bg: t.infoSoft,
              fg: t.info,
              title: s.setupPaused(model.pausedBefore!),
              children: [Text(s.setupPausedLead, style: context.text.bodySmall?.copyWith(color: t.text))],
            )
          else if (interrupted != null)
            ToneBox(
              key: const ValueKey('env-interrupted'),
              bg: t.infoSoft,
              fg: t.info,
              title: s.setupInterrupted(interrupted.id),
              children: [Text(s.setupInterruptedLead, style: context.text.bodySmall?.copyWith(color: t.text))],
            )
          else if (stopped != null)
            InkWell(
              key: const ValueKey('env-stopped'),
              onTap: () => onSelect(stopped.id),
              borderRadius: BorderRadius.circular(NasaqRadius.md),
              child: ToneBox(
                bg: model.stateOf(stopped.id).state == 'failed' ? t.dangerSoft : t.warningSoft,
                fg: model.stateOf(stopped.id).state == 'failed' ? t.danger : t.warning,
                title: model.stateOf(stopped.id).state == 'failed'
                    ? s.setupStoppedFailed(stopped.id)
                    : s.setupStoppedNeedsYou(stopped.id),
                children: [Text(s.setupStoppedLead, style: context.text.bodySmall?.copyWith(color: t.text))],
              ),
            )
          else if (!approved)
            InlineNote(model.waitsForGate ? s.applyWaitsG3 : s.applyNeedsG3, danger: false)
          else
            Text(s.applyLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          if (model.applyError != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.applyFailed(model.applyError!), key: const ValueKey('env-apply-error')),
          ],
          if (model.applying) ...[
            const SizedBox(height: NasaqSpace.s3),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: OutlinedButton.icon(
                key: const ValueKey('env-stop'),
                onPressed: model.stopping ? null : () => model.stop(),
                icon: NasaqIcon('stop', size: 16, color: model.stopping ? t.textSubtle : t.text),
                label: Text(model.stopping ? s.stoppingSetup : s.stopSetup),
              ),
            ),
          ],
          if (!model.applying) ...[
            const SizedBox(height: NasaqSpace.s3),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: FilledButton.icon(
                key: const ValueKey('env-start-apply'),
                onPressed: approved ? () => model.start() : null,
                icon: NasaqIcon('play', size: 16, color: approved ? context.colors.onPrimary : t.textSubtle),
                label: Text(label),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// Isolation (pipeline.md §8.4): the tier in force and why, what can run containers here, and the
/// rule that NASAQ never lowers it on its own. When the plan is blocked (the container tier without
/// Docker or Podman) it shows the engine's options: a guide to install one, the host tier (after
/// you confirm), or cancelling the setup.
class EnvIsolationCard extends StatelessWidget {
  const EnvIsolationCard({super.key, required this.model});
  final EnvModel model;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final iso = model.isolation;
    final c = model.detection?.containers;
    final family = model.detection?.os.family ?? 'windows';
    final options = model.options;
    final busy = model.settingIsolation;
    final refused = model.isolationResult;
    Widget runtime(String key, String name, EnvContainerTool tool) => Row(
      key: ValueKey('iso-$key'),
      children: [
        NasaqIcon(tool.running ? 'check' : (tool.found ? 'pause' : 'close'), size: 14, color: _toolColor(t, tool)),
        const SizedBox(width: NasaqSpace.s2),
        Text(name, style: context.text.labelMedium),
        const SizedBox(width: NasaqSpace.s2),
        if (tool.version != null) MonoText(tool.version!, size: 12, color: t.textMuted),
        const SizedBox(width: NasaqSpace.s2),
        Flexible(
          child: Text(
            tool.running ? s.runningNow : (tool.found ? s.installedNotRunning : s.notInstalled),
            overflow: TextOverflow.ellipsis,
            style: context.text.labelSmall?.copyWith(color: _toolColor(t, tool)),
          ),
        ),
      ],
    );
    return PlanCard(
      key: const ValueKey('env-isolation'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.isolation, style: context.text.titleMedium),
              TagChip(
                s.tierLabel(iso.tier),
                key: ValueKey('iso-tier-${iso.tier}'),
                bg: iso.container ? t.primarySoft : t.raised,
                fg: iso.container ? t.onPrimarySoft : t.text,
              ),
              if (iso.source.isNotEmpty)
                Text(s.isolationSource(iso.source), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            ],
          ),
          if (iso.reason.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(
              iso.reason,
              textDirection: directionOf(iso.reason, Directionality.of(context)),
              style: context.text.bodySmall,
            ),
          ],
          const SizedBox(height: NasaqSpace.s1),
          Text(s.tierLead(iso.tier), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: NasaqSpace.s2),
          Row(
            children: [
              NasaqIcon('shield', size: 14, color: t.info),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(s.neverLowers, style: context.text.labelSmall?.copyWith(color: t.info)),
              ),
            ],
          ),
          if (c != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            runtime('docker', 'Docker', c.docker),
            const SizedBox(height: 2),
            runtime('podman', 'Podman', c.podman),
            if (c.wsl.applicable) ...[
              const SizedBox(height: 2),
              Row(
                key: const ValueKey('iso-wsl'),
                children: [
                  NasaqIcon(
                    c.wsl.available ? 'check' : 'close',
                    size: 14,
                    color: c.wsl.available ? t.success : t.textMuted,
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  Text(c.wsl.version == null ? 'WSL' : 'WSL${c.wsl.version}', style: context.text.labelMedium),
                  const SizedBox(width: NasaqSpace.s2),
                  Flexible(child: MonoText(c.wsl.distros.isEmpty ? s.noDistros : c.wsl.distros.join(', '), size: 12)),
                ],
              ),
            ],
            if (model.detection!.sandbox.isNotEmpty) ...[
              const SizedBox(height: 2),
              Text(
                s.sandboxState(model.detection!.sandbox),
                style: context.text.labelSmall?.copyWith(color: t.textMuted),
              ),
            ],
          ],
          if (options.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s3),
            ToneBox(
              key: const ValueKey('env-options'),
              bg: t.warningSoft,
              fg: t.warning,
              title: s.isolationBlockedTitle,
              children: [
                Text(s.isolationBlockedLead, style: context.text.bodySmall?.copyWith(color: t.text)),
                const SizedBox(height: NasaqSpace.s2),
                for (final o in options) _option(context, o, family),
              ],
            ),
          ],
          if (refused != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(refused.error!, key: const ValueKey('iso-error'), danger: !refused.notAllowed),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: iso.container
                ? TextButton(
                    key: const ValueKey('iso-use-host'),
                    onPressed: busy ? null : () => switchToHost(context, model),
                    child: Text(s.useHostTier),
                  )
                : OutlinedButton(
                    key: const ValueKey('iso-use-container'),
                    onPressed: busy ? null : () => model.setIsolation('container'),
                    child: Text(s.useContainerTier),
                  ),
          ),
        ],
      ),
    );
  }

  Widget _option(BuildContext context, EnvOption o, String family) {
    final s = context.s;
    final t = context.tokens;
    final label = o.label.isEmpty ? s.envOptionLabel(o.id) : o.label;
    final cmd = o.engineCommand;
    return Padding(
      key: ValueKey('env-option-${o.id}'),
      padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (o.guide != null) ...[
            Text(label, style: context.text.labelMedium?.copyWith(color: t.text)),
            const SizedBox(height: NasaqSpace.s1),
            GuideBlock(guide: o.guide!, id: 'option-${o.id}', family: family),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: TextButton(
                key: ValueKey('env-option-${o.id}-replan'),
                onPressed: model.planning ? null : () => model.makePlan(),
                child: Text(s.planAgain),
              ),
            ),
          ] else
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: OutlinedButton(
                key: ValueKey('env-option-${o.id}-run'),
                style: o.id == 'cancel' ? OutlinedButton.styleFrom(foregroundColor: t.danger) : null,
                onPressed: cmd == null
                    ? null
                    : () => switch (cmd.cmd) {
                        'set_isolation' when cmd.fields['tier'] == 'host' => switchToHost(context, model),
                        'decide_env_gate' when cmd.fields['decision'] == 'cancel' => cancelEnvSetup(context, model),
                        _ => model.runOption(o),
                      },
                child: Text(label),
              ),
            ),
        ],
      ),
    );
  }

  Color _toolColor(NasaqTokens t, EnvContainerTool tool) =>
      tool.running ? t.success : (tool.found ? t.warning : t.textMuted);
}

/// What detection found: the system, each runtime and tool with its version and whether NASAQ
/// manages it, and when. Detection never installs or starts anything.
class EnvDetectionCard extends StatelessWidget {
  const EnvDetectionCard({super.key, required this.model});
  final EnvModel model;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final d = model.detection;
    final drift = model.drift;
    return PlanCard(
      key: const ValueKey('env-detection'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(child: Text(s.detectedTitle, style: context.text.titleMedium)),
              if (d != null && d.detectedUnix > 0)
                Text(agoUnix(context, d.detectedUnix), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          if (d == null && model.detectError == null)
            Text(s.detecting, style: context.text.bodySmall?.copyWith(color: t.textMuted))
          else if (d == null)
            InlineNote(model.detectError!)
          else ...[
            MonoText(
              [d.os.family, d.os.version, d.os.arch].where((x) => x.isNotEmpty).join(' · '),
              key: const ValueKey('env-os'),
              size: 12,
              color: t.textMuted,
            ),
            const SizedBox(height: NasaqSpace.s2),
            Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              children: [for (final tool in d.tools) _ToolChip(tool)],
            ),
          ],
          if (drift != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            if (!drift.locked)
              Text(s.noLockYet, key: const ValueKey('env-drift'), style: context.text.bodySmall)
            else if (drift.ok)
              Text(
                s.noDrift,
                key: const ValueKey('env-drift'),
                style: context.text.bodySmall?.copyWith(color: t.success),
              )
            else
              ToneBox(
                key: const ValueKey('env-drift'),
                bg: t.warningSoft,
                fg: t.warning,
                title: s.driftTitle(drift.items.length),
                children: [
                  for (final i in drift.items)
                    Row(
                      children: [
                        Text('${s.driftKind(i.kind)} ', style: context.text.labelSmall),
                        Flexible(
                          child: MonoText(
                            [
                              i.what,
                              if (i.lock != null || i.now != null) '${i.lock ?? '—'} → ${i.now ?? '—'}',
                            ].join('  '),
                            size: 12,
                          ),
                        ),
                      ],
                    ),
                ],
              ),
          ],
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            children: [
              TextButton.icon(
                key: const ValueKey('env-detect'),
                onPressed: model.detecting ? null : model.detect,
                icon: model.detecting
                    ? const NasaqMark(size: 14, loading: true)
                    : NasaqIcon('search', size: 14, color: t.text),
                label: Text(s.detectAgain),
              ),
              TextButton(
                key: const ValueKey('env-check-drift'),
                onPressed: model.checkDrift,
                child: Text(s.checkDrift),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// One detected tool: its id and version in Mono, and whether it is NASAQ's (managed), the
/// system's, or missing.
class _ToolChip extends StatelessWidget {
  const _ToolChip(this.tool);
  final EnvTool tool;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final (bg, fg) = switch (tool.source) {
      'managed' => (t.primarySoft, t.onPrimarySoft),
      'system' => (t.raised, t.text),
      _ => (t.sunken, t.textSubtle),
    };
    return Tooltip(
      message: [s.toolSource(tool.source), ?tool.raw, ?tool.path].join('\n'),
      child: Container(
        key: ValueKey('env-tool-${tool.id}'),
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 2),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(NasaqRadius.pill),
          border: Border.all(color: tool.found ? t.border : t.border.withValues(alpha: 0)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            MonoText(tool.found ? '${tool.id} ${tool.version ?? ''}'.trim() : tool.id, size: 12, color: fg),
            const SizedBox(width: NasaqSpace.s1),
            Text(s.toolSourceShort(tool.source), style: context.text.labelSmall?.copyWith(color: fg)),
          ],
        ),
      ),
    );
  }
}

/// The readiness report: each requirement with its status and evidence, and whether the project is
/// ready (every item ok or waived).
class EnvReadinessCard extends StatelessWidget {
  const EnvReadinessCard({super.key, required this.report, this.current = true, this.onSelect});
  final ReadinessReport report;

  /// Whether it is for the current plan.
  final bool current;
  final ValueChanged<String>? onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = report;
    return PlanCard(
      key: const ValueKey('env-readiness'),
      tone: r.ready && current ? t.success : null,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.readinessTitle(r.n), style: context.text.titleMedium),
              TagChip(
                r.ready ? s.readyLabel : s.notReadyLabel,
                key: ValueKey(r.ready ? 'readiness-ready' : 'readiness-not-ready'),
                bg: r.ready ? t.successSoft : t.warningSoft,
                fg: r.ready ? t.success : t.warning,
              ),
              if (!current) Text(s.readinessOlder, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
              if (r.path.isNotEmpty) MonoText(r.path, size: 11, color: t.textSubtle),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          for (final i in r.items)
            InkWell(
              key: ValueKey('readiness-${i.requirement}'),
              onTap: onSelect == null ? null : () => onSelect!(i.requirement),
              borderRadius: BorderRadius.circular(NasaqRadius.sm),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 3),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox(
                      width: 88,
                      child: Align(alignment: AlignmentDirectional.centerStart, child: _status(context, i.status)),
                    ),
                    SizedBox(
                      width: 200,
                      child: MonoText(
                        i.want == null ? i.requirement : '${i.requirement} ${i.want}',
                        size: 12,
                        maxLines: 1,
                        weight: FontWeight.w500,
                      ),
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(child: MonoText(i.evidence, size: 12, color: t.textMuted, maxLines: 2)),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _status(BuildContext context, String status) {
    final t = context.tokens;
    final (bg, fg) = switch (status) {
      'ok' => (t.successSoft, t.success),
      'waived' => (t.raised, t.textMuted),
      'failed' => (t.dangerSoft, t.danger),
      _ => (t.warningSoft, t.warning),
    };
    return TagChip(context.s.readinessStatus(status), bg: bg, fg: fg);
  }
}
