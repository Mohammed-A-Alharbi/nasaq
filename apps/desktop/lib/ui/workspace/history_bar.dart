import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/history_model.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'assign_widgets.dart' show AssignDiffView;
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart' show SubHeading, startAlign;
import 'intake_widgets.dart' show InlineNote;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart';

/// The colour a history kind is marked in on the timeline.
Color historyKindColor(NasaqTokens t, String kind) => switch (kind) {
  'plan' => t.info,
  'assign' => t.onPrimarySoft,
  'env' || 'readiness' => t.success,
  'gate' => t.warning,
  'flow' => t.focus,
  _ => t.textMuted,
};

/// `21 Dec 14:05` for a unix time in seconds, in the app's language.
String momentText(BuildContext context, int unix) {
  final d = DateTime.fromMillisecondsSinceEpoch(unix * 1000);
  final hh = d.hour.toString().padLeft(2, '0'), mm = d.minute.toString().padLeft(2, '0');
  return '${d.day} ${context.s.monthShort(d.month)} $hh:$mm';
}

/// Canvas C7's time scrubber: every moment of the project's history (plan, MIMAR+ and environment
/// revisions, gates, readiness reports, requests and flows) as a mark on a line, and a handle that
/// snaps to them; the last stop is *Now*. The canvas shows the plan as it was at the moment picked
/// (`history_at`), with the gates' decisions then. It runs right to left in Arabic.
class TimeScrubber extends StatelessWidget {
  const TimeScrubber({super.key, required this.model, this.onClose});
  final HistoryModel model;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final items = model.items ?? const <HistoryItem>[];
    final n = items.length;
    // The stop the handle is at: one per item, then now.
    var index = n;
    if (model.at != null) {
      for (var i = 0; i < n; i++) {
        if (items[i].at <= model.at!) index = i;
      }
    }
    final item = index < n ? items[index] : null;
    final st = model.at == null ? null : model.stateAt;
    final muted = context.text.bodySmall?.copyWith(color: t.textMuted);

