import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/execution_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart' show SubHeading, startAlign;
import 'intake_widgets.dart' show InlineNote;
import 'plan_view.dart' show PlanCard;
import 'plan_widgets.dart' show NodeStatusChip, PlanRiskChip;
import 'run_delivery.dart';
import 'run_hardening.dart';
import 'run_review.dart';
import 'run_reviews.dart';
import 'run_waves.dart';
import 'run_widgets.dart';

/// Below this width the brick list goes above the brick instead of beside it.
const _sideBySide = 960.0;

/// The bricks that can be built now: in the live plan, `ready` or `rework`, assigned to a model
/// (not a person), in the order of the plan. The engine has the last word (`run_preflight`).
List<PlanNode> buildableBricks(WorkspaceSession session) {
  final plan = session.plan.plan;
  if (plan == null) return const [];
  final plus = session.assign.plus;
  return [
    for (final b in plan.bricks)
      if ((b.status == 'ready' || b.status == 'rework') &&
          session.execution.brick(b.id) == null &&
          !(plus?.assignments[b.id]?.human ?? false))
        b,
  ];
}

/// The Run view (Al-Banna and Al-Mudaqqiq, M8; Al-Munassiq, M9). On the side, the bricks waiting
/// for you, a run of the whole plan, the bricks of the run and those ready to build; in the
/// middle, the selected brick: whether it can start, its state, the decision a person takes on it,
/// the builder's live steps, its limits, the check results, the review on a different model and
/// the evidence. A waves run with no brick selected shows the whole run: its waves as lanes, the
/// budget, integration and the Git graph. The engine builds, checks and decides what may happen;
/// this view sends commands and draws replies.
class RunView extends StatelessWidget {
  const RunView({super.key, required this.session, this.onOpenPlan});
  final WorkspaceSession session;

  /// Opens the Plan view at a brick.
  final ValueChanged<String>? onOpenPlan;

  ExecutionModel get model => session.execution;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    if (!model.loaded) return const Center(child: NasaqMark(size: 40, loading: true));
    if (!model.supported) {
      return Padding(
        padding: const EdgeInsets.all(NasaqSpace.s6),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(s.runView, style: context.text.displaySmall),
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(s.executionUnsupported, danger: false),
          ],
        ),
      );
    }
    return LayoutBuilder(
      builder: (context, box) {
        final wide = box.maxWidth >= _sideBySide;
        final side = _SideList(session: session);
        final main = _main(context);
        const padding = EdgeInsets.all(NasaqSpace.s6);
        if (!wide) {
          // Narrow: the header, the lists and the brick scroll as one column.
          return SingleChildScrollView(
            key: const ValueKey('run-view'),
            padding: padding,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                _RunHeader(model: model),
                const SizedBox(height: NasaqSpace.s4),
                side,
                const SizedBox(height: NasaqSpace.s4),
                main,
              ],
            ),
          );
        }
        return Padding(
          key: const ValueKey('run-view'),
          padding: padding,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _RunHeader(model: model),
              const SizedBox(height: NasaqSpace.s4),
              Expanded(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    SizedBox(width: 320, child: SingleChildScrollView(child: side)),
                    const SizedBox(width: NasaqSpace.s4),
                    Expanded(child: main),
                  ],
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _main(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final code = model.selected;
    if (code == planRunKey) return WavesStartPanel(model: model);
    if (code == reviewQueueKey) return ReviewQueuePanel(model: model);
    if (code == runReportKey && model.run != null) return RunReportPanel(model: model);
    // A single run that ended shows its report and G4 until a brick is picked.
    if (code == null && model.run != null && !model.run!.waved && model.run!.finished) {
      return RunReportPanel(model: model);
    }
    if (code == null && (model.run?.waved ?? false)) return WavesRunPanel(model: model, onOpenPlan: onOpenPlan);
    if (code == null) {
      return Center(
        child: Text(
          model.run == null ? s.noRunLead : s.selectBrickToRun,
          key: const ValueKey('run-select-hint'),
          textAlign: TextAlign.center,
          style: context.text.bodyMedium?.copyWith(color: t.textMuted),
        ),
      );
    }
    return BrickPanel(session: session, code: code, onOpenPlan: onOpenPlan);
  }
}

