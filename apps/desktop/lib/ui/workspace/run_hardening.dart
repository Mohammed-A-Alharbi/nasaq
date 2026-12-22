import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart' show SubHeading, startAlign;
import 'plan_view.dart' show PlanCard;
import 'run_delivery.dart' show MetricTile, percentOf;
import 'run_widgets.dart' show money;

// M11 in the Run view (engine-protocol.md, "Hardening"): the tier a brick's attempt runs in with
// its egress and the note when it falls back to the host, a waves run's cycle across UTC days and
// the card while it waits for the next day, the guard's records, and the run's costs (per done
// brick, prompt-cache hit ratio). The engine decides all of it; these draw what it says.

/// `2026-12-23 00:00` in UTC for a unix time in seconds.
String utcStamp(int unix) => _stamp(DateTime.fromMillisecondsSinceEpoch(unix * 1000, isUtc: true));

/// `2026-12-23 01:00` in this computer's time zone.
String localStamp(int unix) => _stamp(DateTime.fromMillisecondsSinceEpoch(unix * 1000));

String _stamp(DateTime d) {
  String two(int v) => v.toString().padLeft(2, '0');
  return '${d.year}-${two(d.month)}-${two(d.day)} ${two(d.hour)}:${two(d.minute)}';
}

// ---- The container tier ----

/// The tier of a brick's attempt as a small chip: container, host, or a host fallback (warning).
class TierChip extends StatelessWidget {
  const TierChip(this.isolation, {super.key});
  final BrickIsolation isolation;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final iso = isolation;
    final (label, bg, fg, icon) = iso.fellBack
        ? (s.hostFallbackTag, t.warningSoft, t.warning, 'warning')
        : iso.container
        ? (s.tierTag('container'), t.infoSoft, t.info, 'sandbox')
        : (s.tierTag(iso.tier), t.raised, t.textMuted, 'terminal');
    return Container(
      key: ValueKey('tier-chip-${iso.fellBack ? 'fallback' : iso.tier}'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(icon, size: 11, color: fg),
          const SizedBox(width: 3),
          Flexible(
            child: Text(
              label,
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

/// Where the attempt runs: the tier (and the project's), the container's runtime, image and
/// folder, the network it gets and why, the secrets passed in by name, and, when the project wanted
/// a container and the attempt runs on the host, what that means (A40). Commands, images and names
/// are Mono, left to right.
class IsolationView extends StatelessWidget {
  const IsolationView({super.key, required this.isolation});
  final BrickIsolation isolation;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final iso = isolation;
    final e = iso.egress;
    Widget row(String label, Widget value, {Key? key}) => Padding(
      key: key,
      padding: const EdgeInsets.only(top: NasaqSpace.s1),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 150,
            child: Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ),
          Expanded(child: value),
        ],
      ),
    );
    return Column(
      key: const ValueKey('isolation-view'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          runSpacing: NasaqSpace.s1,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            TierChip(iso),
            Text(s.tierWhere(iso.tier), key: const ValueKey('isolation-tier'), style: context.text.titleSmall),
            if (iso.wanted.isNotEmpty && iso.wanted != iso.tier)
              Text(s.tierWanted(iso.wanted), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          ],
        ),
        if (iso.fellBack) ...[
          const SizedBox(height: NasaqSpace.s2),
          Container(
            key: const ValueKey('isolation-fallback'),
            padding: const EdgeInsets.all(NasaqSpace.s3),
            decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                NasaqIcon('warning', size: 16, color: t.warning),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(s.fallbackTitle, style: context.text.titleSmall?.copyWith(color: t.warning)),
                      const SizedBox(height: 2),
                      Text(s.fallbackLead, style: context.text.bodySmall),
                      if (iso.fallback != null)
                        Padding(
                          padding: const EdgeInsets.only(top: 2),
                          child: Text(
                            s.fallbackWhy(iso.fallback!),
                            key: const ValueKey('isolation-fallback-why'),
                            textDirection: directionOf(iso.fallback!, Directionality.of(context)),
                            style: context.text.bodySmall?.copyWith(color: t.textMuted),
                          ),
                        ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ],
        if (iso.engine != null) row(s.containerEngineLabel, MonoText(iso.engine!, size: 12)),
        if (iso.image != null) row(s.containerImageLabel, MonoText(iso.image!, size: 12, maxLines: 2)),
        if (iso.workspace != null) row(s.containerWorkspaceLabel, MonoText(iso.workspace!, size: 12)),
        if (e.applied.isNotEmpty || e.wanted.isNotEmpty)
          row(
            s.egressLabel,
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    NasaqIcon(e.off ? 'lock' : 'globe', size: 13, color: e.differs ? t.warning : t.textMuted),
                    const SizedBox(width: NasaqSpace.s1),
                    Flexible(
                      child: Text(
                        [
                          s.egressValue(e.applied.isEmpty ? e.wanted : e.applied),
                          if (e.differs) s.egressAsked(e.wanted),
                        ].join(' · '),
                        key: const ValueKey('isolation-egress'),
                        style: context.text.bodySmall?.copyWith(color: e.differs ? t.warning : null),
                      ),
                    ),
                  ],
                ),
                if (e.reason != null)
                  Text(
                    e.reason!,
                    key: const ValueKey('isolation-egress-reason'),
                    textDirection: directionOf(e.reason!, Directionality.of(context)),
                    textAlign: startAlign(context),
                    style: context.text.labelSmall?.copyWith(color: t.textMuted),
                  ),
              ],
            ),
            key: const ValueKey('isolation-egress-row'),
          ),
        if (e.allow.isNotEmpty)
          row(
            s.egressAllowLabel,
            Wrap(
              spacing: NasaqSpace.s2,
              children: [for (final h in e.allow) MonoText(h, size: 11, color: t.textMuted)],
            ),
          ),
        row(
          s.secretsLabel,
          iso.secrets.isEmpty
              ? Text(s.noSecretsPassed, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              : Wrap(
                  key: const ValueKey('isolation-secrets'),
                  spacing: NasaqSpace.s2,
                  children: [for (final n in iso.secrets) MonoText(n, size: 11)],
                ),
        ),
      ],
    );
  }
}

