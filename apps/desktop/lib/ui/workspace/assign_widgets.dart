import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'plan_widgets.dart' show planValueText;

/// The short name of a `provider:model` binding for small cards (`claude-opus-5-5`).
String shortModel(String model) {
  final i = model.indexOf(':');
  final m = i < 0 ? model : model.substring(i + 1);
  final slash = m.lastIndexOf('/');
  return slash < 0 ? m : m.substring(slash + 1);
}

/// The short name of an agent reference (`hirfa:core-agents/implementer@1` → `implementer`).
String shortAgent(String agent) {
  var a = agent;
  final slash = a.lastIndexOf('/');
  if (slash >= 0) a = a.substring(slash + 1);
  final at = a.indexOf('@');
  if (at >= 0) a = a.substring(0, at);
  return a.startsWith('hirfa:') ? a.substring(6) : a;
}

/// The colours a route (`fast`, `balanced`, `smart`; null for a person) is drawn in.
(Color bg, Color fg) routeColors(NasaqTokens t, String? route) => switch (route) {
  'smart' => (t.primarySoft, t.onPrimarySoft),
  'balanced' => (t.infoSoft, t.info),
  'fast' => (t.raised, t.textMuted),
  _ => (t.warningSoft, t.warning),
};

/// A brick's route as a pill, in Mono since it is a value from MIMAR+; a person when null.
class RouteChip extends StatelessWidget {
  const RouteChip(this.route, {super.key, this.human = false});
  final String? route;
  final bool human;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg) = routeColors(t, human ? null : route);
    return Container(
      key: ValueKey('route-${human ? 'human' : route ?? 'none'}'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: human || route == null
          ? Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                NasaqIcon('user', size: 11, color: fg),
                const SizedBox(width: 3),
                Flexible(
                  child: Text(
                    human ? context.s.byPerson : context.s.noModel,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: context.text.labelSmall?.copyWith(color: fg),
                  ),
                ),
              ],
            )
          : Text(
              route!,
              style: context.mono(color: fg, size: 11, weight: FontWeight.w500),
            ),
    );
  }
}

/// A brick's difficulty score (1–10) as a pill; on hover or keyboard focus it shows the factors
/// the score adds up from, and the review's change when there is one.
class DifficultyChip extends StatefulWidget {
  const DifficultyChip(this.difficulty, {super.key, this.code = ''});
  final AssignDifficulty difficulty;

  /// The brick, for keys.
  final String code;

  @override
  State<DifficultyChip> createState() => _DifficultyChipState();
}

class _DifficultyChipState extends State<DifficultyChip> {
  final _tip = GlobalKey<TooltipState>();

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final d = widget.difficulty;
    final score = d.score;
    final (bg, fg) = score >= 7
        ? (t.primarySoft, t.onPrimarySoft)
        : score >= 4
        ? (t.infoSoft, t.info)
        : (t.raised, t.textMuted);
    final lines = [
      s.difficultyOf(score),
      for (final (f, max) in difficultyFactors)
        if (d.factors.containsKey(f)) s.factorLine(f, d.factors[f]!, max),
      for (final e in d.factors.entries)
        if (!difficultyFactors.any((x) => x.$1 == e.key)) '${e.key}: ${e.value}',
      if (d.base != null) s.difficultyBase(d.base!),
      if (d.adjusted != null && d.adjusted!.by != 0) s.difficultyAdjusted(d.adjusted!.by, d.adjusted!.reason),
    ];
    return Focus(
      onFocusChange: (on) => on ? _tip.currentState?.ensureTooltipVisible() : Tooltip.dismissAllToolTips(),
      child: Tooltip(
        key: _tip,
        message: lines.join('\n'),
        waitDuration: const Duration(milliseconds: 300),
        child: Semantics(
          label: lines.join('. '),
          child: Container(
            key: ValueKey('difficulty-${widget.code}'),
            padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
            decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                NasaqIcon('star', size: 11, color: fg),
                const SizedBox(width: 3),
                Text(s.difficultyShort(score), style: context.text.labelSmall?.copyWith(color: fg)),
                if (d.adjusted != null && d.adjusted!.by != 0) ...[
                  const SizedBox(width: 2),
                  Text(d.adjusted!.by > 0 ? '↑' : '↓', style: context.text.labelSmall?.copyWith(color: fg)),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// A brick whose assignment is out of date with the plan: dashed in the canvas, and this chip.
class StaleChip extends StatelessWidget {
  const StaleChip({super.key, this.code = '', this.compact = false});
  final String code;

  /// The icon only, with the label on hover (on a brick card).
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final chip = Container(
      key: ValueKey('stale-$code'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon('clock', size: 11, color: t.warning),
          if (!compact) ...[
            const SizedBox(width: 3),
            Text(context.s.staleLabel, style: context.text.labelSmall?.copyWith(color: t.warning)),
          ],
        ],
      ),
    );
    return compact ? Tooltip(message: context.s.staleLabel, child: chip) : chip;
  }
}

/// A brick pinned by hand: the pin icon, with the binding on hover.
class PinMark extends StatelessWidget {
  const PinMark(this.pin, {super.key, this.code = '', this.compact = false});
  final String pin;
  final String code;

  /// The icon only (on a brick card).
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Tooltip(
      message: context.s.pinnedToBinding(pin),
      child: Container(
        key: ValueKey('pinned-$code'),
        padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
        decoration: BoxDecoration(color: t.infoSoft, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            NasaqIcon('pin', size: 11, color: t.info),
            if (!compact) ...[
              const SizedBox(width: 3),
              Text(context.s.pinnedLabel, style: context.text.labelSmall?.copyWith(color: t.info)),
            ],
          ],
        ),
      ),
    );
  }
}

/// Small Mono chips for Hiraf, tools, MCP servers or connections, each kind with its icon.
class AssignTagChips extends StatelessWidget {
  const AssignTagChips({super.key, required this.items, required this.icon, this.highlight = const {}});
  final List<String> items;
  final String icon;

  /// Items shown in the warning colour (a connection not set up yet).
  final Set<String> highlight;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Wrap(
      spacing: NasaqSpace.s1,
      runSpacing: NasaqSpace.s1,
      children: [
        for (final i in items)
          Container(
            padding: const EdgeInsetsDirectional.fromSTEB(6, 1, NasaqSpace.s2, 1),
            decoration: BoxDecoration(
              color: highlight.contains(i) ? t.warningSoft : t.sunken,
              borderRadius: BorderRadius.circular(NasaqRadius.pill),
              border: Border.all(color: highlight.contains(i) ? t.warning : t.border),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                NasaqIcon(icon, size: 10, color: highlight.contains(i) ? t.warning : t.textMuted),
                const SizedBox(width: 3),
                Flexible(
                  child: Directionality(
                    textDirection: TextDirection.ltr,
                    child: Text(
                      i,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: context.mono(color: t.text, size: 11),
                    ),
                  ),
                ),
              ],
            ),
          ),
      ],
    );
  }
}