/// The run's id, status, branch, cost against the cap and warnings, with *Stop* while it runs.
class _RunHeader extends StatelessWidget {
  const _RunHeader({required this.model});
  final ExecutionModel model;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final run = model.run;
    final title = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.runView, style: context.text.displaySmall),
        const SizedBox(height: NasaqSpace.s1),
        Text(
          run?.waved ?? false ? s.runWavesLead : s.runLead,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: context.text.bodyMedium?.copyWith(color: t.textMuted),
        ),
        const SizedBox(height: NasaqSpace.s2),
        if (run == null)
          Text(
            s.noBrickRunYet,
            key: const ValueKey('no-run'),
            style: context.text.labelMedium?.copyWith(color: t.textMuted),
          )
        else
          Wrap(
            key: const ValueKey('run-header'),
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (run.running)
                Container(
                  width: 8,
                  height: 8,
                  decoration: BoxDecoration(color: t.dot, shape: BoxShape.circle),
                ),
              MonoText(run.id, size: 13, weight: FontWeight.w500),
              RunStatusChip(run.waitingForDay ? 'next_day' : run.status),
              if (run.cycle case final c?) CycleChip(c),
              if (run.branch.isNotEmpty)
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    NasaqIcon('branch', size: 13, color: t.textMuted),
                    const SizedBox(width: 3),
                    MonoText(run.branch, size: 12, color: t.textMuted),
                  ],
                ),
              TagChip(
                s.runCost(money(context, run.costUsd ?? 0), run.capUsd == null ? null : money(context, run.capUsd)),
                key: const ValueKey('run-cost'),
                bg: t.raised,
                fg: t.text,
              ),
              if (costsLine(context, run.costs) case final line when line.isNotEmpty)
                TagChip(line, key: const ValueKey('run-costs-line'), bg: t.raised, fg: t.textMuted),
              if (run.unpriced) TagChip(s.unpricedRunNote, bg: t.warningSoft, fg: t.warning),
              if (run.waved)
                TagChip(
                  s.hostLabel(run.host?.kind ?? '', run.host?.pid, run.host?.alive ?? false),
                  key: const ValueKey('run-host'),
                  bg: run.host?.alive ?? false ? t.raised : t.warningSoft,
                  fg: run.host?.alive ?? false ? t.textMuted : t.warning,
                ),
            ],
          ),
        if (run != null && run.waved && !run.finished)
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s1),
            child: Text(
              s.detachNote,
              key: const ValueKey('detach-note'),
              style: context.text.labelSmall?.copyWith(color: t.textSubtle),
            ),
          ),
        if (run != null)
          for (final w in run.warnings)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s1),
              child: InlineNote(w, danger: false),
            ),
      ],
    );
    final stopping = model.stopping;
    if (run != null && run.waved) return _wavesControls(context, title, run);
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(child: title),
        if (run != null && run.running) ...[
          const SizedBox(width: NasaqSpace.s4),
          Flexible(
            child: OutlinedButton.icon(
              key: const ValueKey('run-stop'),
              onPressed: stopping ? null : model.stop,
              icon: NasaqIcon('stop', size: 14, color: stopping ? t.textSubtle : t.text),
              label: Text(stopping ? s.stoppingRun : s.stopRun, maxLines: 1, overflow: TextOverflow.ellipsis),
            ),
          ),
        ],
      ],
    );
  }
}

