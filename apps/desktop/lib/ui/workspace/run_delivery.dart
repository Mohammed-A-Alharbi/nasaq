import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/execution_model.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show MarkdownText, directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart' show SubHeading, startAlign;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart' show NodeStatusChip;
import 'run_hardening.dart' show RunCostsView;
import 'run_review.dart' show executionRefusal;
import 'run_widgets.dart';

// The end of a run (M10; execution.md §10, §14): G4 Delivery, where a person merges the run branch
// into its target here or opens a pull request (as the engine offers them), with each step as it
// ends and the result; and the run report: first-pass yield, cost and review minutes against the
// estimate, attempts, escapes and touch-set violations, for the run and per brick, and `report.md`.
// The engine decides what is possible and does all of it; this draws what it says.

/// A share as a percentage, `80 %`; a dash when unknown.
String percentOf(BuildContext context, double? v) => v == null ? '–' : context.s.percent((v * 100).round());

/// G4's status as a chip, with an icon as well as a colour.
class DeliveryStatusChip extends StatelessWidget {
  const DeliveryStatusChip(this.status, {super.key});
  final String status;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg, icon) = switch (status) {
      'delivered' => (t.successSoft, t.success, 'check'),
      'delivering' => (t.infoSoft, t.info, 'runs'),
      'held' => (t.raised, t.textMuted, 'pause'),
      'conflict' || 'failed' => (t.dangerSoft, t.danger, 'error'),
      _ => (t.warningSoft, t.warning, 'help'),
    };
    return Container(
      key: ValueKey('delivery-status-$status'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(icon, size: 11, color: fg),
          const SizedBox(width: 3),
          Flexible(
            child: Text(
              context.s.deliveryStatus(status),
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

/// G4 Delivery of the run on screen: the run branch and its target, a summary of the report, the
/// options the engine offers (one primary: the recommended one), the pull request's title and draft
/// flag, *Hold*, each step as it ends, and the result: the merge commit or the pull request. A run
/// that ended blocked or stopped has no G4, and says why.
class DeliveryCard extends StatefulWidget {
  const DeliveryCard({super.key, required this.model, this.onOpenReport});
  final ExecutionModel model;

  /// Opens the full run report (null when it is on screen already).
  final VoidCallback? onOpenReport;

  @override
  State<DeliveryCard> createState() => _DeliveryCardState();
}

class _DeliveryCardState extends State<DeliveryCard> {
  final _title = TextEditingController();
  final _comment = TextEditingController();
  bool _draft = false;

  ExecutionModel get model => widget.model;

  @override
  void dispose() {
    _title.dispose();
    _comment.dispose();
    super.dispose();
  }

  /// Decides G4. Nothing carries over from an earlier decision: the title, draft and note go with
  /// this one.
  Future<void> _deliver(String method) => model.deliver(
    method,
    title: method == 'pr' ? _title.text : null,
    draft: method == 'pr' ? _draft : null,
    comment: _comment.text,
  );

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final run = model.run!;
    final d = model.delivery;
    if (d == null) {
      return PlanCard(
        key: const ValueKey('delivery-none'),
        child: Row(
          children: [
            NasaqIcon('info', size: 16, color: t.textMuted),
            const SizedBox(width: NasaqSpace.s2),
            Expanded(
              child: Text(
                run.finished && run.status != 'done' ? s.noDelivery(run.status) : s.deliveryNotYet,
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
            ),
          ],
        ),
      );
    }
    final key = deliveryKey(run.id);
    final busy = model.busyWith(key);
    final result = model.results[key];
    final tone = switch (d.status) {
      'delivered' => t.success,
      'conflict' || 'failed' => t.danger,
      'delivering' || 'held' => null,
      _ => t.warning,
    };
    const gap = SizedBox(height: NasaqSpace.s2);
    return PlanCard(
      key: const ValueKey('delivery-card'),
      tone: tone,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              NasaqIcon('share', size: 16, color: tone ?? t.text),
              Text(s.deliveryTitle(run.id), style: context.text.titleSmall),
              TagChip(s.g4Label, bg: t.raised, fg: t.textMuted),
              DeliveryStatusChip(d.status),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          MonoText(
            '${d.branch.isEmpty ? run.branch : d.branch} → ${d.target.isEmpty ? (run.snapshot.target ?? '') : d.target}',
            key: const ValueKey('delivery-branches'),
            size: 12,
            color: t.textMuted,
          ),
          gap,
          _ReportSummary(model: model, onOpenReport: widget.onOpenReport),
          if (d.status == 'awaiting') ...[
            gap,
            Text(s.deliveryLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
          if (d.status == 'held') ...[gap, InlineNote(s.heldLead, danger: false)],
          if (d.status == 'conflict') ...[gap, _Conflict(delivery: d)],
          if (d.status == 'failed') ...[gap, _Failed(delivery: d)],
          if (d.steps.isNotEmpty || d.delivering) ...[
            SubHeading(s.deliveryStepsTitle),
            DeliveryProgress(delivery: d, running: model.deliveryStep),
          ],
          if (d.delivered) ...[gap, DeliveryResult(delivery: d, runBranch: run.branch)],
          if (d.decidable) ...[
            SubHeading(s.deliveryOptionsTitle),
            for (final o in d.options) _OptionRow(option: o, target: d.target),
            _Hosting(delivery: d),
            if (d.option('pr')?.available ?? false) ...[
              gap,
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: SizedBox(
                  width: 480,
                  child: TextField(
                    key: const ValueKey('pr-title'),
                    controller: _title,
                    decoration: InputDecoration(
                      labelText: s.prTitleLabel,
                      hintText: s.prTitleHint(run.id),
                      isDense: true,
                    ),
                  ),
                ),
              ),
              CheckboxListTile(
                key: const ValueKey('pr-draft'),
                contentPadding: EdgeInsets.zero,
                dense: true,
                controlAffinity: ListTileControlAffinity.leading,
                value: _draft,
                onChanged: (v) => setState(() => _draft = v ?? false),
                title: Text(s.draftPr, style: context.text.bodySmall),
              ),
            ],
            gap,
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: SizedBox(
                width: 480,
                child: TextField(
                  key: const ValueKey('delivery-comment'),
                  controller: _comment,
                  decoration: InputDecoration(
                    labelText: s.deliveryCommentLabel,
                    hintText: s.deliveryCommentHint,
                    isDense: true,
                  ),
                ),
              ),
            ),
            if (d.status != 'awaiting') ...[
              gap,
              Text(
                s.decideAgainLead,
                key: const ValueKey('decide-again'),
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
            ],
            const SizedBox(height: NasaqSpace.s3),
            _actions(context, d, busy),
          ],
          if (d.auto.enabled || d.auto.reasons.isNotEmpty) ...[gap, _Auto(auto: d.auto)],
          if (d.automatic || d.by != null) ...[
            gap,
            Text(
              d.automatic
                  ? s.deliveredAutomatically(agoUnix(context, d.decidedUnix ?? 0))
                  : s.deliveryDecidedBy(d.by!, agoUnix(context, d.decidedUnix ?? 0)),
              key: ValueKey(d.automatic ? 'delivery-automatic' : 'delivery-decided-by'),
              style: context.text.labelSmall?.copyWith(color: t.textSubtle),
            ),
            if (d.comment.isNotEmpty)
              Text(
                d.comment,
                key: const ValueKey('delivery-comment-text'),
                textDirection: directionOf(d.comment, Directionality.of(context)),
                textAlign: startAlign(context),
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
          ],
          if (result != null && !result.ok) ...[
            gap,
            KeyedSubtree(
              key: ValueKey('delivery-error-${result.code ?? 'failed'}'),
              child: InlineNote(executionRefusal(context, result)),
            ),
          ],
        ],
      ),
    );
  }

  /// One primary action, the option the engine recommends; the other available option beside it,
  /// and *Hold* (not when it is held already).
  Widget _actions(BuildContext context, RunDelivery d, bool busy) {
    final s = context.s;
    final t = context.tokens;
    final primary = d.recommended;
    final target = d.target;
    return Wrap(
      spacing: NasaqSpace.s2,
      runSpacing: NasaqSpace.s2,
      children: [
        if (primary != null)
          FilledButton.icon(
            key: ValueKey('deliver-${primary.method}'),
            onPressed: busy ? null : () => _deliver(primary.method),
            icon: NasaqIcon(
              primary.method == 'pr' ? 'share' : 'branch',
              size: 14,
              color: busy ? t.textSubtle : context.colors.onPrimary,
            ),
            label: Text(s.deliverAction(primary.method, target)),
          ),
        for (final o in d.options)
          if (o.available && o.method != primary?.method)
            OutlinedButton(
              key: ValueKey('deliver-${o.method}'),
              onPressed: busy ? null : () => _deliver(o.method),
              child: Text(s.deliverAction(o.method, target)),
            ),
        if (d.status != 'held')
          TextButton(
            key: const ValueKey('deliver-hold'),
            onPressed: busy ? null : () => model.deliver('hold', comment: _comment.text),
            child: Text(s.holdDelivery),
          ),
      ],
    );
  }
}

/// The run report in a line: bricks done, cost against the estimate, time, first-pass yield.
class _ReportSummary extends StatelessWidget {
  const _ReportSummary({required this.model, this.onOpenReport});
  final ExecutionModel model;
  final VoidCallback? onOpenReport;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final m = model.report?.metrics;
    final run = model.run!;
    final line = m == null
        ? s.runCost(money(context, run.costUsd ?? 0), run.capUsd == null ? null : money(context, run.capUsd))
        : [
            s.bricksEnded(m.totals.done, m.totals.bricks, m.totals.blocked, m.totals.skipped),
            s.costOfEstimate(money(context, m.totals.costUsd), money(context, m.totals.estimateUsd)),
            if (m.totals.secs != null) s.secsShort(m.totals.secs!),
            '${s.firstPassYield} ${percentOf(context, m.totals.firstPassYield)}',
          ].join(' · ');
    return Row(
      children: [
        Expanded(
          child: Text(line, key: const ValueKey('delivery-summary'), style: context.text.bodySmall),
        ),
        if (onOpenReport != null)
          TextButton(
            key: const ValueKey('open-run-report'),
            onPressed: onOpenReport,
            child: Text(s.openRunReport, style: context.text.labelMedium?.copyWith(color: t.text)),
          ),
      ],
    );
  }
}

/// One way to deliver: what it does, whether the engine recommends it or why it can't be used.
class _OptionRow extends StatelessWidget {
  const _OptionRow({required this.option, required this.target});
  final DeliveryOption option;
  final String target;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final o = option;
    return Padding(
      key: ValueKey('delivery-option-${o.method}'),
      padding: const EdgeInsets.only(top: NasaqSpace.s1),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          NasaqIcon(o.available ? 'check' : 'close', size: 14, color: o.available ? t.success : t.textSubtle),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Wrap(
                  spacing: NasaqSpace.s2,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(
                      s.deliveryMethod(o.method),
                      style: context.text.labelMedium?.copyWith(color: o.available ? t.text : t.textMuted),
                    ),
                    if (o.recommended && o.available) TagChip(s.recommendedTag, bg: t.primarySoft, fg: t.onPrimarySoft),
                    if (!o.available)
                      TagChip(
                        s.unavailableTag,
                        key: ValueKey('delivery-unavailable-${o.method}'),
                        bg: t.raised,
                        fg: t.textMuted,
                      ),
                  ],
                ),
                if (o.reason.isNotEmpty)
                  Text(
                    o.reason,
                    textDirection: directionOf(o.reason, Directionality.of(context)),
                    textAlign: startAlign(context),
                    style: context.text.labelSmall?.copyWith(color: t.textMuted),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// Where a pull request would go: the remote and its URL, and whether `gh` is signed in.
class _Hosting extends StatelessWidget {
  const _Hosting({required this.delivery});
  final RunDelivery delivery;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final h = delivery.hosting;
    return Padding(
      key: const ValueKey('delivery-hosting'),
      padding: const EdgeInsets.only(top: NasaqSpace.s2),
      child: h == null
          ? Text(s.noRemote, style: context.text.labelSmall?.copyWith(color: t.textMuted))
          : Wrap(
              spacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                NasaqIcon('repo', size: 12, color: t.textMuted),
                MonoText(h.url.isEmpty ? h.remote : '${h.remote} ${h.url}', size: 11, color: t.textMuted),
                if (h.gh.isNotEmpty)
                  Text(s.ghState(h.gh), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
              ],
            ),
    );
  }
}

/// Auto-delivery: whether it is on, whether this run qualifies, and why.
class _Auto extends StatelessWidget {
  const _Auto({required this.auto});
  final DeliveryAuto auto;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Column(
      key: const ValueKey('delivery-auto'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(
          '${s.autoDeliveryTitle} · ${s.autoDeliveryState(auto.enabled, auto.eligible)}',
          style: context.text.labelSmall?.copyWith(color: t.textMuted),
        ),
        for (final r in auto.reasons)
          Text(
            r,
            textDirection: directionOf(r, Directionality.of(context)),
            textAlign: startAlign(context),
            style: context.text.labelSmall?.copyWith(color: t.textSubtle),
          ),
      ],
    );
  }
}

/// The target moved and files conflict with the run branch: which, and what to do.
class _Conflict extends StatelessWidget {
  const _Conflict({required this.delivery});
  final RunDelivery delivery;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final files = delivery.sync?.conflicts ?? const <String>[];
    return Column(
      key: const ValueKey('delivery-conflict'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        InlineNote(s.deliveryConflictLead(delivery.branch, delivery.target)),
        for (final f in files)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: MonoText(f, key: ValueKey('delivery-conflict-$f'), size: 12, color: t.danger),
          ),
        if (delivery.error != null) ...[
          const SizedBox(height: NasaqSpace.s1),
          Text(delivery.error!, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
        ],
      ],
    );
  }
}

/// Nothing was delivered: the error, and the project checks that failed.
class _Failed extends StatelessWidget {
  const _Failed({required this.delivery});
  final RunDelivery delivery;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final failed = delivery.checks.where((c) => !c.ok).toList();
    return Column(
      key: const ValueKey('delivery-failed'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        InlineNote(delivery.error == null ? s.deliveryFailedLead : s.deliveryFailedWith(delivery.error!)),
        if (failed.isNotEmpty) ...[const SizedBox(height: NasaqSpace.s1), CheckList(layer: 'g4', checks: failed)],
      ],
    );
  }
}

/// The delivery's steps in order: each one that ended with what it did, the one running now, and
/// those still to come.
class DeliveryProgress extends StatelessWidget {
  const DeliveryProgress({super.key, required this.delivery, this.running});
  final RunDelivery delivery;

  /// The step that has begun and not ended (`step_started`), if any.
  final String? running;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final d = delivery;
    final names = [...?deliverySteps[d.method]];
    for (final st in d.steps) {
      if (!names.contains(st.step)) names.add(st.step);
    }
    if (running != null && !names.contains(running)) names.add(running!);
    return Column(
      key: const ValueKey('delivery-steps'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final n in names)
          Builder(
            builder: (context) {
              final st = d.stepOf(n);
              final running = d.delivering && n == this.running && st == null;
              final Widget mark = st != null
                  ? NasaqIcon(st.ok ? 'check' : 'error', size: 14, color: st.ok ? t.success : t.danger)
                  : running
                  ? const NasaqMark(size: 14, loading: true)
                  : NasaqIcon('clock', size: 14, color: t.textSubtle);
              final note = st?.note ?? '';
              return Padding(
                key: ValueKey(
                  'delivery-step-$n-${st == null ? (running ? 'running' : 'todo') : (st.ok ? 'ok' : 'failed')}',
                ),
                padding: const EdgeInsets.symmetric(vertical: 2),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox(width: 18, child: mark),
                    const SizedBox(width: NasaqSpace.s2),
                    SizedBox(
                      width: 160,
                      child: Text(
                        s.deliveryStep(n),
                        style: context.text.bodySmall?.copyWith(color: st == null && !running ? t.textSubtle : t.text),
                      ),
                    ),
                    if (note.isNotEmpty)
                      Expanded(
                        child: Text(
                          note,
                          textDirection: directionOf(note, Directionality.of(context)),
                          textAlign: startAlign(context),
                          style: context.text.bodySmall?.copyWith(color: t.textMuted),
                        ),
                      ),
                  ],
                ),
              );
            },
          ),
      ],
    );
  }
}

