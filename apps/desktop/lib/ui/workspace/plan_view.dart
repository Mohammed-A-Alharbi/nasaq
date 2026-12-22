import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/history_model.dart';
import '../../state/plan_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'history_bar.dart';
import 'intake_widgets.dart' show InlineNote, RequestStatusChip;
import 'plan_gate.dart';
import 'plan_panel.dart';
import 'plan_tree.dart';
import 'plan_widgets.dart';

/// Below this width the side panel goes under the tree instead of beside it.
const _sideBySide = 900.0;

/// The Plan view (Al-Mukhattit): run the planner on a request with a mode, follow its stages live,
/// answer or skip its questions, then the plan itself: gate G1, AI edit proposals, the tree as a
/// canvas (C3) or an outline, and the selected node's side panel (C4) with editing (C5). A revision
/// picker shows older revisions read-only; *Compare* diffs any two. Everything is the engine's: this
/// view sends commands and draws replies.
class PlanView extends StatefulWidget {
  const PlanView({super.key, required this.session, this.onOpenRequest, this.onOpenAssign, this.onOpenRun});
  final WorkspaceSession session;
  final ValueChanged<String>? onOpenRequest;

  /// Opens the Assignment view (after G1 is approved).
  final VoidCallback? onOpenAssign;

  /// Opens the Run view at a brick: to build it, or to follow its build.
  final ValueChanged<String>? onOpenRun;

  @override
  State<PlanView> createState() => _PlanViewState();
}

class _PlanViewState extends State<PlanView> {
  final _collapsed = <String>{};
  final _fit = ValueNotifier<int>(0);
  String? _selected;
  bool _outline = false, _deps = true;

  /// The revision shown when it isn't the current one, and the comparison shown.
  int? _viewRev;
  PlanDiff? _compare;

  /// Canvas C7: the time scrubber is open, and the plan revision it last showed.
  bool _history = false;
  int? _scrubRev;

  WorkspaceSession get session => widget.session;
  PlanModel get model => session.plan;
  HistoryModel get history => session.history;

  @override
  void initState() {
    super.initState();
    _selected = model.takeReveal() ?? _selected;
    model.addListener(_onModel);
    history.addListener(_onHistory);
  }

  @override
  void dispose() {
    model.removeListener(_onModel);
    history.removeListener(_onHistory);
    _fit.dispose();
    super.dispose();
  }

  /// Follows the scrubber: the plan revision current at the moment picked, read only.
  void _onHistory() {
    if (!mounted || !_history) return;
    final rev = history.scrubbing ? history.stateAt?.planRev : null;
    if (history.scrubbing && history.stateAt == null) return;
    if (rev == _scrubRev) return;
    _scrubRev = rev;
    _compare = null;
    if (rev == null) {
      setState(() => _viewRev = null);
    } else {
      _pickRev(rev);
    }
  }

  void _toggleHistory() {
    setState(() => _history = !_history);
    if (_history) {
      if (history.items == null) history.load();
    } else {
      history.scrubTo(null);
      _scrubRev = null;
      setState(() => _viewRev = null);
    }
  }

  /// Takes a node another view asked to show (the Assignment view's *Open in Plan*).
  void _onModel() {
    if (model.revealNode == null || !mounted) return;
    final code = model.takeReveal();
    setState(() {
      _selected = code;
      _viewRev = null;
    });
  }

  void _toggle(String code) =>
      setState(() => _collapsed.contains(code) ? _collapsed.remove(code) : _collapsed.add(code));

  Future<void> _ask(List<String> nodes) async {
    final text = await showDialog<String>(
      context: context,
      builder: (_) => _AskDialog(nodes: nodes),
    );
    if (text == null || !mounted) return;
    await model.propose(text, nodes: nodes);
  }

