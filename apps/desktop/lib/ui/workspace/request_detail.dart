import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/draft.dart' show fileSize;
import '../../state/editor_tabs.dart';
import '../../state/intake_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'board_view.dart' show GateChip;
import 'capabilities_view.dart' show TagChip;
import 'existing_widgets.dart';
import 'intake_widgets.dart';
import 'requests_view.dart' show OpenSource;

/// One request in full (`get_task`): its text, who sent it, its preferences, how intake
/// classified it and why, and its sources. Each source shows how it was read and how well, what
/// was flagged, lines that tried to give instructions (ignored), and pages that still need a
/// model, with gate G0's action: *Read pages 4–6 with `model` (~$0.03)* → `approve_source_read`.
class RequestDetailView extends StatefulWidget {
  const RequestDetailView({
    super.key,
    required this.session,
    required this.tab,
    required this.onOpenSource,
    this.onOpenPlan,
    this.onOpenNode,
    this.onOpenGate,
  });
  final WorkspaceSession session;
  final RequestTab tab;
  final OpenSource onOpenSource;

  /// Opens the Plan view about this request (*Plan this request*, or its plan).
  final ValueChanged<String>? onOpenPlan;

  /// Opens the Plan view at a node the request matches or touches.
  final ValueChanged<String>? onOpenNode;

  /// Opens the view of a gate a flow stopped at (`G1`, `G2`, `G3`).
  final ValueChanged<String>? onOpenGate;

  @override
  State<RequestDetailView> createState() => _RequestDetailViewState();
}

class _RequestDetailViewState extends State<RequestDetailView> {
  final _keys = <String, GlobalKey>{};
  String? _focusShown;

  WorkspaceSession get session => widget.session;
  String get id => widget.tab.request;

  @override
  void initState() {
    super.initState();
    session.intake.loadTask(id);
    if (widget.onOpenPlan != null) session.plan.refreshRevisions();
    // After this frame: both notify the session at once.
    Future.microtask(_loadExisting);
  }

  /// On an existing project, what this request touches (`get_impact`).
  Future<void> _loadExisting() async {
    final ex = session.existing;
    if (!mounted || !ex.supported) return;
    if (ex.state == null) await ex.refresh();
    if (mounted && ex.supported && (ex.state?.existing ?? false)) await ex.loadImpact(id);
  }

