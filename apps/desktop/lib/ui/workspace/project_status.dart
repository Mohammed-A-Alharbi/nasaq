import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/existing_model.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart';
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_widgets.dart' show NodeStatusChip;

/// The project as it is now (`reconcile`, pipeline.md §9.1), on the Board: Git (branch, `HEAD`,
/// how far from upstream, uncommitted changes), the plan, the bricks in flight, environment drift
/// and stale assignments, with what deserves a look first and *Refresh*. Reconcile changes nothing.
/// A folder that isn't a NASAQ project yet gets the offer to adopt it instead.
class ProjectStatusCard extends StatefulWidget {
  const ProjectStatusCard({super.key, required this.model, this.onAdopt, this.onOpenEnv, this.onOpenAssign});
  final ExistingModel model;

  /// Opens the adoption view.
  final VoidCallback? onAdopt;
  final VoidCallback? onOpenEnv, onOpenAssign;

  @override
  State<ProjectStatusCard> createState() => _ProjectStatusCardState();
}

class _ProjectStatusCardState extends State<ProjectStatusCard> {
  bool _details = false;

  ExistingModel get model => widget.model;

  @override
  Widget build(BuildContext context) {
    final st = model.state;
    if (!model.supported || (st == null && model.stateError == null)) return const SizedBox.shrink();
    if (st == null) {
      return _Frame(child: InlineNote(model.stateError!, key: const ValueKey('reconcile-error')));
    }
    if (model.needsAdoption) return _AdoptOffer(state: st, onAdopt: widget.onAdopt);
    return _status(context, st);
  }