  Future<void> _pickRev(int rev) async {
    final live = model.current?.rev;
    if (rev == live) {
      setState(() => _viewRev = null);
      return;
    }
    final (m, err) = await model.loadRev(rev);
    if (!mounted) return;
    if (m == null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? '')));
      return;
    }
    setState(() => _viewRev = rev);
  }

  /// Compares any two revisions of the plan, MIMAR+ or the environment (`compare_revisions`): a
  /// plan comparison is drawn on the canvas, the others in a card.
  Future<void> _openHistoryCompare() async {
    final picked = await askRevisionCompare(context, history);
    if (picked == null || !mounted) return;
    final (kind, from, to) = picked;
    final err = await history.compareRevisions(kind, from, to);
    if (!mounted) return;
    if (err != null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err)));
      return;
    }
    if (kind == 'plan') {
      final diff = history.compare!.planDiff;
      history.closeCompare();
      await _pickRev(to);
      if (mounted) setState(() => _compare = diff);
    }
  }

  Future<void> _openCompare() async {
    if (history.supported && history.items != null && history.items!.isNotEmpty) {
      return _openHistoryCompare();
    }
    final revs = model.revisions ?? const <PlanRevision>[];
    if (revs.length < 2) return;
    final picked = await showDialog<(int, int)>(
      context: context,
      builder: (_) => _CompareDialog(revisions: revs, to: _viewRev ?? model.current?.rev ?? revs.first.rev),
    );
    if (picked == null || !mounted) return;
    final (diff, err) = await model.diff(picked.$1, picked.$2);
    if (!mounted) return;
    if (diff == null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(err ?? '')));
      return;
    }
    // The tree shows the newer side, marked.
    await _pickRev(picked.$2);
    if (mounted) setState(() => _compare = diff);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final current = model.current;
    final shown = _viewRev == null ? current : (model.revs[_viewRev!] ?? current);
    final plan = shown?.plan;
    final readOnly = _viewRev != null && _viewRev != current?.rev;
    final focus = model.focusRequest;
    final unplanned = focus != null && !model.planned(focus);
    final questions = [
      for (final q in model.questions.values)
        if (focus == null || q.request == focus || model.questions.length == 1) q,
    ];
    final run = session.stageRuns[planStageId];
    return LayoutBuilder(
      builder: (context, box) {
        final other = history.compare;
        final top = <Widget>[
          _header(context, shown, plan != null),
          if (plan != null && history.facets != null && !readOnly) ...[
            const SizedBox(height: NasaqSpace.s2),
            FacetFilterBar(model: history),
          ],
          if (_history) ...[
            const SizedBox(height: NasaqSpace.s3),
            TimeScrubber(model: history, onClose: _toggleHistory),
          ],
          if (other != null && other.kind != 'plan') ...[
            const SizedBox(height: NasaqSpace.s3),
            RevisionCompareCard(compare: other, onClose: history.closeCompare),
          ],
          if (model.planError != null && current == null) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(model.planError!),
          ],
          if (model.planning) ...[const SizedBox(height: NasaqSpace.s4), _Progress(model: model, run: run)],
          if (model.runError != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(s.planFailed(model.runError!), key: const ValueKey('plan-run-error')),
          ],
          if (!model.planning && questions.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s4),
            PlanQuestionsCard(model: model, questions: questions.first),
          ] else if (!model.planning && (unplanned || (current != null && current.rev == null))) ...[
            const SizedBox(height: NasaqSpace.s4),
            _StartCard(
              key: ValueKey('start-${focus ?? ''}'),
              model: model,
              tasks: session.intake.tasks ?? const [],
              request: focus,
              adds: plan != null,
            ),
          ],
          if (plan != null && !readOnly) ...[
            const SizedBox(height: NasaqSpace.s4),
            PlanGateCard(model: model, plan: plan, validation: shown!.validation, onOpenAssign: widget.onOpenAssign),
            ProposalsCard(
              model: model,
              plan: plan,
              onSelect: (c) => setState(() => _selected = c),
              onPreview: (d) => setState(() => _compare = d),
            ),
          ],
          if (readOnly && !_history) ...[
            const SizedBox(height: NasaqSpace.s3),
            _ReadOnlyBanner(
              rev: _viewRev!,
              onBack: () => setState(() {
                _viewRev = null;
                _compare = null;
              }),
            ),
          ],
          if (_compare != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            _CompareCard(
              diff: _compare!,
              plan: plan,
              onClose: () => setState(() => _compare = null),
              onSelect: (c) => setState(() => _selected = c),
            ),
          ],
        ];
        if (current == null && model.planError == null) {
          return const Center(child: NasaqMark(size: 40, loading: true));
        }
        final cards = ConstrainedBox(
          constraints: BoxConstraints(maxHeight: plan == null ? box.maxHeight - 48 : box.maxHeight * 0.4),
          child: SingleChildScrollView(
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: top),
          ),
        );
        return Padding(
          padding: const EdgeInsets.all(NasaqSpace.s6),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              cards,
              if (plan != null) ...[
                const SizedBox(height: NasaqSpace.s4),
                Expanded(child: _body(context, plan, shown!.validation, readOnly, box.maxWidth)),
              ],
            ],
          ),
        );
      },
    );
  }

  Widget _header(BuildContext context, PlanMessage? shown, bool hasPlan) {
    final s = context.s;
    final t = context.tokens;
    final m = shown;
    final revs = model.revisions ?? const <PlanRevision>[];
    final title = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.plan, style: context.text.displaySmall),
        const SizedBox(height: NasaqSpace.s1),
        Text(
          s.planLead,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: context.text.bodyMedium?.copyWith(color: t.textMuted),
        ),
        if (m != null && m.rev != null) ...[
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (m.request.isNotEmpty)
                ActionChip(
                  key: const ValueKey('plan-request'),
                  label: Text(m.request, style: context.mono(size: 12)),
                  onPressed: widget.onOpenRequest == null ? null : () => widget.onOpenRequest!(m.request),
                ),
              TagChip(s.revLabel(m.rev!), bg: t.raised, fg: t.text),
              if (m.plan != null && m.plan!.meta.mode.isNotEmpty)
                TagChip(s.modeName(m.plan!.meta.mode), bg: t.primarySoft, fg: t.onPrimarySoft),
              ValidatorSummary(state: m.state, errors: m.validation.errors, warnings: m.validation.warnings),
              GateStatusChip(model.gate?.status ?? m.gate, auto: model.gate?.auto ?? false),
            ],
          ),
        ],
      ],
    );
    if (!hasPlan) return title;
    final actions = Wrap(
      spacing: NasaqSpace.s2,
      runSpacing: NasaqSpace.s2,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        SegmentedButton<bool>(
          key: const ValueKey('plan-mode'),
          showSelectedIcon: false,
          segments: [
            ButtonSegment(
              value: false,
              label: Text(s.treeView),
              icon: NasaqIcon('branch', size: 14, color: t.text),
            ),
            ButtonSegment(
              value: true,
              label: Text(s.outlineView),
              icon: NasaqIcon('menu', size: 14, color: t.text),
            ),
          ],
          selected: {_outline},
          onSelectionChanged: (v) => setState(() => _outline = v.first),
        ),
        if (!_outline)
          FilterChip(
            key: const ValueKey('toggle-deps'),
            label: Text(s.showDependencies),
            selected: _deps,
            onSelected: (v) => setState(() => _deps = v),
          ),
        if (!_outline)
          TextButton(key: const ValueKey('plan-fit'), onPressed: () => _fit.value++, child: Text(s.fitBoard)),
        if (revs.isNotEmpty)
          PopupMenuButton<int>(
            key: const ValueKey('rev-picker'),
            tooltip: s.revisions,
            onSelected: _pickRev,
            itemBuilder: (context) => [
              for (final r in revs)
                PopupMenuItem(
                  key: ValueKey('rev-${r.rev}'),
                  value: r.rev,
                  child: Text(s.revisionItem(r.rev, r.state, r.cause.kind, r.live, r.cause.summary)),
                ),
            ],
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  NasaqIcon('clock', size: 14, color: t.text),
                  const SizedBox(width: NasaqSpace.s1),
                  Text(s.revisionsCount(revs.length), style: context.text.labelMedium),
                ],
              ),
            ),
          ),
        if (history.supported && (history.items?.isNotEmpty ?? true))
          FilterChip(
            key: const ValueKey('toggle-history'),
            avatar: NasaqIcon('clock', size: 14, color: t.text),
            label: Text(s.showHistory),
            selected: _history,
            onSelected: (_) => _toggleHistory(),
          ),
        if (revs.length >= 2 || (history.items?.isNotEmpty ?? false))
          TextButton.icon(
            key: const ValueKey('compare-revs'),
            onPressed: _openCompare,
            icon: NasaqIcon('diff', size: 14, color: t.text),
            label: Text(s.compareRevisions),
          ),
        OutlinedButton.icon(
          key: const ValueKey('ask-plan'),
          onPressed: model.proposing || _viewRev != null ? null : () => _ask(const []),
          icon: NasaqIcon('sparkle', size: 14, color: t.text),
          label: Text(s.askPlannerPlan),
        ),
      ],
    );
    return LayoutBuilder(
      builder: (context, box) => box.maxWidth < 980
          ? Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                title,
                const SizedBox(height: NasaqSpace.s3),
                actions,
              ],
            )
          : Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(child: title),
                const SizedBox(width: NasaqSpace.s4),
                Flexible(
                  child: Align(alignment: AlignmentDirectional.topEnd, child: actions),
                ),
              ],
            ),
    );
  }

  Widget _body(BuildContext context, MimarPlan plan, PlanValidation validation, bool readOnly, double width) {
    final t = context.tokens;
    final selected = _selected != null && (_selected == planProjectCode || plan.node(_selected!) != null)
        ? _selected
        : null;
    final marks = _compare?.marks ?? const <String, String>{};
    // The filters describe the live plan's bricks; an older revision is drawn whole.
    final dimmed = readOnly ? const <String>{} : dimmedCodes(plan, history.matching);
    final tree = Container(
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        color: _outline ? t.surface : t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: _outline
          ? PlanOutline(
              plan: plan,
              validation: validation,
              collapsed: _collapsed,
              selected: selected,
              marks: marks,
              dimmed: dimmed,
              onSelect: (c) => setState(() => _selected = c),
              onToggle: _toggle,
            )
          : PlanCanvas(
              session: session,
              plan: plan,
              validation: validation,
              collapsed: _collapsed,
              selected: selected,
              showDeps: _deps,
              marks: marks,
              dimmed: dimmed,
              readOnly: readOnly,
              fitSignal: _fit,
              onSelect: (c) => setState(() => _selected = c),
              onToggle: _toggle,
            ),
    );
    final panel = Container(
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: selected == null
          ? Center(
              child: Padding(
                padding: const EdgeInsets.all(NasaqSpace.s6),
                child: Text(
                  context.s.selectNodeHint,
                  textAlign: TextAlign.center,
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
              ),
            )
          : PlanSidePanel(
              session: session,
              plan: plan,
              validation: validation,
              code: selected,
              readOnly: readOnly,
              onSelect: (c) => setState(() => _selected = c),
              onAsk: _ask,
              onOpenRun: widget.onOpenRun,
            ),
    );
    if (width < _sideBySide) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(flex: 3, child: tree),
          const SizedBox(height: NasaqSpace.s3),
          Expanded(flex: 2, child: panel),
        ],
      );
    }
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(child: tree),
        const SizedBox(width: NasaqSpace.s3),
        SizedBox(width: 380, child: panel),
      ],
    );
  }
}