  /// Scrolls to the focused source once its card is laid out.
  void _scrollToFocus() {
    final f = widget.tab.focus;
    if (f == null || f == _focusShown) return;
    final c = _keys[f]?.currentContext;
    if (c == null) return;
    _focusShown = f;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final ctx = _keys[f]?.currentContext;
      if (ctx != null && ctx.mounted) Scrollable.ensureVisible(ctx, duration: NasaqMotion.d2, alignment: 0.1);
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final intake = session.intake;
    final task = intake.details[id];
    final err = intake.detailErrors[id];
    if (task == null) {
      return Center(
        child: err == null
            ? const NasaqMark(size: 40, loading: true)
            : Padding(padding: const EdgeInsets.all(NasaqSpace.s8), child: InlineNote(err)),
      );
    }
    final sources = intake.sourcesOf(id);
    final when = agoUnix(context, task.createdUnix);
    // One primary action on the page: the first source read waiting for approval.
    var primaryUsed = false;
    final cards = <Widget>[];
    for (final src in sources) {
      final key = _keys.putIfAbsent(src.id, GlobalKey.new);
      final hasPrimary = !primaryUsed && src.needs.isNotEmpty;
      if (hasPrimary) primaryUsed = true;
      cards.add(
        Padding(
          key: key,
          padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
          child: SourceCard(
            source: src,
            intake: intake,
            focused: widget.tab.focus == src.id,
            primary: hasPrimary,
            onOpenText: (page) => widget.onOpenSource(src.id, name: src.name, page: page),
          ),
        ),
      );
    }
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _scrollToFocus();
    });
    Widget section(String title, List<Widget> children) => Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(title, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s3),
          ...children,
        ],
      ),
    );
    final c = task.classification;
    final prefs = task.preferences;
    return ListView(
      key: ValueKey('request-detail-$id'),
      padding: const EdgeInsets.all(NasaqSpace.s8),
      children: [
        Wrap(
          spacing: NasaqSpace.s3,
          runSpacing: NasaqSpace.s2,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            MonoText(task.id, size: 22, weight: FontWeight.w500),
            RequestStatusChip(task.status),
            if (when.isNotEmpty) Text(s.createdAt(when), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            if (widget.onOpenPlan != null) _planButton(context, task, primary: !primaryUsed),
          ],
        ),
        const SizedBox(height: NasaqSpace.s4),
        Container(
          padding: const EdgeInsets.all(NasaqSpace.s4),
          decoration: BoxDecoration(
            color: t.surface,
            borderRadius: BorderRadius.circular(NasaqRadius.lg),
            border: Border.all(color: t.border),
          ),
          child: SelectableText(
            task.text,
            textDirection: directionOf(task.text, Directionality.of(context)),
            style: context.text.bodyLarge,
          ),
        ),
        const SizedBox(height: NasaqSpace.s3),
        Wrap(
          spacing: NasaqSpace.s4,
          runSpacing: NasaqSpace.s1,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            if (task.submitter.id.isNotEmpty || task.submitter.kind.isNotEmpty)
              Row(
                key: const ValueKey('submitter'),
                mainAxisSize: MainAxisSize.min,
                children: [
                  NasaqIcon(task.submitter.kind == 'agent' ? 'agent' : 'user', size: 14, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s1),
                  Text(
                    '${s.submittedBy}: ${s.submitterKind(task.submitter.kind)}',
                    style: context.text.bodySmall?.copyWith(color: t.textMuted),
                  ),
                  const SizedBox(width: NasaqSpace.s1),
                  MonoText(task.submitter.id, size: 12, color: t.textMuted),
                ],
              ),
            Text(
              '${s.planningMode}: ${s.planningModeLabel(prefs.planningMode)}',
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
            Text(
              '${s.askClarifying}: ${prefs.clarification == 'skip' ? s.off : s.on}',
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
            if (prefs.sourcesCloud != null)
              Text(
                '${s.sourcesCloud}: ${s.cloudChoice(prefs.sourcesCloud!)}',
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
          ],
        ),
        section(s.classification, [
          if (c.isEmpty)
            Text(s.notClassified, style: context.text.bodySmall)
          else ...[
            ClassificationChips(c, showType: c.lane == null && c.decidedBy == null && c.matches.isEmpty),
            if (c.lane != null || c.decidedBy != null || c.matches.isNotEmpty) ...[
              const SizedBox(height: NasaqSpace.s3),
              ClassificationDetail(c, onOpenNode: widget.onOpenNode),
            ],
            if (c.why.isNotEmpty) ...[
              const SizedBox(height: NasaqSpace.s3),
              Text(s.why, style: context.text.labelMedium),
              const SizedBox(height: NasaqSpace.s1),
              Text(
                c.why,
                key: const ValueKey('classification-why'),
                textDirection: directionOf(c.why, Directionality.of(context)),
                style: context.text.bodyMedium?.copyWith(color: t.textMuted),
              ),
            ],
          ],
        ]),
        ..._existing(
          context,
          task,
          primary: !primaryUsed && !(task.status == 'ready' && !session.plan.planned(task.id)),
        ),
        section('${s.sources} · ${s.sourceCount(sources.length)}', [
          if (sources.isEmpty) Text(s.noSources, style: context.text.bodySmall) else ...cards,
        ]),
      ],
    );
  }
}