/// An estimate against a cap as a bar: green within it, amber close to it, red over it.
class CostBar extends StatelessWidget {
  const CostBar({super.key, required this.value, this.cap, this.height = 6});
  final double value;
  final double? cap;
  final double height;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final c = cap;
    final ratio = c == null || c <= 0 ? null : value / c;
    final color = ratio == null
        ? t.info
        : ratio > 1
        ? t.danger
        : ratio > 0.8
        ? t.warning
        : t.success;
    return ClipRRect(
      borderRadius: BorderRadius.circular(NasaqRadius.pill),
      child: LinearProgressIndicator(
        value: ratio == null ? 0 : ratio.clamp(0, 1).toDouble(),
        minHeight: height,
        color: color,
        backgroundColor: t.sunken,
      ),
    );
  }
}

/// What an assignment diff changes: bricks added and removed, each changed brick field by field
/// (before → after), the waves, the estimate and the rest. Codes and values stay in Mono.
class AssignDiffView extends StatelessWidget {
  const AssignDiffView({super.key, required this.diff, this.onTapBrick, this.focus});
  final AssignDiff diff;
  final ValueChanged<String>? onTapBrick;

  /// The brick the change was for: others that changed are pointed out.
  final String? focus;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    if (diff.isEmpty && diff.budgetFrom == diff.budgetTo) {
      return Text(s.diffEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    }
    final others = focus == null ? const <String>[] : diff.bricks.where((b) => b != focus).toList();
    Widget brickLine(String code, String mark) => InkWell(
      key: ValueKey('adiff-$mark-$code'),
      onTap: onTapBrick == null ? null : () => onTapBrick!(code),
      borderRadius: BorderRadius.circular(NasaqRadius.xs),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: Row(
          children: [
            Text(code, style: context.mono(size: 12, weight: FontWeight.w500)),
            const SizedBox(width: NasaqSpace.s2),
            TagChip(
              s.assignDiffMark(mark),
              bg: mark == 'added' ? t.successSoft : (mark == 'removed' ? t.dangerSoft : t.warningSoft),
              fg: mark == 'added' ? t.success : (mark == 'removed' ? t.danger : t.warning),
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
          width: double.infinity,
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
      key: const ValueKey('assign-diff'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (focus != null)
          Padding(
            padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
            child: Text(
              others.isEmpty ? s.onlyBrickChanged(focus!) : s.alsoChanged(others.join(', ')),
              key: ValueKey(others.isEmpty ? 'only-one-brick' : 'other-bricks'),
              style: context.text.labelMedium?.copyWith(color: others.isEmpty ? t.success : t.warning),
            ),
          ),
        for (final a in diff.added) brickLine(a, 'added'),
        for (final r in diff.removed) brickLine(r, 'removed'),
        for (final c in diff.changed) ...[brickLine(c.brick, 'changed'), for (final f in c.fields) field(f)],
        if (diff.wavesChanged)
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s1),
            child: Text(s.wavesChanged, style: context.text.bodySmall?.copyWith(color: t.text)),
          ),
        if (diff.budgetFrom != null && diff.budgetTo != null && diff.budgetFrom != diff.budgetTo)
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s1),
            child: Text(
              s.estimateMoved(diff.budgetFrom!, diff.budgetTo!),
              key: const ValueKey('adiff-budget'),
              style: context.text.bodySmall?.copyWith(color: t.text),
            ),
          ),
        for (final f in diff.other) field(f),
      ],
    );
  }
}