/// A card in the Plan view.
class PlanCard extends StatelessWidget {
  const PlanCard({super.key, required this.child, this.tone});
  final Widget child;

  /// A status colour for the border (waiting for you: warning).
  final Color? tone;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    // A Material, so list tiles and ink inside draw on the card.
    return Material(
      color: t.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        side: BorderSide(color: tone ?? t.border, width: tone == null ? 1 : 2),
      ),
      child: Padding(padding: const EdgeInsets.all(NasaqSpace.s4), child: child),
    );
  }
}

/// *Plan this request*: the mode (the request's by default), whether to ask questions, and the start.
class _StartCard extends StatefulWidget {
  const _StartCard({super.key, required this.model, required this.tasks, required this.request, required this.adds});
  final PlanModel model;

  /// The requests, to pick one when the view isn't about one.
  final List<TaskSummary> tasks;
  final String? request;

  /// The project has a plan already: this request adds to it.
  final bool adds;

  @override
  State<_StartCard> createState() => _StartCardState();
}

class _StartCardState extends State<_StartCard> {
  String _mode = 'auto';
  bool _ask = true;
  late String? _req =
      widget.request ?? widget.tasks.where((t) => t.status == 'ready' && !widget.model.planned(t.id)).firstOrNull?.id;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final req = _req;
    final task = req == null ? null : widget.tasks.where((x) => x.id == req).firstOrNull;
    final choices = [
      for (final x in widget.tasks)
        if (x.status == 'ready' || x.id == req) x,
    ];
    final modes = [
      'auto',
      ...?widget.model.modes?.map((m) => m.id),
      if (widget.model.modes == null) ...['lamha', 'mujaz', 'mufassal', 'shamil'],
    ];
    final ready = task == null || task.status == 'ready';
    return PlanCard(
      key: const ValueKey('plan-start'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(req == null ? s.planThis : s.planRequestTitle(req), style: context.text.titleMedium),
              if (task != null) RequestStatusChip(task.status),
              if (task != null && task.classification.mode.isNotEmpty)
                TagChip(s.intakeSuggests(s.modeName(task.classification.mode)), bg: t.raised, fg: t.textMuted),
            ],
          ),
          if (widget.request == null) ...[
            const SizedBox(height: NasaqSpace.s3),
            if (choices.isEmpty)
              Text(s.noReadyRequests, style: context.text.bodySmall?.copyWith(color: t.textMuted))
            else
              DropdownButtonFormField<String>(
                key: const ValueKey('plan-pick-request'),
                initialValue: req,
                isExpanded: true,
                decoration: InputDecoration(labelText: s.request),
                items: [
                  for (final x in choices)
                    DropdownMenuItem(
                      value: x.id,
                      child: Text('${x.id}  ${x.text}', overflow: TextOverflow.ellipsis),
                    ),
                ],
                onChanged: (v) => setState(() => _req = v),
              ),
          ],
          if (task != null && task.text.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(
              task.text,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              textDirection: directionOf(task.text, Directionality.of(context)),
              style: context.text.bodyMedium?.copyWith(color: t.textMuted),
            ),
          ],
          const SizedBox(height: NasaqSpace.s2),
          Text(
            widget.adds ? s.planAddsLead : s.planStartLead,
            style: context.text.bodySmall?.copyWith(color: t.textMuted),
          ),
          const SizedBox(height: NasaqSpace.s3),
          Text(s.planningMode, style: context.text.labelMedium),
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              for (final m in modes)
                ChoiceChip(
                  key: ValueKey('mode-$m'),
                  label: Text(s.planningModeLabel(m)),
                  selected: _mode == m,
                  onSelected: (_) => setState(() => _mode = m),
                ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s3),
          SwitchListTile(
            key: const ValueKey('plan-ask'),
            contentPadding: EdgeInsets.zero,
            value: _ask,
            onChanged: (v) => setState(() => _ask = v),
            title: Text(s.askClarifying),
            subtitle: Text(s.askClarifyingLead),
          ),
          if (!ready) ...[const SizedBox(height: NasaqSpace.s2), InlineNote(s.requestNotReady, danger: false)],
          const SizedBox(height: NasaqSpace.s3),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: FilledButton.icon(
              key: const ValueKey('start-planning'),
              onPressed: req == null || widget.model.planning || !ready
                  ? null
                  : () => widget.model.start(req, mode: _mode, clarification: _ask ? 'ask' : 'skip'),
              icon: NasaqIcon('play', size: 16, color: context.colors.onPrimary),
              label: Text(s.startPlanning),
            ),
          ),
        ],
      ),
    );
  }
}

