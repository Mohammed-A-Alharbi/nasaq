import 'dart:convert';

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;

/// A field's value for display: lists joined, objects as compact JSON, nothing as a dash.
String planValueText(Object? v) {
  if (v == null) return '—';
  if (v is String) return v.isEmpty ? '""' : v;
  if (v is num || v is bool) return '$v';
  if (v is List) {
    if (v.isEmpty) return '[]';
    if (v.every((e) => e is! Map && e is! List)) return v.join(', ');
    return jsonEncode(v);
  }
  return jsonEncode(v);
}

/// A node type (`pillar`, `feature`, `story`, `brick`, `project`) as a chip.
class PlanTypeChip extends StatelessWidget {
  const PlanTypeChip(this.type, {super.key, this.asas = false});
  final String type;
  final bool asas;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    if (asas) return TagChip(context.s.asasLabel, bg: t.primarySoft, fg: t.onPrimarySoft);
    return TagChip(context.s.nodeType(type), bg: t.raised, fg: t.textMuted);
  }
}

/// A brick's kind (`code`, `test`…), in Mono since it is a value from the plan file.
class BrickKindChip extends StatelessWidget {
  const BrickKindChip(this.kind, {super.key});
  final String kind;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    if (kind.isEmpty) return const SizedBox.shrink();
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.pill),
        border: Border.all(color: t.border),
      ),
      child: Text(kind, style: context.mono(color: t.textMuted, size: 11)),
    );
  }
}

/// A brick's risk, coloured and worded.
class PlanRiskChip extends StatelessWidget {
  const PlanRiskChip(this.risk, {super.key});
  final String risk;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    if (risk.isEmpty) return const SizedBox.shrink();
    final (bg, fg) = switch (risk) {
      'critical' || 'high' => (t.dangerSoft, t.danger),
      'medium' => (t.warningSoft, t.warning),
      _ => (t.raised, t.textMuted),
    };
    return TagChip(context.s.planRiskLabel(risk), key: ValueKey('risk-$risk'), bg: bg, fg: fg);
  }
}

/// A brick's human gates (`review`, `approve_before`…); nothing for `none`.
class HumanGateChips extends StatelessWidget {
  const HumanGateChips(this.gates, {super.key});
  final List<String> gates;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final shown = gates.where((g) => g != 'none').toList();
    if (shown.isEmpty) return TagChip(context.s.humanGate('none'), bg: t.raised, fg: t.textSubtle);
    return Wrap(
      spacing: NasaqSpace.s1,
      runSpacing: NasaqSpace.s1,
      children: [for (final g in shown) TagChip(context.s.humanGate(g), bg: t.infoSoft, fg: t.info)],
    );
  }
}

/// A node's status, with an icon as well as a colour.
class NodeStatusChip extends StatelessWidget {
  const NodeStatusChip(this.status, {super.key});
  final String status;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg, icon) = switch (status) {
      'done' => (t.successSoft, t.success, 'check'),
      'ready' => (t.infoSoft, t.info, 'check'),
      'blocked' || 'rework' => (t.warningSoft, t.warning, 'warning'),
      'dispatched' || 'building' || 'verifying' || 'in_review' || 'integrating' => (t.infoSoft, t.info, 'runs'),
      'superseded' || 'skipped' => (t.raised, t.textSubtle, 'minus'),
      _ => (t.raised, t.textMuted, 'edit'),
    };
    return Container(
      key: ValueKey('node-status-$status'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(icon, size: 11, color: fg),
          const SizedBox(width: 3),
          Text(context.s.nodeStatus(status), style: context.text.labelSmall?.copyWith(color: fg)),
        ],
      ),
    );
  }
}

/// Error and warning counts as small badges (nothing when both are zero).
class FindingBadges extends StatelessWidget {
  const FindingBadges({super.key, required this.findings, this.code = ''});
  final List<PlanFinding> findings;

  /// The node they belong to, for keys.
  final String code;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final errors = findings.where((f) => f.isError).length;
    final warnings = findings.length - errors;
    if (errors == 0 && warnings == 0) return const SizedBox.shrink();
    Widget badge(String key, String icon, int n, Color bg, Color fg, String tip) => Tooltip(
      message: tip,
      child: Container(
        key: ValueKey(key),
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
        decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            NasaqIcon(icon, size: 11, color: fg),
            const SizedBox(width: 2),
            Text('$n', style: context.text.labelSmall?.copyWith(color: fg)),
          ],
        ),
      ),
    );
    final s = context.s;
    final tip = findings.map((f) => '${f.rule}: ${f.message}').join('\n');
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (errors > 0) badge('errors-$code', 'error', errors, t.dangerSoft, t.danger, '${s.errorCount(errors)}\n$tip'),
        if (errors > 0 && warnings > 0) const SizedBox(width: 3),
        if (warnings > 0)
          badge('warnings-$code', 'warning', warnings, t.warningSoft, t.warning, '${s.warningCount(warnings)}\n$tip'),
      ],
    );
  }
}

