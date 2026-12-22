import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/assign_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'assign_widgets.dart';
import 'capabilities_view.dart' show TagChip;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_widgets.dart';

/// The selected brick in full: its assignment (model, fallback, escalation, pin, difficulty and its
/// factors, agent and autonomy, verifier, what it needs, worktree, estimate), the reasons, why it is
/// stale or can't be assigned, the plan brick's own fields (with a link to it in the Plan view) and
/// its history across MIMAR+ revisions. *Pin a model*, *Unpin* and *Re-assign* send one command
/// each and show what changed: only this brick should.
class AssignSidePanel extends StatefulWidget {
  const AssignSidePanel({
    super.key,
    required this.session,
    required this.plus,
    required this.code,
    required this.onSelect,
    this.onOpenInPlan,
    this.onOpenRun,
    this.readOnly = false,
    this.onMarkDiff,
  });
  final WorkspaceSession session;
  final MimarPlus plus;
  final String code;
  final ValueChanged<String> onSelect;

  /// Opens the plan brick in the Plan view.
  final ValueChanged<String>? onOpenInPlan;

  /// Opens the Run view at the brick.
  final ValueChanged<String>? onOpenRun;

  /// An older revision: nothing can be changed.
  final bool readOnly;

  /// Marks a diff's bricks on the canvas.
  final ValueChanged<AssignDiff>? onMarkDiff;

  @override
  State<AssignSidePanel> createState() => _AssignSidePanelState();
}

class _AssignSidePanelState extends State<AssignSidePanel> {
  AssignModel get model => widget.session.assign;

  Future<void> _pin() async {
    final a = widget.plus.assignments[widget.code];
    final binding = await showDialog<String>(
      context: context,
      builder: (_) => PinDialog(code: widget.code, pool: model.pool, current: a?.model.pin ?? a?.model.resolved),
    );
    if (binding == null || !mounted) return;
    final r = await model.pin(widget.code, binding);
    if (r.diff != null) widget.onMarkDiff?.call(r.diff!);
  }

  Future<void> _unpin() async {
    final r = await model.unpin(widget.code);
    if (r.diff != null) widget.onMarkDiff?.call(r.diff!);
  }