    Widget gateAt(String id) {
      final g = st?.gates[id];
      return Row(
        key: ValueKey('scrub-gate-$id'),
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            id,
            style: context.mono(size: 11, weight: FontWeight.w500, color: g == null ? t.textSubtle : t.text),
          ),
          const SizedBox(width: NasaqSpace.s1),
          Text(
            g == null ? s.gateNotYet : s.gateDecisionAt(g.decision, g.rev, g.by),
            style: context.text.labelSmall?.copyWith(color: g == null ? t.textSubtle : t.textMuted),
          ),
        ],
      );
    }

    return PlanCard(
      key: const ValueKey('time-scrubber'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('clock', size: 16, color: t.text),
              const SizedBox(width: NasaqSpace.s2),
              Text(s.historyTitle, style: context.text.titleSmall),
              const SizedBox(width: NasaqSpace.s3),
              Expanded(
                child: Text(
                  model.at == null ? s.historyNow : momentText(context, model.at!),
                  key: const ValueKey('scrub-moment'),
                  style: context.text.labelMedium?.copyWith(color: model.at == null ? t.textMuted : t.warning),
                ),
              ),
              if (model.at != null)
                TextButton(
                  key: const ValueKey('scrub-now'),
                  onPressed: () => model.scrubTo(null),
                  child: Text(s.backToNow),
                ),
              if (onClose != null)
                IconButton(
                  key: const ValueKey('scrub-close'),
                  tooltip: s.closeHistory,
                  onPressed: onClose,
                  icon: NasaqIcon('close', size: 14, color: t.textMuted),
                ),
            ],
          ),
          if (model.error != null) InlineNote(model.error!),
          if (n == 0 && model.loading)
            const Padding(padding: EdgeInsets.all(NasaqSpace.s3), child: NasaqMark(size: 24, loading: true))
          else if (n == 0)
            Text(s.historyEmpty, style: muted)
          else ...[
            const SizedBox(height: NasaqSpace.s2),
            _Timeline(items: items, index: index),
            SliderTheme(
              data: SliderTheme.of(context).copyWith(
                trackHeight: 2,
                activeTrackColor: context.colors.primary,
                inactiveTrackColor: t.border,
                thumbColor: context.colors.primary,
                overlayColor: t.primarySoft,
                tickMarkShape: SliderTickMarkShape.noTickMark,
              ),
              child: Slider(
                key: const ValueKey('scrub-slider'),
                min: 0,
                max: n.toDouble(),
                divisions: n,
                value: index.toDouble(),
                label: index < n ? momentText(context, items[index].at) : s.historyNow,
                onChanged: (v) {
                  final i = v.round();
                  model.scrubTo(i >= n ? null : items[i].at);
                },
              ),
            ),
            Row(
              children: [
                Text(momentText(context, model.first > 0 ? model.first : items.first.at), style: muted),
                const Spacer(),
                Text(s.historyNow, style: muted),
              ],
            ),
            const SizedBox(height: NasaqSpace.s2),
            if (item != null)
              Row(
                key: ValueKey('scrub-item-${item.id}'),
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  TagChip(s.historyKind(item.kind), bg: t.raised, fg: historyKindColor(t, item.kind)),
                  const SizedBox(width: NasaqSpace.s2),
                  if (item.request != null) ...[
                    MonoText(item.request!, size: 12, color: t.textMuted),
                    const SizedBox(width: NasaqSpace.s2),
                  ],
                  Expanded(
                    child: Text(
                      _itemText(context, item),
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      textDirection: directionOf(_itemText(context, item), Directionality.of(context)),
                      textAlign: startAlign(context),
                      style: context.text.bodySmall,
                    ),
                  ),
                ],
              )
            else
              Text(s.historyNowLead, style: muted),
            if (st != null) ...[
              const SizedBox(height: NasaqSpace.s2),
              Wrap(
                key: const ValueKey('scrub-state'),
                spacing: NasaqSpace.s4,
                runSpacing: NasaqSpace.s1,
                children: [
                  _revAt(context, s.planAt, st.planRev),
                  _revAt(context, s.assignAt, st.assignRev),
                  _revAt(context, s.envAt, st.envPlan),
                  _revAt(context, s.readinessAt, st.readiness),
                  gateAt('G1'),
                  gateAt('G2'),
                  gateAt('G3'),
                ],
              ),
            ],
            if (model.atError != null) InlineNote(model.atError!),
          ],
        ],
      ),
    );
  }

  Widget _revAt(BuildContext context, String label, int? rev) {
    final t = context.tokens;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
        const SizedBox(width: NasaqSpace.s1),
        Text(rev == null ? '—' : '$rev', style: context.mono(size: 12, weight: FontWeight.w500)),
      ],
    );
  }

  String _itemText(BuildContext context, HistoryItem i) {
    final s = context.s;
    return switch (i.kind) {
      'plan' || 'assign' || 'env' =>
        '${s.revLabel(i.rev ?? 0)} · ${i.cause.summary.isEmpty ? i.summary : '${i.cause.summary} · ${i.summary}'}',
      'gate' => '${i.gate ?? ''} · ${s.gateDecision(i.decision ?? '')} · ${i.by ?? ''}',
      _ => i.summary,
    };
  }
}