/// How the run was delivered: the merge commit on the target, or the pull request with its link;
/// then what was cleaned up and what was kept.
class DeliveryResult extends StatelessWidget {
  const DeliveryResult({super.key, required this.delivery, required this.runBranch});
  final RunDelivery delivery;
  final String runBranch;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final d = delivery;
    final pr = d.pr;
    final children = <Widget>[];
    if (d.method == 'pr' && pr != null) {
      children.addAll([
        Text(
          s.deliveredPr(pr.number, pr.draft),
          key: const ValueKey('delivered-pr'),
          style: context.text.titleSmall?.copyWith(color: t.success),
        ),
        if (pr.title.isNotEmpty)
          Text(
            pr.title,
            textDirection: directionOf(pr.title, Directionality.of(context)),
            textAlign: startAlign(context),
            style: context.text.bodySmall,
          ),
        if (pr.url.isNotEmpty) ...[
          const SizedBox(height: NasaqSpace.s1),
          MonoText(pr.url, key: const ValueKey('pr-url'), size: 12, color: t.info),
          const SizedBox(height: NasaqSpace.s1),
          Wrap(
            spacing: NasaqSpace.s2,
            children: [
              OutlinedButton.icon(
                key: const ValueKey('open-pr'),
                onPressed: () {
                  final u = Uri.tryParse(pr.url);
                  if (u != null) launchUrl(u);
                },
                icon: NasaqIcon('arrow-up-right', size: 14, color: t.text),
                label: Text(s.openPr),
              ),
              TextButton.icon(
                key: const ValueKey('copy-pr'),
                onPressed: () {
                  Clipboard.setData(ClipboardData(text: pr.url));
                  ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text(s.linkCopied)));
                },
                icon: NasaqIcon('copy', size: 14, color: t.text),
                label: Text(s.copyLink),
              ),
            ],
          ),
        ],
        const SizedBox(height: NasaqSpace.s1),
        Text(
          s.prKeepsBranch(d.push?.branch ?? runBranch),
          style: context.text.labelSmall?.copyWith(color: t.textMuted),
        ),
        Text(s.neverMergesPr, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
      ]);
    } else {
      children.addAll([
        Row(
          children: [
            Flexible(
              child: Text(
                s.deliveredMerge(d.target),
                key: const ValueKey('delivered-merge'),
                style: context.text.titleSmall?.copyWith(color: t.success),
              ),
            ),
            if (d.merge != null) ...[
              const SizedBox(width: NasaqSpace.s2),
              MonoText(shortSha(d.merge), key: const ValueKey('merge-sha'), size: 12, color: t.success),
            ],
          ],
        ),
        Text(s.runBranchGone, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
      ]);
    }
    if (d.records != null) {
      children.add(
        Row(
          children: [
            Text(s.recordsCommitted, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
            const SizedBox(width: NasaqSpace.s1),
            MonoText(shortSha(d.records), size: 11, color: t.textMuted),
          ],
        ),
      );
    }
    final p = d.pruned;
    if (p != null) {
      children.add(
        Text(
          s.prunedLine(p.worktrees, p.branches.length),
          key: const ValueKey('delivery-pruned'),
          style: context.text.labelSmall?.copyWith(color: t.textMuted),
        ),
      );
      for (final k in p.kept) {
        children.add(
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(s.keptLabel, style: context.text.labelSmall?.copyWith(color: t.warning)),
              const SizedBox(width: NasaqSpace.s1),
              MonoText(k.branch, size: 11, color: t.warning),
              const SizedBox(width: NasaqSpace.s1),
              Expanded(
                child: Text(k.reason, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
              ),
            ],
          ),
        );
      }
    }
    return Column(
      key: const ValueKey('delivery-result'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    );
  }
}