  Future<void> _reassign() async {
    final r = await model.reassign(widget.code);
    if (r.diff != null) widget.onMarkDiff?.call(r.diff!);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final code = widget.code;
    final plus = widget.plus;
    final plan = widget.session.plan.plan;
    final node = plan?.node(code);
    final a = plus.assignments[code];
    final stale = model.stale.contains(code);
    final staleWhy = model.staleReasons(code);
    final unassignable = plus.unassignableFor(code);
    final wave = plus.waveOf(code);
    final busy = model.editing.contains(code);
    final result = model.results[code];
    final frozen = node?.frozen ?? false;
    final canEdit = !widget.readOnly && !frozen && !busy;
    final title = node?.title ?? '';
    return SingleChildScrollView(
      key: ValueKey('assign-panel-$code'),
      padding: const EdgeInsets.all(NasaqSpace.s4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.brickAssignment, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
          const SizedBox(height: NasaqSpace.s1),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(code, style: context.mono(size: 15, weight: FontWeight.w500)),
              if (wave != null)
                TagChip(wave, bg: wave == 'W0' ? t.primarySoft : t.raised, fg: wave == 'W0' ? t.onPrimarySoft : t.text),
              if (a != null) DifficultyChip(a.difficulty, code: 'panel-$code'),
              if (a?.model.pin != null) PinMark(a!.model.pin!, code: 'panel-$code'),
              if (stale) StaleChip(code: 'panel-$code'),
              if (node != null) NodeStatusChip(node.status),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          if (title.isNotEmpty)
            Text(title, textDirection: directionOf(title, Directionality.of(context)), style: context.text.titleMedium),
          if ((widget.onOpenInPlan != null || widget.onOpenRun != null) && node != null)
            Wrap(
              spacing: NasaqSpace.s2,
              children: [
                if (widget.onOpenInPlan != null)
                  TextButton.icon(
                    key: const ValueKey('open-in-plan'),
                    onPressed: () => widget.onOpenInPlan!(code),
                    icon: NasaqIcon('branch', size: 14, color: t.text),
                    label: Text(s.openInPlan),
                  ),
                if (widget.onOpenRun != null && !widget.readOnly && !node.superseded)
                  TextButton.icon(
                    key: const ValueKey('open-in-run'),
                    onPressed: () => widget.onOpenRun!(code),
                    icon: NasaqIcon('play', size: 14, color: t.text),
                    label: Text(node.status == 'ready' || node.status == 'rework' ? s.buildThisBrick : s.openInRun),
                  ),
              ],
            ),
          if (frozen) ...[const SizedBox(height: NasaqSpace.s2), InlineNote(s.assignFrozen, danger: false)],
          if (stale) ...[
            const SizedBox(height: NasaqSpace.s2),
            Container(
              key: const ValueKey('panel-stale'),
              padding: const EdgeInsets.all(NasaqSpace.s3),
              decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(s.staleTitle, style: context.text.labelMedium?.copyWith(color: t.warning)),
                  const SizedBox(height: 2),
                  Text(
                    staleWhy.isEmpty ? s.staleLead : s.staleBecause(staleWhy.join('; ')),
                    style: context.text.bodySmall?.copyWith(color: t.text),
                  ),
                ],
              ),
            ),
          ],
          const SizedBox(height: NasaqSpace.s3),
          if (!widget.readOnly)
            Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              children: [
                // Re-assigning is what a stale brick needs: then it is this panel's one primary action.
                if (stale)
                  FilledButton.icon(
                    key: const ValueKey('reassign-brick'),
                    onPressed: canEdit ? _reassign : null,
                    icon: busy
                        ? const NasaqMark(size: 16, loading: true)
                        : NasaqIcon('route', size: 14, color: context.colors.onPrimary),
                    label: Text(s.reassignBrick),
                  )
                else
                  OutlinedButton.icon(
                    key: const ValueKey('reassign-brick'),
                    onPressed: canEdit ? _reassign : null,
                    icon: busy
                        ? const NasaqMark(size: 16, loading: true)
                        : NasaqIcon('route', size: 14, color: canEdit ? t.text : t.textSubtle),
                    label: Text(s.reassignBrick),
                  ),
                OutlinedButton.icon(
                  key: const ValueKey('pin-model'),
                  onPressed: canEdit ? _pin : null,
                  icon: NasaqIcon('pin', size: 14, color: canEdit ? t.text : t.textSubtle),
                  label: Text(a?.model.pin == null ? s.pinModel : s.changePin),
                ),
                if (a?.model.pin != null || model.stagedPins.containsKey(code))
                  TextButton(
                    key: const ValueKey('unpin-model'),
                    onPressed: canEdit ? _unpin : null,
                    child: Text(s.unpinModel),
                  ),
              ],
            ),
          if (model.staging && !widget.readOnly) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.assignStagingNote, danger: false),
          ],
          if (result != null) ...[const SizedBox(height: NasaqSpace.s3), _result(context, result)],
          if (unassignable.isNotEmpty) ...[
            _section(context, s.cantAssign),
            for (final u in unassignable)
              Padding(
                padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                child: InlineNote('${s.problemLabel(u.problem)}: ${u.reason}'),
              ),
          ],
          if (a != null) ..._assignment(context, a),
          if (node != null) ..._planFields(context, node),
          _section(context, s.history),
          _History(session: widget.session, code: code),
        ],
      ),
    );
  }

  Widget _result(BuildContext context, AssignEditResult r) {
    final s = context.s;
    final t = context.tokens;
    if (r.staged) {
      return Text(
        s.assignStaged,
        key: const ValueKey('pin-staged'),
        style: context.text.bodySmall?.copyWith(color: t.success),
      );
    }
    if (!r.ok) {
      return Container(
        key: const ValueKey('assign-edit-refused'),
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: r.notAllowed ? t.warningSoft : t.dangerSoft,
          borderRadius: BorderRadius.circular(NasaqRadius.md),
        ),
        child: InlineNote(r.conflict ? s.assignConflict : r.error ?? '', danger: !r.notAllowed),
      );
    }
    return Container(
      key: const ValueKey('assign-edit-result'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('check', size: 14, color: t.success),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.newAssignRev(r.rev ?? 0), style: context.text.labelMedium)),
              IconButton(
                tooltip: s.closeCompare,
                onPressed: () => model.clearResult(widget.code),
                icon: NasaqIcon('close', size: 14, color: t.textMuted),
              ),
            ],
          ),
          if (r.diff != null) AssignDiffView(diff: r.diff!, focus: widget.code, onTapBrick: widget.onSelect),
        ],
      ),
    );
  }

  Widget _section(BuildContext context, String title) => Padding(
    padding: const EdgeInsets.only(top: NasaqSpace.s5, bottom: NasaqSpace.s2),
    child: Text(title, style: context.text.labelMedium),
  );

  Widget _field(BuildContext context, String label, Widget value, {Key? key}) => Padding(
    key: key,
    padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(label, style: context.text.labelSmall?.copyWith(color: context.tokens.textMuted)),
        const SizedBox(height: 2),
        value,
      ],
    ),
  );

  Widget _none(BuildContext context) =>
      Text(context.s.nothing, style: context.text.bodySmall?.copyWith(color: context.tokens.textSubtle));

  Widget _list(BuildContext context, List<String> items, {bool mono = false}) =>
      items.isEmpty ? _none(context) : PlanTextList(items: items, mono: mono);

  List<Widget> _assignment(BuildContext context, BrickAssignment a) {
    final s = context.s;
    final t = context.tokens;
    final m = a.model;
    final d = a.difficulty;
    final e = a.estimate;
    Widget f(String label, Widget v, {Key? key}) => _field(context, label, v, key: key);
    return [
      _section(context, s.modelSection),
      f(
        s.fieldRoute,
        Row(
          children: [
            RouteChip(m.route, human: a.human),
            const SizedBox(width: NasaqSpace.s2),
            Expanded(child: MonoText(m.resolved ?? s.noModel, size: 12)),
          ],
        ),
      ),
      f(s.fieldFallback, _list(context, m.fallback, mono: true), key: const ValueKey('panel-fallback')),
      f(
        s.fieldEscalate,
        m.escalate.isEmpty
            ? _none(context)
            : Text(
                s.escalateLine(m.escalate.afterFailures, m.escalate.to),
                key: const ValueKey('panel-escalate'),
                style: context.text.bodySmall?.copyWith(color: t.text),
              ),
      ),
      f(s.fieldPin, m.pin == null ? Text(s.notPinned, style: context.text.bodySmall) : MonoText(m.pin!, size: 12)),
      if (m.reasons.isNotEmpty) f(s.whyThisModel, _list(context, m.reasons)),
      _section(context, s.difficultySection),
      Column(
        key: const ValueKey('panel-factors'),
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            [s.difficultyOf(d.score), if (d.base != null && d.base != d.score) s.difficultyBase(d.base!)].join(' · '),
            style: context.text.bodyMedium,
          ),
          const SizedBox(height: NasaqSpace.s2),
          for (final (k, max) in difficultyFactors)
            if (d.factors.containsKey(k))
              Padding(
                padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
                child: Row(
                  children: [
                    SizedBox(width: 120, child: Text(s.factorName(k), style: context.text.bodySmall)),
                    Expanded(
                      child: ClipRRect(
                        borderRadius: BorderRadius.circular(NasaqRadius.pill),
                        child: LinearProgressIndicator(
                          value: max == 0 ? 0 : (d.factors[k]! / max).clamp(0, 1).toDouble(),
                          minHeight: 6,
                          color: t.info,
                          backgroundColor: t.sunken,
                        ),
                      ),
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Text('${d.factors[k]}/$max', style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                  ],
                ),
              ),
          if (d.adjusted != null && d.adjusted!.by != 0)
            Text(
              s.difficultyAdjusted(d.adjusted!.by, d.adjusted!.reason),
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
        ],
      ),
      _section(context, s.agentSection),
      f(s.fieldAgent, MonoText(a.agent.isEmpty ? '—' : a.agent, size: 12)),
      if (a.autonomy != null) f(s.fieldAutonomy, Text(s.autonomyLevel(a.autonomy!), style: context.text.bodySmall)),
      f(
        s.fieldVerifier,
        a.verifier == null
            ? _none(context)
            : Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  MonoText(a.verifier!.agent, size: 12),
                  if (a.verifier!.resolved != null)
                    MonoText('${a.verifier!.route ?? ''} · ${a.verifier!.resolved}', size: 12, color: t.textMuted),
                  if (a.verifier!.differentModel)
                    Text(s.differentModel, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                ],
              ),
      ),
      f(s.fieldWorktree, Text(a.worktree ? s.worktreeYes : s.worktreeNo, style: context.text.bodySmall)),
      _section(context, s.needsSection),
      if (a.needs.isNotEmpty) f(s.fieldCapabilities, AssignTagChips(items: a.needs, icon: 'eye')),
      f(s.fieldHiraf, a.hiraf.isEmpty ? _none(context) : AssignTagChips(items: a.hiraf, icon: 'sparkle')),
      f(s.fieldTools, a.tools.isEmpty ? _none(context) : AssignTagChips(items: a.tools, icon: 'terminal')),
      f(s.fieldMcp, a.mcp.isEmpty ? _none(context) : AssignTagChips(items: a.mcp, icon: 'link')),
      f(
        s.fieldConnections,
        a.connections.isEmpty
            ? _none(context)
            : AssignTagChips(
                items: a.connections,
                icon: 'globe',
                highlight: widget.plus.requirements.toConnect.toSet(),
              ),
      ),
      _section(context, s.estimateSection),
      Text(
        s.costLine(e.aiCostUsd, e.modelUsd, e.verifierUsd),
        key: const ValueKey('panel-cost'),
        style: context.text.bodyMedium,
      ),
      if (e.inputTokens != null || e.outputTokens != null)
        Text(
          s.tokensLine(e.aiTurns, e.inputTokens, e.cachedInputTokens, e.outputTokens),
          style: context.text.bodySmall?.copyWith(color: t.textMuted),
        ),
      if (a.reasons.isNotEmpty) ...[_section(context, s.reasons), _list(context, a.reasons)],
    ];
  }

  List<Widget> _planFields(BuildContext context, PlanNode n) {
    final s = context.s;
    final t = context.tokens;
    Widget f(String label, Widget v) => _field(context, label, v);
    return [
      _section(context, s.planBrickSection),
      f(
        s.fieldKind,
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: Wrap(
            spacing: NasaqSpace.s1,
            children: [BrickKindChip(n.kind), PlanRiskChip(n.risk), HumanGateChips(n.humanGate)],
          ),
        ),
      ),
      if (n.deliverable.isNotEmpty)
        f(
          s.fieldDeliverable,
          Text(
            n.deliverable,
            textDirection: directionOf(n.deliverable, Directionality.of(context)),
            style: context.text.bodySmall,
          ),
        ),
      f(s.fieldTouches, _list(context, n.touches, mono: true)),
      f(
        s.fieldDependsOn,
        n.dependsOn.isEmpty
            ? _none(context)
            : Wrap(
                spacing: NasaqSpace.s1,
                runSpacing: NasaqSpace.s1,
                children: [
                  for (final c in n.dependsOn)
                    ActionChip(
                      key: ValueKey('adep-$c'),
                      label: Text(c, style: context.mono(size: 12)),
                      onPressed: () => widget.onSelect(c),
                    ),
                ],
              ),
      ),
      f(
        s.fieldEstimate,
        Text(
          s.estimateLong(n.estimate.reviewMin, n.estimate.aiTurns, n.estimate.humanHours, n.estimate.confidence),
          style: context.text.bodySmall?.copyWith(color: t.text),
        ),
      ),
    ];
  }
}