/// The history's moments as marks on a line, coloured by kind; the one the handle is at is larger.
/// Its order follows the reading direction: right to left in Arabic.
class _Timeline extends StatelessWidget {
  const _Timeline({required this.items, required this.index});
  final List<HistoryItem> items;
  final int index;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final rtl = Directionality.of(context) == TextDirection.rtl;
    final n = items.length;
    return SizedBox(
      key: const ValueKey('scrub-timeline'),
      height: 18,
      child: LayoutBuilder(
        builder: (context, box) {
          // The slider's track has the thumb's padding at both ends.
          const pad = 24.0;
          final w = box.maxWidth - 2 * pad;
          return Stack(
            clipBehavior: Clip.none,
            children: [
              for (var i = 0; i < n; i++)
                Positioned(
                  left: pad + (rtl ? w - (w * i / n) : w * i / n) - (i == index ? 6 : 4),
                  top: i == index ? 3 : 5,
                  child: Tooltip(
                    message: '${context.s.historyKind(items[i].kind)} · ${momentText(context, items[i].at)}',
                    child: Container(
                      key: ValueKey('scrub-mark-${items[i].id}'),
                      width: i == index ? 12 : 8,
                      height: i == index ? 12 : 8,
                      decoration: BoxDecoration(
                        color: historyKindColor(t, items[i].kind),
                        shape: items[i].kind == 'gate' ? BoxShape.rectangle : BoxShape.circle,
                        borderRadius: items[i].kind == 'gate' ? BorderRadius.circular(NasaqRadius.xs) : null,
                        border: i == index ? Border.all(color: t.text, width: 1.5) : null,
                      ),
                    ),
                  ),
                ),
            ],
          );
        },
      ),
    );
  }
}

/// Asks which two revisions to compare: the kind (plan, MIMAR+, environment) and both sides, from
/// the history; null when cancelled.
Future<(String, int, int)?> askRevisionCompare(BuildContext context, HistoryModel model, {String kind = 'plan'}) =>
    showDialog<(String, int, int)>(
      context: context,
      builder: (_) => _CompareDialog(model: model, kind: kind),
    );

class _CompareDialog extends StatefulWidget {
  const _CompareDialog({required this.model, required this.kind});
  final HistoryModel model;
  final String kind;

  @override
  State<_CompareDialog> createState() => _CompareDialogState();
}

class _CompareDialogState extends State<_CompareDialog> {
  late String _kind = widget.kind;
  int? _from, _to;

  List<RevisionPoint> get _revs => widget.model.revisions(_kind);

  void _defaults() {
    final r = _revs;
    _to = r.isEmpty ? null : r.last.rev;
    _from = r.length < 2 ? null : r[r.length - 2].rev;
  }

  @override
  void initState() {
    super.initState();
    _defaults();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final revs = _revs;
    DropdownButtonFormField<int> pick(String key, String label, int? value, ValueChanged<int?> on) =>
        DropdownButtonFormField<int>(
          key: ValueKey(key),
          initialValue: value,
          isExpanded: true,
          decoration: InputDecoration(labelText: label),
          items: [
            for (final r in revs)
              DropdownMenuItem(
                value: r.rev,
                child: Text(
                  '${s.revLabel(r.rev)} · ${momentText(context, r.at)}${r.summary.isEmpty ? '' : ' · ${r.summary}'}',
                  overflow: TextOverflow.ellipsis,
                ),
              ),
          ],
          onChanged: on,
        );
    final ok = _from != null && _to != null && _from != _to;
    return AlertDialog(
      title: Text(s.compareRevisions),
      content: SizedBox(
        width: 460,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SegmentedButton<String>(
              key: const ValueKey('compare-kind'),
              showSelectedIcon: false,
              segments: [
                for (final k in revisionKinds)
                  ButtonSegment(
                    value: k,
                    label: Text(s.revisionKind(k)),
                    enabled: widget.model.revisions(k).length >= 2,
                  ),
              ],
              selected: {_kind},
              onSelectionChanged: (v) => setState(() {
                _kind = v.first;
                _defaults();
              }),
            ),
            const SizedBox(height: NasaqSpace.s3),
            KeyedSubtree(
              key: ValueKey('compare-pickers-$_kind'),
              child: Column(
                children: [
                  pick('compare-from', s.compareFrom, _from, (v) => setState(() => _from = v)),
                  const SizedBox(height: NasaqSpace.s2),
                  pick('compare-to', s.compareTo, _to, (v) => setState(() => _to = v)),
                ],
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('compare-go'),
          onPressed: ok ? () => Navigator.pop(context, (_kind, _from!, _to!)) : null,
          child: Text(s.compareThese),
        ),
      ],
    );
  }
}

/// A comparison of two MIMAR+ or environment revisions: the diff, with changed fields side by side
/// (before | after). Plan comparisons are drawn on the canvas instead (the overlay).
class RevisionCompareCard extends StatelessWidget {
  const RevisionCompareCard({super.key, required this.compare, required this.onClose, this.onTapBrick});
  final RevisionCompareMessage compare;
  final VoidCallback onClose;
  final ValueChanged<String>? onTapBrick;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = compare;
    return PlanCard(
      key: ValueKey('revision-compare-${c.kind}'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('diff', size: 16, color: t.text),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(
                  s.compareKindTitle(s.revisionKind(c.kind), c.from ?? 0, c.to ?? 0),
                  style: context.text.titleSmall,
                ),
              ),
              TextButton(key: const ValueKey('compare-close'), onPressed: onClose, child: Text(s.closeCompare)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          switch (c.kind) {
            'assign' => AssignDiffView(diff: c.assignDiff, onTapBrick: onTapBrick),
            'env' => EnvCompareView(diff: c.envDiff, from: c.from ?? 0, to: c.to ?? 0),
            _ => PlanDiffView(diff: c.planDiff),
          },
        ],
      ),
    );
  }
}