  Widget _status(BuildContext context, ReconcileState st) {
    final s = context.s;
    final t = context.tokens;
    final g = st.git;
    final muted = context.text.bodySmall?.copyWith(color: t.textMuted);
    Widget fact(String key, String icon, Widget child, {Color? color}) => Row(
      key: ValueKey('status-$key'),
      mainAxisSize: MainAxisSize.min,
      children: [
        NasaqIcon(icon, size: 14, color: color ?? t.textMuted),
        const SizedBox(width: NasaqSpace.s1),
        child,
      ],
    );
    final facts = Wrap(
      spacing: NasaqSpace.s5,
      runSpacing: NasaqSpace.s2,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        if (g.repo)
          fact(
            'git',
            'branch',
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                MonoText(g.detached ? s.detachedHead : (g.branch ?? '?'), size: 12, weight: FontWeight.w500),
                if (g.shortHead.isNotEmpty) ...[
                  Text(' @ ', style: muted),
                  MonoText(g.shortHead, size: 12, color: t.textMuted),
                ],
                if (g.upstream != null && (g.ahead > 0 || g.behind > 0)) ...[
                  const SizedBox(width: NasaqSpace.s2),
                  Text(s.aheadBehind(g.ahead, g.behind), style: muted),
                ],
              ],
            ),
          )
        else
          fact('git', 'branch', Text(s.noGit, style: muted), color: t.warning),
        fact(
          'uncommitted',
          'edit',
          Text(
            s.uncommittedCount(g.uncommittedCount),
            style: context.text.bodySmall?.copyWith(color: g.uncommittedCount > 0 ? t.warning : t.textMuted),
          ),
          color: g.uncommittedCount > 0 ? t.warning : null,
        ),
        if (st.plan != null)
          fact(
            'plan',
            'tasks',
            Text(
              st.plan!.liveRev == null ? s.noLivePlan : s.livePlanRev(st.plan!.liveRev!, st.plan!.bricks),
              style: muted,
            ),
          ),
        fact(
          'in-flight',
          'runs',
          Text(
            s.inFlightCount(st.inFlight.length),
            style: context.text.bodySmall?.copyWith(color: st.inFlight.isEmpty ? t.textMuted : t.info),
          ),
          color: st.inFlight.isEmpty ? null : t.info,
        ),
        fact(
          'drift',
          'warning',
          Text(
            s.driftCount(st.drift.length),
            style: context.text.bodySmall?.copyWith(color: st.drift.isEmpty ? t.textMuted : t.warning),
          ),
          color: st.drift.isEmpty ? null : t.warning,
        ),
        fact(
          'stale',
          'agent',
          Text(
            s.staleCount(st.stale.length),
            style: context.text.bodySmall?.copyWith(color: st.stale.isEmpty ? t.textMuted : t.warning),
          ),
          color: st.stale.isEmpty ? null : t.warning,
        ),
      ],
    );

    final header = Row(
      children: [
        Expanded(
          child: Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.projectStatus, style: context.text.titleSmall),
              TagChip(
                st.ready ? s.projectIsReady : s.projectNotReady,
                key: ValueKey('project-ready-${st.ready}'),
                bg: st.ready ? t.successSoft : t.warningSoft,
                fg: st.ready ? t.success : t.warning,
              ),
              if (st.checkedUnix > 0) Text(s.checkedAgo(agoUnix(context, st.checkedUnix)), style: muted),
            ],
          ),
        ),
        TextButton(
          key: const ValueKey('status-details'),
          onPressed: () => setState(() => _details = !_details),
          child: Text(_details ? s.hideDetails : s.showDetails),
        ),
        Tooltip(
          message: s.refreshStatus,
          child: TextButton.icon(
            key: const ValueKey('reconcile-refresh'),
            onPressed: model.reconciling ? null : () => model.refresh(),
            icon: model.reconciling
                ? const NasaqMark(size: 14, loading: true)
                : NasaqIcon('search', size: 14, color: t.text),
            label: Text(s.checkAgain),
          ),
        ),
      ],
    );

    return _Frame(
      key: const ValueKey('project-status'),
      tone: st.issues.isEmpty ? null : t.warning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          header,
          const SizedBox(height: NasaqSpace.s2),
          facts,
          if (st.issues.isNotEmpty && !_details) ...[
            const SizedBox(height: NasaqSpace.s2),
            for (final i in st.issues.take(2)) _IssueLine(i),
            if (st.issues.length > 2)
              Padding(
                padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s5, top: 2),
                child: Text(s.moreIssues(st.issues.length - 2), style: muted),
              ),
          ],
          if (_details) ..._detail(context, st),
          if (model.stateError != null) ...[const SizedBox(height: NasaqSpace.s2), InlineNote(model.stateError!)],
        ],
      ),
    );
  }

  List<Widget> _detail(BuildContext context, ReconcileState st) {
    final s = context.s;
    final t = context.tokens;
    final g = st.git;
    final muted = context.text.labelSmall?.copyWith(color: t.textMuted);
    return [
      if (st.issues.isNotEmpty) ...[SubHeading(s.issuesTitle), for (final i in st.issues) _IssueLine(i)],
      if (g.uncommitted.isNotEmpty) ...[
        SubHeading(s.uncommittedTitle),
        for (final c in g.uncommitted)
          Padding(
            key: ValueKey('change-${c.path}'),
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
            child: Row(
              children: [
                SizedBox(width: 90, child: Text(s.gitChange(c.status), style: muted)),
                Flexible(child: MonoText(c.path, size: 12)),
              ],
            ),
          ),
        if (g.truncated) Text(s.listTruncated, style: muted),
      ],
      if (st.inFlight.isNotEmpty) ...[
        SubHeading(s.inFlightTitle),
        for (final b in st.inFlight)
          Padding(
            key: ValueKey('in-flight-${b.code}'),
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
            child: Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: 2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                MonoText(b.code, size: 12, weight: FontWeight.w500),
                Text(
                  b.title,
                  textDirection: directionOf(b.title, Directionality.of(context)),
                  textAlign: startAlign(context),
                  style: context.text.bodySmall,
                ),
                NodeStatusChip(b.status),
                if (b.touches.isNotEmpty) MonoText(b.touches.join(', '), size: 12, color: t.textMuted),
              ],
            ),
          ),
      ],
      if (st.drift.isNotEmpty) ...[
        SubHeading(
          s.envDriftTitle,
          trailing: widget.onOpenEnv == null
              ? null
              : TextButton(onPressed: widget.onOpenEnv, child: Text(s.openEnvironment)),
        ),
        for (final d in st.drift)
          Padding(
            key: ValueKey('drift-${d.what}'),
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
            child: Wrap(
              spacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                MonoText(d.what, size: 12, weight: FontWeight.w500),
                Text(s.driftKind(d.kind), style: muted),
                if (d.lock != null || d.now != null)
                  MonoText('${d.lock ?? '—'} → ${d.now ?? '—'}', size: 12, color: t.warning),
              ],
            ),
          ),
      ],
      if (st.stale.isNotEmpty) ...[
        SubHeading(
          s.assignAgainTitle,
          trailing: widget.onOpenAssign == null
              ? null
              : TextButton(onPressed: widget.onOpenAssign, child: Text(s.openAssignment)),
        ),
        for (final b in st.stale)
          Padding(
            key: ValueKey('stale-${b.brick}'),
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
            child: Row(
              children: [
                MonoText(b.brick, size: 12, weight: FontWeight.w500),
                const SizedBox(width: NasaqSpace.s2),
                Flexible(child: Text(b.reasons.join('; '), style: muted)),
              ],
            ),
          ),
      ],
    ];
  }
}