extension on _RequestDetailViewState {
  /// On an existing project: what the request touches and its conflicts (`get_impact`), and *Run
  /// to ready* (`run_flow`) with each stage as it runs.
  List<Widget> _existing(BuildContext context, TaskInfo task, {required bool primary}) {
    final s = context.s;
    final t = context.tokens;
    final ex = session.existing;
    if (!ex.supported || !(ex.state?.existing ?? false)) return const [];
    final imp = ex.impacts[task.id];
    final err = ex.impactErrors[task.id];
    final flow = ex.flows[task.id];
    final running = ex.flowRunning(task.id);
    final busy = running || ex.anyFlowRunning || session.stageRunning;
    Widget section(String title, List<Widget> children, {Key? key}) => Padding(
      key: key,
      padding: const EdgeInsets.only(top: NasaqSpace.s6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(title, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s3),
          ...children,
        ],
      ),
    );
    final label = flow == null ? s.runToReady : s.runAgainToReady;
    final icon = running
        ? const NasaqMark(size: 16, loading: true)
        : NasaqIcon('play', size: 16, color: primary ? context.colors.onPrimary : t.text);
    void run() => ex.runFlow(task.id);
    final button = primary
        ? FilledButton.icon(
            key: const ValueKey('run-flow'),
            onPressed: busy ? null : run,
            icon: icon,
            label: Text(label),
          )
        : OutlinedButton.icon(
            key: const ValueKey('run-flow'),
            onPressed: busy ? null : run,
            icon: icon,
            label: Text(label),
          );
    return [
      if (imp != null || err != null)
        section(s.impactTitle, key: const ValueKey('impact-section'), [
          if (imp?.impact != null)
            ImpactView(impact: imp!.impact!, onOpenNode: widget.onOpenNode)
          else if (imp != null)
            Text(s.impactNone, style: context.text.bodySmall?.copyWith(color: t.textMuted))
          else
            InlineNote(err!),
        ]),
      section(s.runToReady, key: const ValueKey('flow-section'), [
        Text(s.runToReadyLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
        const SizedBox(height: NasaqSpace.s3),
        Align(alignment: AlignmentDirectional.centerStart, child: button),
        if (flow != null) ...[
          const SizedBox(height: NasaqSpace.s3),
          FlowCard(session: session, flow: flow, onOpenGate: widget.onOpenGate),
        ],
      ]),
    ];
  }

  /// *Plan this request* when intake made it ready and it has no plan yet, else *Open plan*.
  Widget _planButton(BuildContext context, TaskInfo task, {required bool primary}) {
    final s = context.s;
    final t = context.tokens;
    final planned = session.plan.planned(task.id);
    final label = planned ? s.openPlan : s.planThisRequest;
    void open() => widget.onOpenPlan!(task.id);
    if (!planned && task.status == 'ready' && primary) {
      return FilledButton.icon(
        key: const ValueKey('plan-this'),
        onPressed: open,
        icon: NasaqIcon('branch', size: 16, color: context.colors.onPrimary),
        label: Text(label),
      );
    }
    return OutlinedButton.icon(
      key: ValueKey(planned ? 'open-plan' : 'plan-this'),
      onPressed: open,
      icon: NasaqIcon('branch', size: 16, color: t.text),
      label: Text(label),
    );
  }
}

/// One source of a request, with gate G0's action for each page range that needs a model.
class SourceCard extends StatelessWidget {
  const SourceCard({
    super.key,
    required this.source,
    required this.intake,
    required this.onOpenText,
    this.focused = false,
    this.primary = false,
  });
  final SourceInfo source;
  final IntakeModel intake;

  /// Opens the source's text at a page (null: the first).
  final ValueChanged<int?> onOpenText;

  /// Marked: a gate's notice opened the request at this source.
  final bool focused;

  /// Whether its first read action is the page's primary action.
  final bool primary;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final src = source;
    final muted = context.text.bodySmall?.copyWith(color: t.textMuted);
    return Container(
      key: ValueKey('source-${src.id}'),
      padding: const EdgeInsets.all(NasaqSpace.s4),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: focused ? t.focus : t.border, width: focused ? 2 : 1),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon(sourceKindIcon(src.kind), size: 18, color: t.textMuted),
              const SizedBox(width: NasaqSpace.s2),
              MonoText(src.id, size: 13, color: t.textMuted),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: MonoText(src.name, weight: FontWeight.w500, maxLines: 1)),
              TextButton(
                key: ValueKey('open-text-${src.id}'),
                onPressed: () => onOpenText(null),
                child: Text(s.openText),
              ),
            ],
          ),
          if (src.digest.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(
              src.digest,
              textDirection: directionOf(src.digest, Directionality.of(context)),
              style: context.text.bodyMedium,
            ),
          ],
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s3,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (src.pages > 0) Text(s.pagesCount(src.pages), style: muted),
              if (src.size > 0) Text(fileSize(src.size), style: muted),
              if (src.method.isNotEmpty)
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(s.readWith(''), style: muted),
                    MonoText(src.method, size: 12, color: t.textMuted),
                  ],
                )
              else
                Text(s.notReadYet, style: muted),
              ConfidenceChip(src.confidence),
              if (src.costUsd != null && src.costUsd! > 0)
                Text(s.costLabel(src.costUsd!), style: muted)
              else if (src.method.isNotEmpty)
                Text(s.freeRead, style: muted),
              for (final f in src.flags) TagChip(f, key: ValueKey('flag-$f'), bg: t.warningSoft, fg: t.warning),
            ],
          ),
          if (src.suspicious.isNotEmpty) ...[const SizedBox(height: NasaqSpace.s3), _Suspicious(src.suspicious)],
          for (final n in src.needs) ...[
            const SizedBox(height: NasaqSpace.s3),
            _Need(source: src, need: n, intake: intake, primary: primary && identical(n, src.needs.first)),
          ],
        ],
      ),
    );
  }
}