// ---- The run report ----

/// The run's report and delivery: G4 first, then the metrics for the run and per brick, then
/// `report.md` (the pull request's body) on demand.
class RunReportPanel extends StatefulWidget {
  const RunReportPanel({super.key, required this.model});
  final ExecutionModel model;

  @override
  State<RunReportPanel> createState() => _RunReportPanelState();
}

class _RunReportPanelState extends State<RunReportPanel> {
  bool _markdown = false;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final model = widget.model;
    final report = model.report;
    final m = report?.metrics;
    const gap = SizedBox(height: NasaqSpace.s3);
    return SingleChildScrollView(
      key: const ValueKey('run-report-panel'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (model.run?.waved ?? false)
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: TextButton.icon(
                key: const ValueKey('back-to-run'),
                onPressed: () => model.select(null),
                icon: Transform.flip(flipX: true, child: NasaqIcon('chevron-right', size: 14, color: t.text)),
                label: Text(s.backToRun),
              ),
            ),
          DeliveryCard(model: model),
          gap,
          RunSection(
            key: const ValueKey('run-metrics'),
            title: s.metricsTitle,
            child: m == null
                ? Text(
                    report == null ? s.reportLoading : s.reportNotYet,
                    style: context.text.bodySmall?.copyWith(color: t.textMuted),
                  )
                : RunMetricsView(metrics: m),
          ),
          if (model.run?.costs case final c?) ...[
            gap,
            RunSection(
              key: const ValueKey('report-costs'),
              title: s.costsTitle,
              child: RunCostsView(costs: c),
            ),
          ],
          if (m != null && m.bricks.isNotEmpty) ...[
            gap,
            RunSection(
              key: const ValueKey('brick-metrics'),
              title: s.perBrickTitle,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [for (final b in m.bricks) BrickMetricsRow(metrics: b, onTap: () => model.select(b.brick))],
              ),
            ),
          ],
          if (report != null && report.markdown.isNotEmpty) ...[
            gap,
            RunSection(
              key: const ValueKey('report-md'),
              title: s.runReportTitle,
              trailing: TextButton(
                key: const ValueKey('toggle-report-md'),
                onPressed: () => setState(() => _markdown = !_markdown),
                child: Text(_markdown ? s.hideReportMd : s.showReportMd),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(s.reportIsPrBody, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                  if (report.path.isNotEmpty) MonoText(report.path, size: 11, color: t.textSubtle),
                  if (_markdown) ...[
                    const SizedBox(height: NasaqSpace.s2),
                    KeyedSubtree(key: const ValueKey('report-markdown'), child: MarkdownText(report.markdown)),
                  ],
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// A figure of the run report: its name, its value and a line of detail.
class MetricTile extends StatelessWidget {
  const MetricTile({super.key, required this.label, required this.value, this.detail = '', this.tone});
  final String label, value, detail;
  final Color? tone;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      constraints: const BoxConstraints(minWidth: 168, maxWidth: 240),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.raised,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: tone ?? t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: 2),
          Text(value, style: context.text.titleMedium?.copyWith(color: tone ?? t.text)),
          if (detail.isNotEmpty) Text(detail, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
        ],
      ),
    );
  }
}

/// The run's totals as tiles: first-pass yield, cost and review minutes against the estimate,
/// attempts, escape rate, touch-set violations and time; then who spent what.
class RunMetricsView extends StatelessWidget {
  const RunMetricsView({super.key, required this.metrics});
  final RunMetrics metrics;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final x = metrics.totals;
    final costRatio = x.costVsEstimate;
    final reviewRatio = x.reviewVsEstimate;
    return Column(
      key: const ValueKey('run-metrics-view'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          runSpacing: NasaqSpace.s2,
          children: [
            MetricTile(
              key: const ValueKey('metric-fpy'),
              label: s.firstPassYield,
              value: percentOf(context, x.firstPassYield),
              detail: s.bricksEnded(x.done, x.bricks, x.blocked, x.skipped),
            ),
            MetricTile(
              key: const ValueKey('metric-cost'),
              label: s.costVsEstimate,
              value: money(context, x.costUsd),
              detail: [
                s.estimateOf(money(context, x.estimateUsd)),
                if (costRatio != null) percentOf(context, costRatio),
              ].join(' · '),
              tone: costRatio != null && costRatio > 1 ? t.warning : null,
            ),
            MetricTile(
              key: const ValueKey('metric-review'),
              label: s.reviewVsEstimate,
              value: x.reviewMin == null ? '–' : s.minutesShort(x.reviewMin!),
              detail: [
                if (x.estimateReviewMin != null) s.estimateOf(s.minutesShort(x.estimateReviewMin!)),
                if (reviewRatio != null) percentOf(context, reviewRatio),
              ].join(' · '),
              tone: reviewRatio != null && reviewRatio > 1 ? t.warning : null,
            ),
            MetricTile(
              key: const ValueKey('metric-attempts'),
              label: s.attemptsTitle,
              value: '${x.attempts}',
              detail: s.attemptsForBricks(x.bricks),
            ),
            MetricTile(
              key: const ValueKey('metric-escape'),
              label: s.escapeRate,
              value: percentOf(context, x.escapeRate),
              detail: s.escapedCount(x.escaped),
              tone: x.escaped > 0 ? t.warning : null,
            ),
            MetricTile(
              key: const ValueKey('metric-touch-set'),
              label: s.touchSetViolations,
              value: '${x.touchSetViolations}',
              tone: x.touchSetViolations > 0 ? t.danger : null,
            ),
            MetricTile(
              key: const ValueKey('metric-time'),
              label: s.timeLabel,
              value: x.secs == null ? '–' : s.secsShort(x.secs!),
              detail: x.gateWaitSecs == null ? '' : s.waitedForPeople(s.secsShort(x.gateWaitSecs!)),
            ),
          ],
        ),
        const SizedBox(height: NasaqSpace.s2),
        Text(
          s.runCostSplit(
            money(context, x.builderUsd),
            money(context, x.verifierUsd),
            money(context, x.coordinatorUsd),
            money(context, x.plannerUsd),
          ),
          key: const ValueKey('run-cost-split'),
          style: context.text.bodySmall?.copyWith(color: t.textMuted),
        ),
        if (x.unpriced) ...[const SizedBox(height: NasaqSpace.s1), InlineNote(s.unpricedRunNote, danger: false)],
      ],
    );
  }
}