extension on _RunHeader {
  /// A waves run's controls: pause new bricks while it runs, resume it when a person (or the
  /// providers) paused it, stop it. At a budget pause the decision card takes over: no resume here.
  Widget _wavesControls(BuildContext context, Widget title, ExecutionRun run) {
    final s = context.s;
    final t = context.tokens;
    final busy = model.busyWith(run.id);
    final pause = run.pause;
    final canPause = run.status == 'running' || run.status == 'waiting';
    final canResume = run.paused && !(pause?.budget ?? false);
    final canStop = !run.finished;
    final result = model.results[run.id];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(child: title),
            const SizedBox(width: NasaqSpace.s4),
            Flexible(
              child: Wrap(
                alignment: WrapAlignment.end,
                spacing: NasaqSpace.s2,
                runSpacing: NasaqSpace.s2,
                children: [
                  if (canResume)
                    FilledButton.icon(
                      key: const ValueKey('run-resume'),
                      onPressed: busy ? null : model.resume,
                      icon: NasaqIcon('play', size: 14, color: busy ? t.textSubtle : context.colors.onPrimary),
                      label: Text(s.resumeNewBricks),
                    ),
                  if (canPause)
                    OutlinedButton.icon(
                      key: const ValueKey('run-pause'),
                      onPressed: busy ? null : model.pause,
                      icon: NasaqIcon('pause', size: 14, color: busy ? t.textSubtle : t.text),
                      label: Text(s.pauseNewBricks),
                    ),
                  if (canStop)
                    TextButton.icon(
                      key: const ValueKey('run-stop'),
                      onPressed: busy || model.stopping ? null : model.stop,
                      icon: NasaqIcon('stop', size: 14, color: model.stopping ? t.textSubtle : t.text),
                      label: Text(model.stopping ? s.stoppingRun : s.stopRun),
                    ),
                ],
              ),
            ),
          ],
        ),
        if (result != null && !result.ok) ...[
          const SizedBox(height: NasaqSpace.s2),
          InlineNote(executionRefusal(context, result)),
        ],
      ],
    );
  }
}