// ---- Runs across days ----

/// A waves run's day: `Day 2 · 2026-12-23 UTC`, warning while it waits for the next day.
class CycleChip extends StatelessWidget {
  const CycleChip(this.cycle, {super.key});
  final RunCycle cycle;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final c = cycle;
    return TagChip(
      context.s.cycleDay(c.days < 1 ? 1 : c.days, c.day),
      key: const ValueKey('run-cycle'),
      bg: c.nextDay ? t.warningSoft : t.raised,
      fg: c.nextDay ? t.warning : t.textMuted,
    );
  }
}

/// The run waits for the next UTC day: why, when it resumes (UTC and this computer's time), the
/// bricks waiting for review time, and the days it worked on so far.
class NextDayCard extends StatelessWidget {
  const NextDayCard({super.key, required this.cycle, this.onSelect});
  final RunCycle cycle;

  /// Opens a held brick.
  final ValueChanged<String>? onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = cycle;
    return PlanCard(
      key: const ValueKey('next-day-card'),
      tone: t.warning,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          NasaqIcon('clock', size: 16, color: t.warning),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(s.nextDayTitle, style: context.text.titleSmall),
                const SizedBox(height: 2),
                Text(s.nextDayLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                if (c.resumeUnix != null) ...[
                  const SizedBox(height: NasaqSpace.s1),
                  Text(
                    s.resumesAt(utcStamp(c.resumeUnix!), localStamp(c.resumeUnix!)),
                    key: const ValueKey('next-day-resume'),
                    style: context.text.labelMedium?.copyWith(color: t.warning),
                  ),
                ],
                if (c.held.isNotEmpty) ...[
                  SubHeading(s.heldForReviewTime),
                  Wrap(
                    spacing: NasaqSpace.s2,
                    runSpacing: NasaqSpace.s1,
                    children: [
                      for (final h in c.held)
                        InkWell(
                          key: ValueKey('held-$h'),
                          borderRadius: BorderRadius.circular(NasaqRadius.sm),
                          onTap: onSelect == null ? null : () => onSelect!(h),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(horizontal: 2, vertical: 1),
                            child: Directionality(
                              textDirection: TextDirection.ltr,
                              child: MonoText(h, size: 12, color: t.warning),
                            ),
                          ),
                        ),
                    ],
                  ),
                ],
                const SizedBox(height: NasaqSpace.s1),
                Text(
                  [if (c.day.isNotEmpty) s.cycleDay(c.days < 1 ? 1 : c.days, c.day), s.daysSoFar(c.days)].join(' · '),
                  key: const ValueKey('next-day-days'),
                  style: context.text.labelSmall?.copyWith(color: t.textSubtle),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

// ---- The guard ----

/// The guard's records in the evidence (ADR 0027): what it denied, what a person decided, output
/// that held instructions to an agent, and secrets it hid; tools and subjects in Mono.
class GuardRecordList extends StatelessWidget {
  const GuardRecordList({super.key, required this.records});
  final List<GuardRecord> records;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Column(
      key: const ValueKey('guard-records'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (i, g) in records.indexed)
          Padding(
            key: ValueKey('guard-record-$i'),
            padding: const EdgeInsets.only(top: 2),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsets.only(top: 2),
                  child: NasaqIcon('shield', size: 13, color: guardTone(context, g.kind)),
                ),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        [if (g.attempt > 0) s.brickAttemptOf(g.attempt, null), s.guardKind(g.kind)].join(' · '),
                        style: context.text.labelMedium?.copyWith(color: guardTone(context, g.kind)),
                      ),
                      if (g.tool.isNotEmpty || g.subject.isNotEmpty)
                        MonoText('${g.tool} ${g.subject}'.trim(), size: 11, maxLines: 2),
                      if (g.detail.isNotEmpty)
                        Text(
                          g.detail,
                          textDirection: directionOf(g.detail, Directionality.of(context)),
                          textAlign: startAlign(context),
                          style: context.text.bodySmall?.copyWith(color: t.textMuted),
                        ),
                    ],
                  ),
                ),
              ],
            ),
          ),
      ],
    );
  }
}