/// The planner's run, live: step N of M and what it is doing.
class _Progress extends StatelessWidget {
  const _Progress({required this.model, required this.run});
  final PlanModel model;
  final StageRun? run;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final since = model.runStartedAt;
    final r = run != null && (since == null || !run!.startedAt.isBefore(since.subtract(const Duration(seconds: 1))))
        ? run
        : null;
    final total = r?.total ?? 0;
    return PlanCard(
      key: const ValueKey('plan-progress'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const LiveDot(size: 8),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.planningRequest(model.planningFor ?? ''), style: context.text.titleSmall)),
              if (r != null && total > 0)
                Text(s.stepOf(r.step, total), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          ClipRRect(
            borderRadius: BorderRadius.circular(NasaqRadius.pill),
            child: LinearProgressIndicator(
              value: r == null || total == 0 ? null : (r.step / total).clamp(0, 1).toDouble(),
              minHeight: 4,
              color: t.dot,
              backgroundColor: t.sunken,
            ),
          ),
          const SizedBox(height: NasaqSpace.s2),
          Text(
            r == null || r.message.isEmpty ? s.plannerStarting : r.message,
            key: const ValueKey('plan-progress-message'),
            textDirection: directionOf(r?.message ?? '', Directionality.of(context)),
            style: context.text.bodySmall?.copyWith(color: t.textMuted),
          ),
        ],
      ),
    );
  }
}