/// Two environment plans side by side: steps added and removed, each changed field before | after.
class EnvCompareView extends StatelessWidget {
  const EnvCompareView({super.key, required this.diff, required this.from, required this.to});
  final EnvRevisionDiff diff;
  final int from, to;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final d = diff;
    if (d.isEmpty) return Text(s.diffEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted));
    Widget cell(String text, {Color? color, bool header = false}) => Padding(
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 3),
      child: header
          ? Text(text, style: context.text.labelSmall?.copyWith(color: t.textMuted))
          : MonoText(text, size: 12, color: color),
    );
    return Column(
      key: const ValueKey('env-compare'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (d.added.isNotEmpty) ...[
          SubHeading(s.stepsAdded(d.added.length)),
          for (final a in d.added)
            Padding(
              key: ValueKey('env-compare-added-$a'),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
              child: Align(
                alignment: AlignmentDirectional.centerStart,
                child: MonoText('+ $a', size: 12, color: t.success),
              ),
            ),
        ],
        if (d.removed.isNotEmpty) ...[
          SubHeading(s.stepsRemoved(d.removed.length)),
          for (final r in d.removed)
            Padding(
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
              child: Align(
                alignment: AlignmentDirectional.centerStart,
                child: MonoText('− $r', size: 12, color: t.danger),
              ),
            ),
        ],
        if (d.changed.isNotEmpty) ...[
          SubHeading(s.stepsChanged(d.changed.length)),
          Directionality(
            // Values from the plan files: a table read left to right, like code.
            textDirection: TextDirection.ltr,
            child: Table(
              key: const ValueKey('env-compare-table'),
              columnWidths: const {0: FlexColumnWidth(3), 1: FlexColumnWidth(2), 2: FlexColumnWidth(2)},
              border: TableBorder(horizontalInside: BorderSide(color: t.border)),
              children: [
                TableRow(
                  decoration: BoxDecoration(color: t.sunken),
                  children: [
                    cell(s.stepField, header: true),
                    cell(s.revLabel(from), header: true),
                    cell(s.revLabel(to), header: true),
                  ],
                ),
                for (final c in d.changed)
                  for (final f in c.fields)
                    TableRow(
                      children: [
                        cell('${c.step} · ${f.field}'),
                        cell('${f.from ?? '—'}', color: t.danger),
                        cell('${f.to ?? '—'}', color: t.success),
                      ],
                    ),
              ],
            ),
          ),
        ],
        if (d.isolationFrom != d.isolationTo) ...[
          SubHeading(s.isolation),
          MonoText('${d.isolationFrom ?? '—'} → ${d.isolationTo ?? '—'}', size: 12),
        ],
      ],
    );
  }
}