/// The bricks waiting for you, the bricks of the run, and those ready to build.
class _SideList extends StatelessWidget {
  const _SideList({required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final m = session.execution;
    final run = m.run;
    final queue = m.queue ?? const <ReviewQueueItem>[];
    final ready = buildableBricks(session);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        RunSection(
          key: const ValueKey('review-queue'),
          title: s.reviewQueue,
          tone: queue.isEmpty ? null : t.warning,
          trailing: queue.isEmpty ? null : TagChip('${queue.length}', bg: t.warningSoft, fg: t.warning),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (m.capacity case final c?)
                Padding(
                  padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                  child: Text(
                    [
                      c.none ? s.noReviewTimeToday : s.reviewUsedToday(c.reviewedTodayMin, c.minutesPerDay),
                      s.minutesLeftToday(c.leftMin),
                    ].join(' · '),
                    key: const ValueKey('side-capacity'),
                    style: context.text.labelSmall?.copyWith(color: c.over ? t.warning : t.textMuted),
                  ),
                ),
              if (run != null && run.waitingForDay && run.cycle?.resumeUnix != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                  child: Text(
                    s.queueNextDay(run.id, utcStamp(run.cycle!.resumeUnix!)),
                    key: const ValueKey('side-next-day'),
                    style: context.text.labelSmall?.copyWith(color: t.warning),
                  ),
                ),
              ReviewQueueList(
                items: queue,
                selected: m.selected == reviewQueueKey ? m.reviewing : null,
                onSelect: (brick) {
                  m.select(reviewQueueKey);
                  m.openReview(brick);
                },
              ),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(
                  key: const ValueKey('open-review-queue'),
                  onPressed: m.selected == reviewQueueKey ? null : () => m.select(reviewQueueKey),
                  icon: NasaqIcon('eye', size: 14, color: m.selected == reviewQueueKey ? t.textSubtle : t.text),
                  label: Text(s.openReviewQueue),
                ),
              ),
            ],
          ),
        ),
        if (run == null || !run.waved || run.finished) ...[
          const SizedBox(height: NasaqSpace.s3),
          RunSection(
            key: const ValueKey('whole-plan'),
            title: s.wholePlanTitle,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(s.wholePlanLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                const SizedBox(height: NasaqSpace.s1),
                Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: TextButton.icon(
                    key: const ValueKey('whole-plan-preview'),
                    onPressed: () => m.select(planRunKey),
                    icon: NasaqIcon('runs', size: 14, color: t.text),
                    label: Text(s.previewWholePlan),
                  ),
                ),
              ],
            ),
          ),
        ],
        if (run != null && run.bricks.isNotEmpty) ...[
          const SizedBox(height: NasaqSpace.s3),
          RunSection(
            key: const ValueKey('run-bricks'),
            title: s.inThisRun,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (run.finished || m.delivery != null)
                  BrickListRow(
                    key: const ValueKey('run-report-row'),
                    code: run.id,
                    title: s.reportAndDelivery,
                    selected: m.selected == runReportKey || (m.selected == null && !run.waved),
                    onTap: () => m.select(runReportKey),
                    badges: [if (m.delivery case final d?) DeliveryStatusChip(d.status)],
                  ),
                if (run.waved)
                  BrickListRow(
                    key: const ValueKey('run-overview'),
                    code: run.id,
                    title: s.runOverview,
                    selected: m.selected == null,
                    onTap: () => m.select(null),
                    badges: [RunStatusChip(run.status)],
                    detail: s.wavesProgress(run.doneCount, run.bricks.length),
                  ),
                for (final b in run.bricks)
                  BrickListRow(
                    key: ValueKey('run-brick-${b.brick}'),
                    code: b.brick,
                    title: b.title,
                    selected: m.selected == b.brick,
                    onTap: () => m.select(b.brick),
                    badges: [
                      NodeStatusChip(b.state),
                      for (final g in b.gates)
                        if (g.status != 'pending') BrickGateChip(g),
                      if (b.isolation case final iso? when iso.fellBack || iso.container) TierChip(iso),
                      if (run.cycle?.held.contains(b.brick) ?? false)
                        TagChip(s.heldForReviewTime, bg: t.warningSoft, fg: t.warning),
                    ],
                    detail: [
                      s.brickAttemptOf(b.attempt, b.maxAttempts),
                      if (b.used.costUsd != null) money(context, b.used.costUsd),
                    ].join(' · '),
                  ),
              ],
            ),
          ),
        ],
        const SizedBox(height: NasaqSpace.s3),
        RunSection(
          key: const ValueKey('ready-bricks'),
          title: s.readyToBuild,
          child: ready.isEmpty
              ? Text(s.readyToBuildEmpty, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (final b in ready)
                      BrickListRow(
                        key: ValueKey('ready-${b.id}'),
                        code: b.id,
                        title: b.title,
                        selected: m.selected == b.id,
                        onTap: () => m.select(b.id),
                        badges: [
                          NodeStatusChip(b.status),
                          if (b.risk.isNotEmpty && b.risk != 'low') PlanRiskChip(b.risk),
                        ],
                      ),
                  ],
                ),
        ),
      ],
    );
  }
}

/// One brick: whether it can start (before its first run), else its state, the decision a person
/// takes, the approval the builder waits for, the models, limits, live steps, checks, review and
/// evidence.
class BrickPanel extends StatefulWidget {
  const BrickPanel({super.key, required this.session, required this.code, this.onOpenPlan});
  final WorkspaceSession session;
  final String code;
  final ValueChanged<String>? onOpenPlan;

  @override
  State<BrickPanel> createState() => _BrickPanelState();
}

class _BrickPanelState extends State<BrickPanel> {
  bool _patch = false;

  ExecutionModel get model => widget.session.execution;

  @override
  void didUpdateWidget(BrickPanel old) {
    super.didUpdateWidget(old);
    if (old.code != widget.code) _patch = false;
  }