/// Clarifying questions: an answer field each, *Skip — let the planner assume* per question (it
/// shows what the planner would assume) and for all; then the planner runs.
class PlanQuestionsCard extends StatefulWidget {
  const PlanQuestionsCard({super.key, required this.model, required this.questions});
  final PlanModel model;
  final PlanQuestionsMessage questions;

  @override
  State<PlanQuestionsCard> createState() => _PlanQuestionsCardState();
}

class _PlanQuestionsCardState extends State<PlanQuestionsCard> {
  final _answers = <String, TextEditingController>{};
  final _skipped = <String>{};

  @override
  void dispose() {
    for (final c in _answers.values) {
      c.dispose();
    }
    super.dispose();
  }

  TextEditingController _ctl(String id) => _answers.putIfAbsent(id, TextEditingController.new);

  void _send() {
    final q = widget.questions;
    final answers = {for (final x in q.questions) x.id: _ctl(x.id).text};
    final skip = [
      for (final x in q.questions)
        if (_skipped.contains(x.id) || _ctl(x.id).text.trim().isEmpty) x.id,
    ];
    widget.model.answer(q.request, answers: answers, skip: skip, skipAll: skip.length == q.questions.length);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final q = widget.questions;
    return PlanCard(
      key: const ValueKey('plan-questions'),
      tone: t.warning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('help', size: 18, color: t.warning),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.questionsTitle(q.questions.length, q.request), style: context.text.titleMedium)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s1),
          Text(s.questionsLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          for (final x in q.questions) ...[const SizedBox(height: NasaqSpace.s4), _question(context, x)],
          const SizedBox(height: NasaqSpace.s4),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              FilledButton.icon(
                key: const ValueKey('send-answers'),
                onPressed: widget.model.planning ? null : _send,
                icon: NasaqIcon('send', size: 16, color: context.colors.onPrimary),
                label: Text(s.sendAnswers),
              ),
              OutlinedButton(
                key: const ValueKey('skip-all'),
                onPressed: widget.model.planning ? null : () => widget.model.answer(q.request, skipAll: true),
                child: Text(s.skipAllQuestions),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _question(BuildContext context, PlanQuestion x) {
    final s = context.s;
    final t = context.tokens;
    final skipped = _skipped.contains(x.id);
    return Column(
      key: ValueKey('question-${x.id}'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              x.id,
              style: context.mono(color: t.textMuted, size: 12, weight: FontWeight.w500),
            ),
            const SizedBox(width: NasaqSpace.s2),
            Expanded(
              child: Text(
                x.text,
                textDirection: directionOf(x.text, Directionality.of(context)),
                style: context.text.bodyMedium?.copyWith(fontWeight: FontWeight.w500),
              ),
            ),
          ],
        ),
        if (x.why.isNotEmpty)
          Padding(
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s8, top: 2),
            child: Text(s.questionWhy(x.why), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ),
        const SizedBox(height: NasaqSpace.s2),
        if (skipped)
          Container(
            key: ValueKey('skipped-${x.id}'),
            padding: const EdgeInsets.all(NasaqSpace.s3),
            decoration: BoxDecoration(color: t.sunken, borderRadius: BorderRadius.circular(NasaqRadius.md)),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    s.willAssume(x.defaultText),
                    textDirection: directionOf(x.defaultText, Directionality.of(context)),
                    style: context.text.bodySmall?.copyWith(color: t.text),
                  ),
                ),
                TextButton(
                  key: ValueKey('unskip-${x.id}'),
                  onPressed: () => setState(() => _skipped.remove(x.id)),
                  child: Text(s.answerInstead),
                ),
              ],
            ),
          )
        else
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: TextField(
                  key: ValueKey('answer-${x.id}'),
                  controller: _ctl(x.id),
                  minLines: 1,
                  maxLines: 4,
                  decoration: InputDecoration(
                    labelText: s.yourAnswer,
                    hintText: x.defaultText.isEmpty ? null : s.ifSkipped(x.defaultText),
                  ),
                ),
              ),
              const SizedBox(width: NasaqSpace.s2),
              TextButton(
                key: ValueKey('skip-${x.id}'),
                onPressed: () => setState(() => _skipped.add(x.id)),
                child: Text(s.skipQuestion),
              ),
            ],
          ),
      ],
    );
  }
}