/// The colour of a guard record of [kind]: stopped calls in danger, a person's yes in success,
/// the rest as a warning.
Color guardTone(BuildContext context, String kind) {
  final t = context.tokens;
  return switch (kind) {
    'denied' || 'refused' || 'declined' => t.danger,
    'approved' => t.success,
    _ => t.warning,
  };
}

// ---- Costs ----

/// The run's costs (M11): what one done brick cost the run (failed attempts included), what the
/// done bricks cost themselves, the builders' prompt-cache hit ratio and the tokens.
class RunCostsView extends StatelessWidget {
  const RunCostsView({super.key, required this.costs});
  final RunCosts costs;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = costs;
    final ratio = c.hitRatio;
    final cache = c.cache;
    return Column(
      key: const ValueKey('run-costs'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          runSpacing: NasaqSpace.s2,
          children: [
            MetricTile(
              key: const ValueKey('cost-per-done'),
              label: s.perDoneBrick,
              value: c.perDoneBrickUsd == null ? '–' : money(context, c.perDoneBrickUsd),
              detail: c.doneBricks == 0 ? s.noneDoneYet : s.perDoneDetail(c.doneBricks),
            ),
            MetricTile(
              key: const ValueKey('cost-done'),
              label: s.doneBricksCost,
              value: money(context, c.doneUsd),
              detail: s.ofRunTotal(money(context, c.totalUsd)),
            ),
            MetricTile(
              key: const ValueKey('cost-cache'),
              label: s.cacheHit,
              value: ratio == null ? '–' : percentOf(context, ratio),
              detail: cache == null ? s.cacheUnknown : s.cacheDetail(cache.readTokens, cache.inputTokens),
            ),
          ],
        ),
        const SizedBox(height: NasaqSpace.s1),
        Text(
          s.tokensInOut(compactCount(c.inputTokens), compactCount(c.outputTokens)),
          key: const ValueKey('cost-tokens'),
          style: context.text.labelSmall?.copyWith(color: t.textSubtle),
        ),
        if (c.unpriced) Text(s.unpricedRunNote, style: context.text.labelSmall?.copyWith(color: t.warning)),
      ],
    );
  }
}

/// The costs in one line for a header: `$0.40 per done brick · cache 81 %`; empty before any.
String costsLine(BuildContext context, RunCosts? c) {
  if (c == null) return '';
  final s = context.s;
  return [
    if (c.perDoneBrickUsd != null) s.perDoneShort(money(context, c.perDoneBrickUsd)),
    if (c.hitRatio != null) s.cacheShort(percentOf(context, c.hitRatio)),
  ].join(' · ');
}