  Future<void> _togglePatch() async {
    if (_patch) return setState(() => _patch = false);
    if (model.evidence[widget.code]?.diff == null) await model.loadEvidence(widget.code, diff: true);
    if (mounted) setState(() => _patch = true);
  }

  @override
  Widget build(BuildContext context) {
    final b = model.brick(widget.code);
    if (b == null) return _StartPanel(session: widget.session, code: widget.code, onOpenPlan: widget.onOpenPlan);
    return _runPanel(context, b);
  }

  Widget _runPanel(BuildContext context, BrickRun b) {
    final s = context.s;
    final t = context.tokens;
    final live = model.liveOf(b.brick);
    final steps = live?.steps ?? const <BuildStep>[];
    final approvals = live?.pendingApprovals.toList() ?? const <BuildStep>[];
    final (self, layer1) = brickChecks(model, b.brick);
    final verdict = live?.verdict;
    final review = verdict?.review ?? model.evidence[b.brick]?.evidence?.review ?? model.details[b.brick]?.review;
    final ev = model.evidence[b.brick];
    final branch = model.run?.brick(b.brick) != null ? model.run!.branch : '';
    final gap = const SizedBox(height: NasaqSpace.s3);
    final waved = (model.run?.waved ?? false) && model.run!.brick(b.brick) != null;
    final isolation = b.isolation ?? live?.isolation ?? ev?.evidence?.isolation;
    return SingleChildScrollView(
      key: ValueKey('brick-panel-${b.brick}'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (waved)
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: TextButton.icon(
                key: const ValueKey('back-to-run'),
                onPressed: () => model.select(null),
                icon: Transform.flip(flipX: true, child: NasaqIcon('chevron-right', size: 14, color: t.text)),
                label: Text(s.backToRun),
              ),
            ),
          PlanCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Wrap(
                  spacing: NasaqSpace.s2,
                  runSpacing: NasaqSpace.s1,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    MonoText(b.brick, size: 15, weight: FontWeight.w500),
                    NodeStatusChip(b.state),
                    Text(
                      s.brickAttemptOf(b.attempt, b.maxAttempts),
                      key: const ValueKey('brick-attempt'),
                      style: context.text.labelSmall?.copyWith(color: t.textMuted),
                    ),
                    for (final g in b.gates) BrickGateChip(g),
                    if (isolation != null) TierChip(isolation),
                  ],
                ),
                const SizedBox(height: NasaqSpace.s1),
                Text(
                  b.title,
                  textDirection: directionOf(b.title, Directionality.of(context)),
                  textAlign: startAlign(context),
                  style: context.text.titleMedium,
                ),
                if (b.branch.isNotEmpty) ...[
                  const SizedBox(height: 2),
                  Row(
                    children: [
                      NasaqIcon('branch', size: 12, color: t.textSubtle),
                      const SizedBox(width: 3),
                      Flexible(child: MonoText(b.branch, size: 11, color: t.textSubtle, maxLines: 1)),
                      if (b.merge != null) ...[
                        const SizedBox(width: NasaqSpace.s2),
                        MonoText(
                          '→ ${branch.isEmpty ? '' : '$branch '}${b.merge!.substring(0, b.merge!.length.clamp(0, 7))}',
                          size: 11,
                          color: t.success,
                        ),
                      ],
                    ],
                  ),
                ],
                const SizedBox(height: NasaqSpace.s3),
                BrickStateTrack(state: b.state),
                const SizedBox(height: NasaqSpace.s3),
                ModelPair(builder: b.builder, verifier: b.verifier),
                if (b.gates.any((g) => g.decisions.isNotEmpty)) ...[
                  const SizedBox(height: NasaqSpace.s2),
                  GateHistory(model: model, brick: b),
                ],
              ],
            ),
          ),
          if (BrickDecisionCard.needed(b)) ...[
            gap,
            BrickDecisionCard(
              key: ValueKey('decide-${b.brick}-${b.awaitingGate?.gate ?? b.state}'),
              model: model,
              brick: b,
              runBranch: branch.isEmpty ? b.branch : branch,
            ),
          ],
          for (final a in approvals) ...[gap, BuildApprovalCard(model: model, brick: b.brick, step: a)],
          if (model.run?.cycle?.held.contains(b.brick) ?? false) ...[gap, NextDayCard(cycle: model.run!.cycle!)],
          gap,
          RunSection(
            key: const ValueKey('isolation-card'),
            title: s.isolationTitle,
            tone: isolation?.fellBack ?? false ? t.warning : null,
            child: isolation == null
                ? Text(s.isolationNotYet, style: context.text.bodySmall?.copyWith(color: t.textMuted))
                : IsolationView(isolation: isolation),
          ),
          if (waved) ...[gap, WavesBrickSection(model: model, brick: b, onOpenPlan: widget.onOpenPlan)],
          gap,
          LayoutBuilder(
            builder: (context, box) {
              final budget = RunSection(
                title: s.limits,
                child: BrickBudget(brick: b, budget: live?.budget),
              );
              final build = RunSection(
                key: const ValueKey('build-card'),
                title: s.buildSteps,
                trailing: b.running && b.state == 'building' ? const NasaqMark(size: 16, loading: true) : null,
                child: steps.isEmpty && b.attempt > 0 && !b.running
                    ? Text(s.buildStepsEarlier, style: context.text.bodySmall?.copyWith(color: t.textMuted))
                    : BuildStepList(steps: steps),
              );
              if (box.maxWidth < 720) return Column(children: [budget, gap, build]);
              return Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  SizedBox(width: 260, child: budget),
                  const SizedBox(width: NasaqSpace.s3),
                  Expanded(child: build),
                ],
              );
            },
          ),
          gap,
          RunSection(
            key: const ValueKey('checks-card'),
            title: s.checksTitle,
            child: ChecksPanel(self: self, layer1: layer1),
          ),
          gap,
          RunSection(
            key: const ValueKey('review-card'),
            title: s.reviewTitle,
            child: review == null
                ? Text(s.reviewPending, style: context.text.bodySmall?.copyWith(color: t.textMuted))
                : ReviewPanel(review: review, builderModel: b.builder.model),
          ),
          if (model.report?.metrics?.brick(b.brick) case final bm?) ...[
            gap,
            RunSection(
              key: const ValueKey('brick-metrics-card'),
              title: s.brickInReport,
              child: BrickMetricsRow(metrics: bm, showCode: false),
            ),
          ],
          gap,
          RunSection(
            key: const ValueKey('evidence-card'),
            title: s.evidenceTitle,
            child: ev == null
                ? Text(s.evidenceNone, style: context.text.bodySmall?.copyWith(color: t.textMuted))
                : EvidencePanel(message: ev, patchOpen: _patch, onShowPatch: ev.evidence == null ? null : _togglePatch),
          ),
        ],
      ),
    );
  }
}