/// A brick's history across MIMAR+ revisions: the `assign.brick.*` events that name it, newest first.
class _History extends StatelessWidget {
  const _History({required this.session, required this.code});
  final WorkspaceSession session;
  final String code;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final events = [
      for (final e in session.events.reversed)
        if (e.kind.startsWith('assign.brick.') && '${e.payload['brick']}' == code) e,
    ];
    final revisions = session.assign.revisions ?? const <AssignRevision>[];
    if (events.isEmpty) {
      return Text(
        session.eventsLive ? s.noHistory : s.historyLoading,
        style: context.text.bodySmall?.copyWith(color: t.textSubtle),
      );
    }
    return Column(
      key: const ValueKey('assign-history'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final e in events)
          Builder(
            builder: (context) {
              final p = e.payload;
              final rev = p['rev'] is num ? (p['rev'] as num).toInt() : int.tryParse('${p['rev']}');
              final cause = revisions.where((r) => r.rev == rev).firstOrNull?.cause;
              final when = agoUnix(context, e.tsMs ~/ 1000);
              final what = switch (e.kind) {
                'assign.brick.pinned' => s.historyPinned('${p['binding'] ?? ''}'),
                'assign.brick.unpinned' => s.historyUnpinned,
                _ => s.historyAssigned('${p['route'] ?? ''}', p['model'] == null ? '' : '${p['model']}'),
              };
              return Padding(
                padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    NasaqIcon(
                      switch (e.kind) {
                        'assign.brick.pinned' => 'pin',
                        'assign.brick.unpinned' => 'minus',
                        _ => 'route',
                      },
                      size: 14,
                      color: t.textMuted,
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Text(
                            rev == null ? what : '${s.assignRevLabel(rev)} · $what',
                            style: context.text.bodySmall?.copyWith(color: t.text),
                          ),
                          if (cause != null && cause.summary.isNotEmpty)
                            Text(
                              [cause.summary, cause.by].where((x) => x.isNotEmpty).join(' · '),
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: context.text.labelSmall?.copyWith(color: t.textMuted),
                            ),
                        ],
                      ),
                    ),
                    if (when.isNotEmpty) Text(when, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
                  ],
                ),
              );
            },
          ),
      ],
    );
  }
}

