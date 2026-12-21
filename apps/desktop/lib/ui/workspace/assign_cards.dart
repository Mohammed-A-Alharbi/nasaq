import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/assign_model.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'assign_widgets.dart';
import 'capabilities_view.dart' show TagChip;
import 'intake_widgets.dart' show InlineNote;
import 'plan_view.dart' show PlanCard;

/// The budget: the estimate against the cap (and where the cap comes from), per wave and per
/// route, bricks without a price or over the per-brick cap; when over, each option the engine
/// offers with its new estimate and what it changes, and a button to apply it (or to raise the cap).
class BudgetCard extends StatefulWidget {
  const BudgetCard({super.key, required this.model, required this.plus, this.onSelect, this.readOnly = false});
  final AssignModel model;
  final MimarPlus plus;
  final ValueChanged<String>? onSelect;
  final bool readOnly;

  @override
  State<BudgetCard> createState() => _BudgetCardState();
}

class _BudgetCardState extends State<BudgetCard> {
  bool? _details;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final p = widget.plus;
    final b = p.budget;
    final est = b.estimatedUsd ?? 0;
    final details = _details ?? b.over;
    final routes = <String, double>{};
    for (final a in p.assignments.values) {
      final c = a.estimate.aiCostUsd;
      if (c == null) continue;
      final r = a.human ? 'human' : (a.model.route ?? 'human');
      routes[r] = (routes[r] ?? 0) + c;
    }
    final max = [est, b.capUsd ?? 0].fold(0.0, (a, x) => x > a ? x : a);
    Widget line(String key, Widget label, double v) => Padding(
      key: ValueKey(key),
      padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
      child: Row(
        children: [
          SizedBox(width: 96, child: label),
          Expanded(
            child: CostBar(value: v, cap: max == 0 ? null : max, height: 4),
          ),
          const SizedBox(width: NasaqSpace.s2),
          SizedBox(
            width: 64,
            child: Text(
              s.usd(v),
              textAlign: TextAlign.end,
              style: context.text.labelSmall?.copyWith(color: t.text),
            ),
          ),
        ],
      ),
    );
    return PlanCard(
      key: const ValueKey('budget-card'),
      tone: b.over ? t.danger : null,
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
                    Text(s.budgetTitle, style: context.text.titleMedium),
                    if (b.capUsd != null)
                      TagChip(
                        b.over ? s.overBudget : s.withinBudget,
                        key: ValueKey(b.over ? 'budget-over' : 'budget-within'),
                        bg: b.over ? t.dangerSoft : t.successSoft,
                        fg: b.over ? t.danger : t.success,
                      ),
                  ],
                ),
              ),
              TextButton(
                key: const ValueKey('budget-details'),
                onPressed: () => setState(() => _details = !details),
                child: Text(details ? s.hideDetails : s.showDetails),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Row(
            crossAxisAlignment: CrossAxisAlignment.baseline,
            textBaseline: TextBaseline.alphabetic,
            children: [
              Text(
                s.costVsCap(b.estimatedUsd, b.capUsd, complete: b.complete),
                key: const ValueKey('budget-total'),
                style: context.text.titleSmall?.copyWith(color: b.over ? t.danger : t.text),
              ),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(
                  s.capSource(b.capSource),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: context.text.labelSmall?.copyWith(color: t.textMuted),
                ),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          CostBar(value: est, cap: b.capUsd),
          if (b.unpriced.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.unpricedNote(b.unpriced.join(', ')), danger: false),
          ],
          if (b.overBrickCap.isNotEmpty && b.perBrickCapUsd != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.overBrickCapNote(b.perBrickCapUsd!, b.overBrickCap.join(', ')), danger: false),
          ],
          if (details) ...[
            const SizedBox(height: NasaqSpace.s3),
            Text(s.perWave, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s1),
            for (final w in p.waves)
              line(
                'budget-wave-${w.id}',
                Text(w.id, style: context.mono(size: 12, color: w.foundation ? t.onPrimarySoft : t.text)),
                p.costOf(w.bricks) ?? 0,
              ),
            const SizedBox(height: NasaqSpace.s2),
            Text(s.perRoute, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s1),
            for (final r in [...assignRoutes, 'human'])
              if (routes.containsKey(r))
                line(
                  'budget-route-$r',
                  Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: RouteChip(r == 'human' ? null : r, human: r == 'human'),
                  ),
                  routes[r]!,
                ),
            if (b.reviewMin != null) ...[
              const SizedBox(height: NasaqSpace.s2),
              Text(
                s.reviewLoad(b.reviewMin!, b.reviewCapacityMin),
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
            ],
          ],
          if (b.over && b.options.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s3),
            Text(s.budgetOptionsTitle, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s1),
            Text(s.budgetOptionsLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            for (final o in b.options) ...[const SizedBox(height: NasaqSpace.s2), _option(context, o)],
          ],
          for (final e in widget.model.results.entries)
            if (e.key.startsWith('option:') && !e.value.ok && widget.model.choosing == null) ...[
              const SizedBox(height: NasaqSpace.s2),
              InlineNote(
                e.value.conflict ? s.assignConflict : (e.value.error ?? ''),
                key: ValueKey('option-error-${e.key}'),
              ),
            ],
        ],
      ),
    );
  }

  Widget _option(BuildContext context, BudgetOption o) {
    final s = context.s;
    final t = context.tokens;
    final m = widget.model;
    final busy = m.choosing == o.id;
    final staged = m.stagedOption == o.id;
    final raise = o.kind == 'raise_cap';
    return Container(
      key: ValueKey('budget-option-${o.id}'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: staged ? t.focus : t.border, width: staged ? 2 : 1),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(
                o.id,
                style: context.mono(size: 12, weight: FontWeight.w500, color: t.textMuted),
              ),
              TagChip(s.optionKind(o.kind), bg: t.raised, fg: t.text),
              TagChip(
                o.withinCap ? s.withinCap : s.stillOver,
                bg: o.withinCap ? t.successSoft : t.warningSoft,
                fg: o.withinCap ? t.success : t.warning,
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            o.summary,
            textDirection: directionOf(o.summary, Directionality.of(context)),
            style: context.text.bodyMedium,
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            s.optionEstimate(o.estimatedUsd, o.savesUsd, o.capUsd),
            key: ValueKey('option-estimate-${o.id}'),
            style: context.text.labelMedium?.copyWith(color: t.text),
          ),
          for (final c in o.changes)
            InkWell(
              key: ValueKey('option-change-${o.id}-${c.brick}'),
              onTap: widget.onSelect == null ? null : () => widget.onSelect!(c.brick),
              child: Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Directionality(
                  textDirection: TextDirection.ltr,
                  child: Text(
                    '${c.brick}  ${c.fromRoute ?? '—'} → ${c.toRoute ?? '—'}'
                    '${c.toModel == null ? '' : '  (${shortModel(c.toModel!)})'}'
                    '${c.savesUsd == null ? '' : '  −${s.usd(c.savesUsd!)}'}',
                    style: context.mono(size: 12),
                  ),
                ),
              ),
            ),
          if (o.defer.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Text(
                s.optionDefers(o.defer.join(', ')),
                key: ValueKey('option-defer-${o.id}'),
                style: context.text.bodySmall?.copyWith(color: t.text),
              ),
            ),
          if (!widget.readOnly) ...[
            const SizedBox(height: NasaqSpace.s2),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: OutlinedButton.icon(
                key: ValueKey('apply-option-${o.id}'),
                onPressed: busy || m.choosing != null || staged ? null : () => m.choose(o.id),
                icon: busy
                    ? const NasaqMark(size: 16, loading: true)
                    : NasaqIcon(raise ? 'wallet' : 'check', size: 14, color: t.text),
                label: Text(
                  staged
                      ? s.optionKept
                      : m.staging
                      ? s.keepOption
                      : raise && o.capUsd != null
                      ? s.raiseCapTo(o.capUsd!)
                      : s.applyOption,
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// What Stage 3 will set up (isolation, runtimes, tools, Hiraf, MCP servers, connections, services,
/// ports), connections still to make, and the bricks that can't be assigned with what would fix each.
class NeedsCard extends StatelessWidget {
  const NeedsCard({
    super.key,
    required this.plus,
    required this.onAction,
    required this.onConnect,
    this.onSelect,
    this.busy = const {},
  });
  final MimarPlus plus;

  /// Runs an unassignable item's action.
  final void Function(Unassignable item, AssignAction action) onAction;

  /// Opens where connection [id] is set up.
  final ValueChanged<String> onConnect;
  final ValueChanged<String>? onSelect;

  /// The bricks an action is running for.
  final Set<String> busy;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = plus.requirements;
    Widget row(String key, String label, Widget value) => Padding(
      key: ValueKey('req-$key'),
      padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 132,
            child: Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ),
          Expanded(child: value),
        ],
      ),
    );
    final none = Text(s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle));
    return PlanCard(
      key: const ValueKey('needs-card'),
      tone: plus.unassignable.isNotEmpty ? t.danger : null,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (plus.sendBack != null) ...[
            Container(
              key: const ValueKey('assign-sent-back'),
              padding: const EdgeInsets.all(NasaqSpace.s3),
              decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
              child: Text(
                s.sentBackToPlanner(plus.sendBack!.reason),
                style: context.text.bodySmall?.copyWith(color: t.text),
              ),
            ),
            const SizedBox(height: NasaqSpace.s3),
          ],
          if (plus.unassignable.isNotEmpty) ...[
            Row(
              children: [
                NasaqIcon('warning', size: 16, color: t.danger),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(child: Text(s.unassignableTitle(plus.unassignable.length), style: context.text.titleMedium)),
              ],
            ),
            const SizedBox(height: NasaqSpace.s1),
            Text(s.unassignableLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            for (final u in plus.unassignable) _item(context, u),
            const SizedBox(height: NasaqSpace.s4),
          ],
          Text(s.requirementsTitle, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s1),
          Text(s.requirementsLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: NasaqSpace.s3),
          row(
            'isolation',
            s.reqIsolation,
            Text(
              [s.isolationName(r.isolation), if (r.isolationReason.isNotEmpty) r.isolationReason].join(' · '),
              style: context.text.bodySmall,
            ),
          ),
          row(
            'runtimes',
            s.reqRuntimes,
            r.runtimes.isEmpty
                ? none
                : AssignTagChips(items: [for (final e in r.runtimes.entries) '${e.key} ${e.value}'], icon: 'code'),
          ),
          row(
            'tools',
            s.reqSystemTools,
            r.systemTools.isEmpty ? none : AssignTagChips(items: r.systemTools, icon: 'terminal'),
          ),
          row('hiraf', s.fieldHiraf, r.hiraf.isEmpty ? none : AssignTagChips(items: r.hiraf, icon: 'sparkle')),
          row('mcp', s.fieldMcp, r.mcpServers.isEmpty ? none : AssignTagChips(items: r.mcpServers, icon: 'link')),
          row(
            'connections',
            s.fieldConnections,
            r.connections.isEmpty
                ? none
                : Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      AssignTagChips(items: r.connections, icon: 'globe', highlight: r.toConnect.toSet()),
                      for (final c in r.toConnect)
                        Padding(
                          padding: const EdgeInsets.only(top: NasaqSpace.s1),
                          child: Wrap(
                            crossAxisAlignment: WrapCrossAlignment.center,
                            children: [
                              Text(s.toConnectNote(c), style: context.text.bodySmall?.copyWith(color: t.warning)),
                              TextButton(
                                key: ValueKey('connect-$c'),
                                onPressed: () => onConnect(c),
                                child: Text(s.connectService(c)),
                              ),
                            ],
                          ),
                        ),
                    ],
                  ),
          ),
          if (r.services.isNotEmpty) row('services', s.reqServices, AssignTagChips(items: r.services, icon: 'sandbox')),
          if (r.ports.isNotEmpty) row('ports', s.reqPorts, AssignTagChips(items: r.ports, icon: 'globe')),
          if (plus.warnings.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            for (final w in plus.warnings)
              Padding(
                padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
                child: InlineNote(w, danger: false),
              ),
          ],
        ],
      ),
    );
  }

  Widget _item(BuildContext context, Unassignable u) {
    final s = context.s;
    final t = context.tokens;
    final running = busy.contains(u.brick);
    return Container(
      key: ValueKey('unassignable-${u.brick}'),
      margin: const EdgeInsets.only(top: NasaqSpace.s2),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(color: t.dangerSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              InkWell(
                onTap: onSelect == null ? null : () => onSelect!(u.brick),
                child: Text(u.brick, style: context.mono(size: 12, weight: FontWeight.w500)),
              ),
              const SizedBox(width: NasaqSpace.s2),
              TagChip(s.problemLabel(u.problem), bg: t.surface, fg: t.danger),
              if (running) ...[const SizedBox(width: NasaqSpace.s2), const NasaqMark(size: 14, loading: true)],
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            u.reason,
            textDirection: directionOf(u.reason, Directionality.of(context)),
            style: context.text.bodySmall,
          ),
          if (u.sendsBack)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: Text(s.problemSendsBack, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
            ),
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              for (final a in u.actions)
                OutlinedButton.icon(
                  key: ValueKey('action-${u.brick}-${a.kind}'),
                  onPressed: running ? null : () => onAction(u, a),
                  icon: NasaqIcon(actionIcon(a.kind), size: 14, color: t.text),
                  label: Text(a.label.isEmpty ? s.actionKind(a.kind) : a.label),
                ),
            ],
          ),
          for (final a in u.actions)
            if (a.command != null) _command(context, a.command!),
        ],
      ),
    );
  }

  Widget _command(BuildContext context, String command) {
    final t = context.tokens;
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s2),
      child: Directionality(
        textDirection: TextDirection.ltr,
        child: Container(
          padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 2, 2, 2),
          decoration: BoxDecoration(
            color: t.sunken,
            borderRadius: BorderRadius.circular(NasaqRadius.xs),
            border: Border.all(color: t.border),
          ),
          child: Row(
            children: [
              Expanded(child: Text('\$ $command', style: context.mono(size: 12))),
              IconButton(
                tooltip: context.s.copyCommand,
                visualDensity: VisualDensity.compact,
                onPressed: () => Clipboard.setData(ClipboardData(text: command)),
                icon: NasaqIcon('copy', size: 14, color: t.textMuted),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// The icon of an unassignable item's action kind.
String actionIcon(String kind) => switch (kind) {
  'install_hirfa' => 'download',
  'mark_human' => 'user',
  'add_provider' => 'key',
  'set_route' => 'route',
  'change_plan' => 'sparkle',
  'allow_cloud' => 'globe',
  _ => 'arrow-right',
};

/// Bricks whose assignment is out of date with the plan, why, and *Re-assign* for each, or the
/// assigner again for all of them (it assigns only what is stale).
class StaleCard extends StatelessWidget {
  const StaleCard({super.key, required this.model, required this.plan, required this.codes, this.onSelect});
  final AssignModel model;
  final MimarPlan? plan;
  final List<String> codes;
  final ValueChanged<String>? onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final l = model.staleList;
    return PlanCard(
      key: const ValueKey('stale-card'),
      tone: t.warning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('clock', size: 16, color: t.warning),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.staleCardTitle(codes.length), style: context.text.titleMedium)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(
            l?.planRev != null && l?.livePlanRev != null && l!.planRev != l.livePlanRev
                ? s.staleCardLeadRevs(l.planRev!, l.livePlanRev!)
                : s.staleLead,
            style: context.text.bodySmall?.copyWith(color: t.textMuted),
          ),
          for (final c in codes)
            Padding(
              key: ValueKey('stale-row-$c'),
              padding: const EdgeInsets.only(top: NasaqSpace.s2),
              child: Row(
                children: [
                  InkWell(
                    onTap: onSelect == null ? null : () => onSelect!(c),
                    child: Text(c, style: context.mono(size: 12, weight: FontWeight.w500)),
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(
                    child: Text(
                      [plan?.node(c)?.title ?? '', ...model.staleReasons(c)].where((x) => x.isNotEmpty).join(' · '),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: context.text.bodySmall,
                    ),
                  ),
                  TextButton(
                    key: ValueKey('stale-reassign-$c'),
                    onPressed: model.editing.contains(c) || model.running ? null : () => model.reassign(c),
                    child: model.editing.contains(c) ? const NasaqMark(size: 14, loading: true) : Text(s.reassignBrick),
                  ),
                ],
              ),
            ),
          if (l != null && l.removed.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(s.staleRemoved(l.removed.join(', ')), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: OutlinedButton.icon(
              key: const ValueKey('reassign-stale'),
              onPressed: model.running ? null : () => model.start(),
              icon: NasaqIcon('route', size: 16, color: t.text),
              label: Text(s.reassignStale),
            ),
          ),
        ],
      ),
    );
  }
}