/// AI edit proposals: drafting, then each open proposal's instruction, rationale and diff with
/// *Accept* and *Reject*.
class ProposalsCard extends StatelessWidget {
  const ProposalsCard({
    super.key,
    required this.model,
    required this.plan,
    required this.onSelect,
    required this.onPreview,
  });
  final PlanModel model;
  final MimarPlan plan;
  final ValueChanged<String> onSelect;

  /// Marks the proposal's changes on the tree.
  final ValueChanged<PlanDiff> onPreview;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final open = model.openProposals;
    final children = <Widget>[
      if (model.proposing)
        PlanCard(
          key: const ValueKey('proposing'),
          child: Row(
            children: [
              const NasaqMark(size: 20, loading: true),
              const SizedBox(width: NasaqSpace.s3),
              Expanded(child: Text(s.proposing(model.proposingFor ?? ''), style: context.text.bodyMedium)),
            ],
          ),
        ),
      if (model.proposeError != null)
        InlineNote(s.proposeFailed(model.proposeError!), key: const ValueKey('propose-error')),
      for (final p in open)
        _ProposalTile(model: model, proposal: p, plan: plan, onSelect: onSelect, onPreview: onPreview),
    ];
    if (children.isEmpty) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final c in children)
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
              child: c,
            ),
          if (open.isEmpty && !model.proposing && model.proposeError == null)
            Text(s.noProposals, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
        ],
      ),
    );
  }
}