/// *Pin a model*: a route, a model from the pool the engine gave (and nothing else), or a person.
class PinDialog extends StatefulWidget {
  const PinDialog({super.key, required this.code, required this.pool, this.current});
  final String code;
  final List<String> pool;
  final String? current;

  @override
  State<PinDialog> createState() => _PinDialogState();
}

class _PinDialogState extends State<PinDialog> {
  late String? _pick = widget.current;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    Widget option(String value, Widget label, {String? hint}) => RadioListTile<String>(
      key: ValueKey('pin-option-$value'),
      value: value,
      dense: true,
      contentPadding: EdgeInsets.zero,
      title: label,
      subtitle: hint == null ? null : Text(hint, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
    );
    return AlertDialog(
      title: Text(s.pinTitle(widget.code)),
      content: SizedBox(
        width: 440,
        child: SingleChildScrollView(
          child: RadioGroup<String>(
            groupValue: _pick,
            onChanged: (v) => setState(() => _pick = v),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(s.pinLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                const SizedBox(height: NasaqSpace.s3),
                Text(s.pinRoutes, style: context.text.labelMedium),
                for (final r in assignRoutes)
                  option(
                    routeBinding(r),
                    Align(alignment: AlignmentDirectional.centerStart, child: RouteChip(r)),
                    hint: s.routeHint(r),
                  ),
                const SizedBox(height: NasaqSpace.s2),
                Text(s.pinModels, style: context.text.labelMedium),
                if (widget.pool.isEmpty)
                  Text(s.poolEmpty, style: context.text.bodySmall?.copyWith(color: t.textSubtle))
                else
                  for (final m in widget.pool) option(m, MonoText(m, size: 12)),
                const SizedBox(height: NasaqSpace.s2),
                option('human', Text(s.pinHuman), hint: s.pinHumanHint),
              ],
            ),
          ),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('pin-confirm'),
          onPressed: _pick == null || _pick == widget.current ? null : () => Navigator.pop(context, _pick),
          child: Text(s.pinConfirm),
        ),
      ],
    );
  }
}