/// The filters from `plan_facets`: one menu per facet (state, pillar, role, model, route, wave,
/// risk) with each value's brick count; chosen values dim the bricks they leave out on the plan and
/// waves canvases.
class FacetFilterBar extends StatelessWidget {
  const FacetFilterBar({super.key, required this.model, this.facets = filterFacets});
  final HistoryModel model;
  final List<String> facets;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final f = model.facets;
    if (f == null || f.items.isEmpty) return const SizedBox.shrink();
    final shown = [
      for (final k in facets)
        if ((f.facets[k]?.length ?? 0) > 1 || (model.filters[k]?.isNotEmpty ?? false)) k,
    ];
    final keep = model.matching;
    return Wrap(
      key: const ValueKey('facet-filters'),
      spacing: NasaqSpace.s2,
      runSpacing: NasaqSpace.s1,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        NasaqIcon('filter', size: 14, color: t.textMuted),
        for (final k in shown) _FacetMenu(model: model, facet: k),
        if (model.filtering) ...[
          Text(
            s.filterMatches(keep?.length ?? 0, f.items.length),
            key: const ValueKey('filter-count'),
            style: context.text.labelSmall?.copyWith(color: t.textMuted),
          ),
          TextButton(key: const ValueKey('filter-clear'), onPressed: model.clearFilters, child: Text(s.clearFilters)),
        ],
      ],
    );
  }
}

class _FacetMenu extends StatelessWidget {
  const _FacetMenu({required this.model, required this.facet});
  final HistoryModel model;
  final String facet;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final counts = model.facets?.facets[facet] ?? const <String, int>{};
    final chosen = model.filters[facet] ?? const <String>{};
    final mono = const {'model', 'role', 'pillar', 'wave', 'route'}.contains(facet);
    String label(String v) => switch (facet) {
      _ when v == 'none' => s.facetNone,
      'status' => s.nodeStatus(v),
      'risk' => s.planRiskLabel(v),
      _ => v,
    };
    return PopupMenuButton<String>(
      key: ValueKey('facet-$facet'),
      tooltip: s.facetName(facet),
      onSelected: (v) => model.toggleFilter(facet, v),
      itemBuilder: (context) => [
        for (final e in counts.entries)
          CheckedPopupMenuItem<String>(
            key: ValueKey('facet-$facet-${e.key}'),
            value: e.key,
            checked: chosen.contains(e.key),
            child: Row(
              children: [
                Expanded(
                  child: mono && e.key != 'none'
                      ? MonoText(e.key, size: 12, maxLines: 1)
                      : Text(label(e.key), overflow: TextOverflow.ellipsis),
                ),
                const SizedBox(width: NasaqSpace.s3),
                Text('${e.value}', style: context.text.labelSmall?.copyWith(color: t.textMuted)),
              ],
            ),
          ),
      ],
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s1),
        decoration: BoxDecoration(
          color: chosen.isEmpty ? t.surface : t.primarySoft,
          borderRadius: BorderRadius.circular(NasaqRadius.pill),
          border: Border.all(color: chosen.isEmpty ? t.border : context.colors.primary),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              chosen.isEmpty ? s.facetName(facet) : '${s.facetName(facet)} · ${chosen.length}',
              style: context.text.labelMedium?.copyWith(color: chosen.isEmpty ? t.text : t.onPrimarySoft),
            ),
            const SizedBox(width: NasaqSpace.s1),
            NasaqIcon('chevron-down', size: 12, color: t.textMuted),
          ],
        ),
      ),
    );
  }
}

/// The codes to dim on [plan] when only [keep] bricks match the filters: every other brick, and
/// every group with no kept brick under it.
Set<String> dimmedCodes(MimarPlan plan, Set<String>? keep) {
  if (keep == null) return const {};
  final out = <String>{};
  bool walk(PlanNode n) {
    if (n.isBrick) {
      final kept = keep.contains(n.id);
      if (!kept) out.add(n.id);
      return kept;
    }
    var any = false;
    for (final c in n.children) {
      if (walk(c)) any = true;
    }
    if (!any) out.add(n.id);
    return any;
  }

  for (final n in plan.tree) {
    walk(n);
  }
  return out;
}