/// One brick's result in the run report: its state, whether it passed first time (or how often it
/// was reworked), whether a defect escaped it, its route, and cost, turns and review minutes
/// against their estimates.
class BrickMetricsRow extends StatelessWidget {
  const BrickMetricsRow({super.key, required this.metrics, this.onTap, this.showCode = true});
  final BrickMetrics metrics;
  final VoidCallback? onTap;
  final bool showCode;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final b = metrics;
    final route = b.changedRoute ? '${b.startRoute} → ${b.route}' : (b.route ?? b.startRoute ?? '');
    final facts = [
      s.brickAttempts(b.attempts),
      s.costOfEstimate(money(context, b.costUsd), money(context, b.estimateUsd)),
      if (b.turns != null) s.turnsOfEstimate(b.turns!, b.estimateTurns),
      if (b.reviewMin != null) s.reviewOfEstimate(b.reviewMin!, b.estimateReviewMin),
      if (b.touchSetViolations > 0) s.violationsCount(b.touchSetViolations),
    ];
    final body = Padding(
      padding: const EdgeInsets.all(NasaqSpace.s2),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: 2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (showCode) MonoText(b.brick, size: 12, weight: FontWeight.w500),
              if (showCode && b.title.isNotEmpty)
                Text(
                  b.title,
                  textDirection: directionOf(b.title, Directionality.of(context)),
                  style: context.text.bodySmall,
                ),
              NodeStatusChip(b.state),
              if (b.firstPass)
                TagChip(s.firstPassTag, key: ValueKey('first-pass-${b.brick}'), bg: t.successSoft, fg: t.success)
              else if (b.rework > 0)
                TagChip(s.reworkedTimes(b.rework), bg: t.warningSoft, fg: t.warning),
              if (b.escaped) TagChip(s.escapedTag, key: ValueKey('escaped-${b.brick}'), bg: t.dangerSoft, fg: t.danger),
              if (b.escalated) TagChip(s.escalatedTag, bg: t.infoSoft, fg: t.info),
              if (b.sameModelReview) TagChip(s.sameModelTitle, bg: t.warningSoft, fg: t.warning),
              if (b.unpriced) TagChip(s.unpricedTag, bg: t.raised, fg: t.textMuted),
              if (route.isNotEmpty) MonoText(route, size: 11, color: t.textMuted),
            ],
          ),
          const SizedBox(height: 2),
          Text(facts.join(' · '), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          if (b.failedOn.isNotEmpty)
            Row(
              children: [
                Text(s.failedOnLabel, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
                const SizedBox(width: NasaqSpace.s1),
                MonoText(b.failedOn.join(', '), size: 11, color: t.textSubtle),
              ],
            ),
        ],
      ),
    );
    return Padding(
      key: ValueKey('metrics-row-${b.brick}'),
      padding: const EdgeInsets.only(bottom: NasaqSpace.s1),
      child: Material(
        color: t.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          side: BorderSide(color: t.border),
        ),
        child: onTap == null
            ? body
            : InkWell(onTap: onTap, borderRadius: BorderRadius.circular(NasaqRadius.md), child: body),
      ),
    );
  }
}