/// One thing reconcile found, with an icon by kind.
class _IssueLine extends StatelessWidget {
  const _IssueLine(this.issue);
  final ReconcileIssue issue;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (icon, color) = switch (issue.kind) {
      'drift' || 'not_ready' || 'no_git' => ('warning', t.warning),
      'in_flight' => ('runs', t.info),
      'gate_waiting' => ('help', t.warning),
      'stale' => ('agent', t.warning),
      'behind' => ('download', t.textMuted),
      _ => ('edit', t.textMuted),
    };
    return Padding(
      key: ValueKey('issue-${issue.kind}'),
      padding: const EdgeInsets.only(top: 2),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: NasaqIcon(icon, size: 14, color: color),
          ),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Text(
              issue.message,
              textDirection: directionOf(issue.message, Directionality.of(context)),
              textAlign: startAlign(context),
              style: context.text.bodySmall,
            ),
          ),
        ],
      ),
    );
  }
}

/// A folder NASAQ has never seen: *Adopt this repository*, with the promise that nothing in it
/// changes before approval.
class _AdoptOffer extends StatelessWidget {
  const _AdoptOffer({required this.state, this.onAdopt});
  final ReconcileState state;
  final VoidCallback? onAdopt;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final g = state.git;
    return _Frame(
      key: const ValueKey('adopt-offer'),
      tone: context.colors.primary,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          NasaqIcon('repo', size: 22, color: t.text),
          const SizedBox(width: NasaqSpace.s3),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(s.notAProjectTitle, style: context.text.titleSmall),
                const SizedBox(height: NasaqSpace.s1),
                Text(s.notAProjectLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                if (g.repo) ...[
                  const SizedBox(height: NasaqSpace.s1),
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      NasaqIcon('branch', size: 14, color: t.textMuted),
                      const SizedBox(width: NasaqSpace.s1),
                      MonoText('${g.branch ?? '?'} @ ${g.shortHead}', size: 12, color: t.textMuted),
                    ],
                  ),
                ],
                const SizedBox(height: NasaqSpace.s2),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    NasaqIcon('shield', size: 14, color: t.success),
                    const SizedBox(width: NasaqSpace.s1),
                    Flexible(
                      child: Text(
                        s.nothingChangesBeforeApproval,
                        key: const ValueKey('adopt-promise'),
                        style: context.text.bodySmall?.copyWith(color: t.text),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(width: NasaqSpace.s3),
          FilledButton.icon(
            key: const ValueKey('adopt-start'),
            onPressed: onAdopt,
            icon: NasaqIcon('repo', size: 16, color: context.colors.onPrimary),
            label: Text(s.adoptRepository),
          ),
        ],
      ),
    );
  }
}

/// The status card's frame: a raised surface, a status colour on the border when set.
class _Frame extends StatelessWidget {
  const _Frame({super.key, required this.child, this.tone});
  final Widget child;
  final Color? tone;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: tone ?? t.border),
      ),
      child: child,
    );
  }
}