/// One validator finding: the rule in Mono, the node, and the message.
class FindingRow extends StatelessWidget {
  const FindingRow(this.finding, {super.key, this.onTapNode});
  final PlanFinding finding;
  final ValueChanged<String>? onTapNode;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final f = finding;
    final c = f.isError ? t.danger : t.warning;
    final node = f.node;
    return Padding(
      key: ValueKey('finding-${f.rule}-${node ?? ''}'),
      padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s1),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: NasaqIcon(f.isError ? 'error' : 'warning', size: 14, color: c),
          ),
          const SizedBox(width: NasaqSpace.s2),
          Text(
            f.rule,
            style: context.mono(color: c, size: 12, weight: FontWeight.w500),
          ),
          if (node != null) ...[
            const SizedBox(width: NasaqSpace.s2),
            InkWell(
              onTap: onTapNode == null ? null : () => onTapNode!(node),
              child: Text(node, style: context.mono(color: t.textMuted, size: 12)),
            ),
          ],
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Text(
              f.hard ? '${f.message} · ${context.s.splitBrick}' : f.message,
              textDirection: directionOf(f.message, Directionality.of(context)),
              style: context.text.bodySmall?.copyWith(color: t.text),
            ),
          ),
        ],
      ),
    );
  }
}

/// The validator's verdict on a revision: *Valid* or *Draft*, with the error and warning counts.
class ValidatorSummary extends StatelessWidget {
  const ValidatorSummary({super.key, required this.state, required this.errors, required this.warnings});
  final String state;
  final int errors, warnings;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final draft = state == 'draft' || errors > 0;
    final (bg, fg, icon) = draft
        ? (t.dangerSoft, t.danger, 'error')
        : warnings > 0
        ? (t.warningSoft, t.warning, 'warning')
        : (t.successSoft, t.success, 'check');
    return Container(
      key: ValueKey('validator-${draft ? 'draft' : 'valid'}'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(icon, size: 12, color: fg),
          const SizedBox(width: NasaqSpace.s1),
          Flexible(
            child: Text(
              s.validatorStatus(draft, errors, warnings),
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

/// A pipeline gate's status as a chip (`awaiting` in the warning colour): G1 unless [gate] says.
class GateStatusChip extends StatelessWidget {
  const GateStatusChip(this.status, {super.key, this.auto = false, this.gate = 'G1'});
  final String status;
  final bool auto;
  final String gate;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg, icon) = switch (status) {
      'awaiting' => (t.warningSoft, t.warning, 'help'),
      'approved' => (t.successSoft, t.success, 'check'),
      'sent_back' => (t.warningSoft, t.warning, 'arrow-right'),
      'cancelled' => (t.dangerSoft, t.danger, 'close'),
      _ => (t.raised, t.textMuted, 'clock'),
    };
    return Container(
      key: ValueKey(gate == 'G1' ? 'gate-status-$status' : '${gate.toLowerCase()}-status-$status'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            gate,
            style: context.mono(color: fg, size: 11, weight: FontWeight.w500),
          ),
          const SizedBox(width: NasaqSpace.s1),
          NasaqIcon(icon, size: 11, color: fg),
          const SizedBox(width: 3),
          Flexible(
            child: Text(
              context.s.gateStatus(status, auto: auto),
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

/// The colours a diff mark (`added`, `changed`, `moved`, `superseded`) is drawn in.
(Color bg, Color fg) diffMarkColors(NasaqTokens t, String mark) => switch (mark) {
  'added' => (t.successSoft, t.success),
  'superseded' => (t.dangerSoft, t.danger),
  _ => (t.warningSoft, t.warning),
};

/// What a diff changes: added, changed (field by field, before → after), moved and superseded
/// nodes, and the project block and cycles. Codes and values stay in Mono, left to right.
class PlanDiffView extends StatelessWidget {
  const PlanDiffView({super.key, required this.diff, this.plan, this.onTapNode});
  final PlanDiff diff;

  /// The plan the codes are looked up in for titles.
  final MimarPlan? plan;
  final ValueChanged<String>? onTapNode;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    if (diff.isEmpty) return Text(s.diffEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    String titleOf(String code) => plan?.node(code)?.title ?? '';
    Widget head(String mark, String label, int n) {
      final (bg, fg) = diffMarkColors(t, mark);
      return Padding(
        padding: const EdgeInsets.only(top: NasaqSpace.s3, bottom: NasaqSpace.s1),
        child: Row(
          children: [
            TagChip(label, bg: bg, fg: fg),
            const SizedBox(width: NasaqSpace.s2),
            Text('$n', style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ],
        ),
      );
    }

    Widget nodeLine(String code, String title, {String? trailing, String mark = 'changed'}) => InkWell(
      key: ValueKey('diff-$mark-$code'),
      onTap: onTapNode == null ? null : () => onTapNode!(code),
      borderRadius: BorderRadius.circular(NasaqRadius.xs),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(code, style: context.mono(size: 12, weight: FontWeight.w500)),
            const SizedBox(width: NasaqSpace.s2),
            Expanded(
              child: Text(
                trailing == null || trailing.isEmpty ? title : (title.isEmpty ? trailing : '$title · $trailing'),
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                textDirection: directionOf(title, Directionality.of(context)),
                style: context.text.bodySmall?.copyWith(color: t.text),
              ),
            ),
          ],
        ),
      ),
    );

    Widget field(PlanFieldChange f) => Padding(
      padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s4, top: 2, bottom: 2),
      child: Directionality(
        textDirection: TextDirection.ltr,
        child: Container(
          padding: const EdgeInsets.all(NasaqSpace.s2),
          decoration: BoxDecoration(
            color: t.sunken,
            borderRadius: BorderRadius.circular(NasaqRadius.xs),
            border: Border.all(color: t.border),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                f.field,
                style: context.mono(color: t.textMuted, size: 11, weight: FontWeight.w500),
              ),
              Text('− ${planValueText(f.from)}', style: context.mono(color: t.danger, size: 12)),
              Text('+ ${planValueText(f.to)}', style: context.mono(color: t.success, size: 12)),
            ],
          ),
        ),
      ),
    );

    return Column(
      key: const ValueKey('plan-diff'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (diff.added.isNotEmpty) ...[
          head('added', s.diffAdded, diff.added.length),
          for (final a in diff.added)
            nodeLine(
              a.code,
              a.title,
              mark: 'added',
              trailing: '${s.nodeType(a.type)}${a.parent == null ? '' : ' · ${s.under(a.parent!)}'}',
            ),
        ],
        if (diff.changed.isNotEmpty) ...[
          head('changed', s.diffChanged, diff.changed.length),
          for (final c in diff.changed) ...[nodeLine(c.code, titleOf(c.code)), for (final f in c.fields) field(f)],
        ],
        if (diff.moved.isNotEmpty) ...[
          head('moved', s.diffMoved, diff.moved.length),
          for (final m in diff.moved)
            nodeLine(m.code, titleOf(m.code), mark: 'moved', trailing: '${m.from ?? '—'} → ${m.to ?? '—'}'),
        ],
        if (diff.superseded.isNotEmpty) ...[
          head('superseded', s.diffSuperseded, diff.superseded.length),
          for (final x in diff.superseded) nodeLine(x.code, titleOf(x.code), mark: 'superseded', trailing: x.reason),
        ],
        if (diff.other.isNotEmpty) ...[
          head('changed', s.diffProject, diff.other.length),
          for (final f in diff.other) field(f),
        ],
      ],
    );
  }
}

/// A titled list of short texts (assumptions, constraints…), or a line saying there are none.
class PlanTextList extends StatelessWidget {
  const PlanTextList({super.key, required this.items, this.empty, this.mono = false});
  final List<String> items;
  final String? empty;
  final bool mono;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    if (items.isEmpty) {
      return Text(empty ?? context.s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle));
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final i in items)
          Padding(
            padding: const EdgeInsets.only(bottom: 2),
            child: mono
                ? Directionality(
                    textDirection: TextDirection.ltr,
                    child: Text(i, style: context.mono(size: 12)),
                  )
                : Text(
                    '• $i',
                    textDirection: directionOf(i, Directionality.of(context)),
                    style: context.text.bodySmall?.copyWith(color: t.text),
                  ),
          ),
      ],
    );
  }
}