class _ProposalTile extends StatelessWidget {
  const _ProposalTile({
    required this.model,
    required this.proposal,
    required this.plan,
    required this.onSelect,
    required this.onPreview,
  });
  final PlanModel model;
  final PlanProposal proposal;
  final MimarPlan plan;
  final ValueChanged<String> onSelect;
  final ValueChanged<PlanDiff> onPreview;

  Future<void> _reject(BuildContext context) async {
    final comment = await showDialog<String>(context: context, builder: (_) => const _CommentDialog(reject: true));
    if (comment == null) return;
    await model.reject(proposal.id, comment: comment);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final p = proposal;
    final busy = model.deciding.contains(p.id);
    final err = model.proposalErrors[p.id];
    final errors = p.validation.errors;
    return PlanCard(
      key: ValueKey('proposal-${p.id}'),
      tone: t.info,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              NasaqIcon('sparkle', size: 16, color: t.info),
              Text(s.proposalTitle, style: context.text.titleSmall),
              Text(p.id, style: context.mono(color: t.textMuted, size: 12)),
              if (p.nodes.isNotEmpty) Text(p.nodes.join(', '), style: context.mono(size: 12)),
              if (p.baseRev != null) TagChip(s.onRev(p.baseRev!), bg: t.raised, fg: t.textMuted),
              ValidatorSummary(state: errors > 0 ? 'draft' : 'valid', errors: errors, warnings: p.validation.warnings),
              if (p.model.isNotEmpty) Text(p.model, style: context.mono(color: t.textMuted, size: 11)),
              if (p.costUsd != null)
                Text(s.costLabel(p.costUsd!), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Text(
            '«${p.instruction}»',
            textDirection: directionOf(p.instruction, Directionality.of(context)),
            style: context.text.bodyMedium?.copyWith(fontStyle: FontStyle.italic),
          ),
          if (p.rationale.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(s.rationale, style: context.text.labelMedium),
            Text(
              p.rationale,
              key: ValueKey('rationale-${p.id}'),
              textDirection: directionOf(p.rationale, Directionality.of(context)),
              style: context.text.bodySmall?.copyWith(color: t.text),
            ),
          ],
          const SizedBox(height: NasaqSpace.s2),
          PlanDiffView(diff: p.diff, plan: plan, onTapNode: onSelect),
          for (final f in p.validation.findings.where((f) => f.isError)) FindingRow(f, onTapNode: onSelect),
          if (err != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(err, key: ValueKey('proposal-error-${p.id}')),
          ],
          const SizedBox(height: NasaqSpace.s3),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              FilledButton.icon(
                key: ValueKey('accept-${p.id}'),
                onPressed: busy || errors > 0 ? null : () => model.accept(p.id),
                icon: busy
                    ? const NasaqMark(size: 16, loading: true)
                    : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
                label: Text(s.acceptProposal),
              ),
              OutlinedButton(
                key: ValueKey('reject-${p.id}'),
                onPressed: busy ? null : () => _reject(context),
                child: Text(s.rejectProposal),
              ),
              TextButton(
                key: ValueKey('preview-${p.id}'),
                onPressed: () => onPreview(p.diff),
                child: Text(s.markOnTree),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _ReadOnlyBanner extends StatelessWidget {
  const _ReadOnlyBanner({required this.rev, required this.onBack});
  final int rev;
  final VoidCallback onBack;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      key: const ValueKey('read-only'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s2),
      decoration: BoxDecoration(color: t.infoSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
      child: Row(
        children: [
          NasaqIcon('clock', size: 16, color: t.info),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Text(context.s.readOnlyRev(rev), style: context.text.bodySmall?.copyWith(color: t.info)),
          ),
          TextButton(key: const ValueKey('back-to-live'), onPressed: onBack, child: Text(context.s.backToLive)),
        ],
      ),
    );
  }
}

class _CompareCard extends StatelessWidget {
  const _CompareCard({required this.diff, required this.plan, required this.onClose, required this.onSelect});
  final PlanDiff diff;
  final MimarPlan? plan;
  final VoidCallback onClose;
  final ValueChanged<String> onSelect;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return PlanCard(
      key: const ValueKey('compare'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  diff.from == null || diff.to == null ? s.changesTitle : s.compareTitle(diff.from!, diff.to!),
                  style: context.text.titleSmall,
                ),
              ),
              TextButton(key: const ValueKey('close-compare'), onPressed: onClose, child: Text(s.closeCompare)),
            ],
          ),
          PlanDiffView(diff: diff, plan: plan, onTapNode: onSelect),
        ],
      ),
    );
  }
}