/// A brick that hasn't run: what it would do (models, gates, limits, the checks layer 1 runs, the
/// run branch), what stops it, and the one action that builds it.
class _StartPanel extends StatelessWidget {
  const _StartPanel({required this.session, required this.code, this.onOpenPlan});
  final WorkspaceSession session;
  final String code;
  final ValueChanged<String>? onOpenPlan;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final m = session.execution;
    final node = session.plan.plan?.node(code);
    final pre = m.preflights[code];
    final busy = m.busyWith(code);
    final result = m.results[code];
    final canStart = pre?.ok ?? false;
    return SingleChildScrollView(
      key: ValueKey('start-panel-$code'),
      child: PlanCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s1,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                MonoText(code, size: 15, weight: FontWeight.w500),
                if (node != null) NodeStatusChip(node.status),
                if (node != null && node.risk.isNotEmpty) PlanRiskChip(node.risk),
              ],
            ),
            if (node != null) ...[
              const SizedBox(height: NasaqSpace.s1),
              Text(
                node.title,
                textDirection: directionOf(node.title, Directionality.of(context)),
                textAlign: startAlign(context),
                style: context.text.titleMedium,
              ),
              if (node.deliverable.isNotEmpty)
                Text(
                  node.deliverable,
                  textDirection: directionOf(node.deliverable, Directionality.of(context)),
                  textAlign: startAlign(context),
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
            ],
            SubHeading(s.preflightTitle),
            if (pre == null)
              const Align(alignment: AlignmentDirectional.centerStart, child: NasaqMark(size: 20, loading: true))
            else ...[
              if (pre.problems.isNotEmpty) ...[
                Text(s.cantStartYet, style: context.text.labelMedium?.copyWith(color: t.warning)),
                for (final p in pre.problems)
                  Padding(
                    key: const ValueKey('preflight-problem'),
                    padding: const EdgeInsets.only(top: 2),
                    child: InlineNote(p, danger: false),
                  ),
                const SizedBox(height: NasaqSpace.s2),
              ],
              ModelPair(builder: pre.builder, verifier: pre.verifier),
              if (pre.gates.isNotEmpty) ...[
                const SizedBox(height: NasaqSpace.s2),
                Wrap(spacing: NasaqSpace.s1, runSpacing: 2, children: [for (final g in pre.gates) BrickGateChip(g)]),
              ],
              const SizedBox(height: NasaqSpace.s2),
              Text(
                [
                  if (pre.limits.turns != null) '${s.turnsLabel} ${pre.limits.turns}',
                  if (pre.limits.costUsd != null) '${s.costLabelShort} ${money(context, pre.limits.costUsd)}',
                  if (pre.limits.minutes != null) '${s.timeLabel} ${s.secsShort(pre.limits.minutes! * 60)}',
                ].join(' · '),
                key: const ValueKey('preflight-limits'),
                style: context.text.bodySmall,
              ),
              if (pre.checks.isNotEmpty) ...[
                SubHeading(s.plannedChecks),
                for (final c in pre.checks)
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: Row(
                      children: [
                        Text(s.checkKind(c.kind), style: context.text.bodySmall),
                        const SizedBox(width: NasaqSpace.s2),
                        if (c.command != null)
                          Expanded(child: MonoText(c.command!, size: 11, color: t.textMuted, maxLines: 1)),
                      ],
                    ),
                  ),
              ],
              for (final w in pre.warnings)
                Padding(
                  padding: const EdgeInsets.only(top: NasaqSpace.s1),
                  child: InlineNote(w, danger: false),
                ),
            ],
            const SizedBox(height: NasaqSpace.s4),
            Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              children: [
                FilledButton.icon(
                  key: const ValueKey('build-start'),
                  onPressed: canStart && !busy ? () => m.start(code) : null,
                  icon: NasaqIcon('play', size: 14, color: canStart && !busy ? context.colors.onPrimary : t.textSubtle),
                  label: Text(
                    pre == null || pre.runBranch.isEmpty ? s.buildBrick(code) : s.buildBrickOn(code, pre.runBranch),
                  ),
                ),
                TextButton(
                  key: const ValueKey('preflight-check'),
                  onPressed: busy ? null : () => m.preflight(code),
                  child: Text(s.checkBeforeStart),
                ),
                if (onOpenPlan != null && node != null)
                  TextButton(onPressed: () => onOpenPlan!(code), child: Text(s.openInPlan)),
              ],
            ),
            if (result != null && !result.ok) ...[
              const SizedBox(height: NasaqSpace.s2),
              KeyedSubtree(
                key: ValueKey('start-error-${result.code ?? 'failed'}'),
                child: InlineNote(executionRefusal(context, result)),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