/// Lines a source tried to slip in as instructions: shown as a warning, never followed.
class _Suspicious extends StatelessWidget {
  const _Suspicious(this.lines);
  final List<SuspiciousLine> lines;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Container(
      key: const ValueKey('suspicious'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.warningSoft,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.warning),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('shield', size: 16, color: t.warning),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(s.suspiciousTitle, style: context.text.labelMedium?.copyWith(color: t.warning)),
              ),
            ],
          ),
          for (final l in lines)
            Padding(
              padding: const EdgeInsetsDirectional.only(top: NasaqSpace.s2, start: NasaqSpace.s6),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (l.page != null) ...[
                    Text(s.suspiciousAt(l.page!), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                    const SizedBox(width: NasaqSpace.s2),
                  ],
                  // The source's own words, quoted as data.
                  Expanded(
                    child: Text(
                      '“${l.text}”',
                      maxLines: 3,
                      overflow: TextOverflow.ellipsis,
                      textDirection: directionOf(l.text, Directionality.of(context)),
                      style: context.text.bodySmall?.copyWith(color: t.text, fontStyle: FontStyle.italic),
                    ),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

/// Pages that need a model, with gate G0's action.
class _Need extends StatelessWidget {
  const _Need({required this.source, required this.need, required this.intake, required this.primary});
  final SourceInfo source;
  final SourceNeed need;
  final IntakeModel intake;
  final bool primary;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final key = IntakeModel.approveKey(source.id, need.pages);
    final gate = intake.gateFor(source.id, need.pages);
    final model = need.model ?? gate?.model ?? '';
    final cost = need.costUsd ?? gate?.costUsd;
    final running = intake.approving.contains(key);
    final err = intake.approveErrors[key];
    final label = running ? s.readingPages : s.readPagesWith(need.pages, model, cost);
    void approve() => intake.approveRead(source.id, need.pages);
    final icon = running
        ? const NasaqMark(size: 16, loading: true)
        : NasaqIcon('eye', size: 16, color: primary ? context.colors.onPrimary : t.text);
    final button = primary
        ? FilledButton.icon(
            key: ValueKey('approve-${source.id}-${need.pages}'),
            onPressed: running ? null : approve,
            icon: icon,
            label: Text(label),
          )
        : OutlinedButton.icon(
            key: ValueKey('approve-${source.id}-${need.pages}'),
            onPressed: running ? null : approve,
            icon: icon,
            label: Text(label),
          );
    return Container(
      key: ValueKey('need-${source.id}-${need.pages}'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: gate != null ? t.warning : t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              const GateChip('G0'),
              Text(s.needsTitle, style: context.text.labelMedium),
              TagChip(s.needCapability(need.capability), bg: t.raised, fg: t.textMuted),
              Text(s.pagesRange(need.pages), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
              if (gate != null) TagChip(s.gateWaiting, bg: t.warningSoft, fg: t.warning),
            ],
          ),
          if (need.reason.isNotEmpty || (gate?.reason.isNotEmpty ?? false)) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(
              need.reason.isNotEmpty ? need.reason : gate!.reason,
              style: context.text.bodySmall?.copyWith(color: t.textMuted),
            ),
          ],
          const SizedBox(height: NasaqSpace.s2),
          Align(alignment: AlignmentDirectional.centerStart, child: button),
          if (err != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(
              err.notAllowed ? '${s.readNotAllowed}\n${err.message}' : err.message,
              key: ValueKey('approve-error-$key'),
            ),
          ],
        ],
      ),
    );
  }
}