/// *Ask the planner to change this*: what to change, about the selected nodes or the whole plan.
class _AskDialog extends StatefulWidget {
  const _AskDialog({required this.nodes});
  final List<String> nodes;

  @override
  State<_AskDialog> createState() => _AskDialogState();
}

class _AskDialogState extends State<_AskDialog> {
  final _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return AlertDialog(
      title: Text(widget.nodes.isEmpty ? s.askPlannerPlan : s.askPlannerAbout(widget.nodes.join(', '))),
      content: SizedBox(
        width: 460,
        child: TextField(
          key: const ValueKey('ask-text'),
          controller: _text,
          autofocus: true,
          minLines: 3,
          maxLines: 6,
          decoration: InputDecoration(labelText: s.askInstruction, hintText: s.askHint),
          onChanged: (_) => setState(() {}),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('ask-send'),
          onPressed: _text.text.trim().isEmpty ? null : () => Navigator.pop(context, _text.text.trim()),
          child: Text(s.askSend),
        ),
      ],
    );
  }
}

/// Two revisions to compare.
class _CompareDialog extends StatefulWidget {
  const _CompareDialog({required this.revisions, required this.to});
  final List<PlanRevision> revisions;
  final int to;

  @override
  State<_CompareDialog> createState() => _CompareDialogState();
}

class _CompareDialogState extends State<_CompareDialog> {
  late int _to = widget.to;
  late int _from = widget.revisions
      .map((r) => r.rev)
      .where((r) => r < widget.to)
      .fold(widget.revisions.last.rev, (a, b) => b > a ? b : a);

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    DropdownButtonFormField<int> pick(String key, String label, int value, ValueChanged<int> on) =>
        DropdownButtonFormField<int>(
          key: ValueKey(key),
          initialValue: value,
          decoration: InputDecoration(labelText: label),
          items: [for (final r in widget.revisions) DropdownMenuItem(value: r.rev, child: Text(s.revLabel(r.rev)))],
          onChanged: (v) => setState(() => on(v ?? value)),
        );
    return AlertDialog(
      title: Text(s.compareRevisions),
      content: SizedBox(
        width: 380,
        child: Row(
          children: [
            Expanded(child: pick('compare-from', s.compareFrom, _from, (v) => _from = v)),
            const SizedBox(width: NasaqSpace.s3),
            Expanded(child: pick('compare-to', s.compareTo, _to, (v) => _to = v)),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('compare-go'),
          onPressed: _from == _to
              ? null
              : () => Navigator.pop(context, (_from < _to ? _from : _to, _from < _to ? _to : _from)),
          child: Text(s.showChanges),
        ),
      ],
    );
  }
}

/// A comment for *Send back* (required) or *Reject* (optional).
class _CommentDialog extends StatefulWidget {
  const _CommentDialog({this.reject = false});
  final bool reject;

  @override
  State<_CommentDialog> createState() => _CommentDialogState();
}

class _CommentDialogState extends State<_CommentDialog> {
  final _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final ok = widget.reject || _text.text.trim().isNotEmpty;
    return AlertDialog(
      title: Text(widget.reject ? s.rejectProposal : s.sendBack),
      content: SizedBox(
        width: 440,
        child: TextField(
          key: const ValueKey('comment-text'),
          controller: _text,
          autofocus: true,
          minLines: 2,
          maxLines: 5,
          decoration: InputDecoration(labelText: widget.reject ? s.rejectComment : s.sendBackComment),
          onChanged: (_) => setState(() {}),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('comment-confirm'),
          onPressed: ok ? () => Navigator.pop(context, _text.text.trim()) : null,
          child: Text(widget.reject ? s.rejectProposal : s.sendBack),
        ),
      ],
    );
  }
}

/// Asks for a *Send back* comment; null when cancelled.
Future<String?> askSendBackComment(BuildContext context) =>
    showDialog<String>(context: context, builder: (_) => const _CommentDialog());
