import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/plan_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'intake_widgets.dart' show InlineNote, agoUnix;
import 'plan_tree.dart' show planProjectCode;
import 'plan_widgets.dart';

/// Splits text into one item per line (commas too, for codes), trimmed, blanks dropped.
List<String> _lines(String text, {bool commas = false}) => [
  for (final l in text.split(commas ? RegExp(r'[\n,]') : RegExp(r'\n')))
    if (l.trim().isNotEmpty) l.trim(),
];

bool _sameList(List<Object?> a, List<Object?> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// C4 and C5, the selected node in full: every field, its validator findings and its history across
/// revisions, with *Edit* (fields inline, sent as an `update` patch), *Add*, *Move*, *Supersede*
/// and *Ask the planner to change this*. An edit the validator refuses shows its findings in place.
class PlanSidePanel extends StatefulWidget {
  const PlanSidePanel({
    super.key,
    required this.session,
    required this.plan,
    required this.validation,
    required this.code,
    required this.onSelect,
    required this.onAsk,
    this.readOnly = false,
    this.onOpenRun,
  });
  final WorkspaceSession session;
  final MimarPlan plan;
  final PlanValidation validation;

  /// The selected node's code, or [planProjectCode].
  final String code;
  final ValueChanged<String> onSelect;

  /// Opens *Ask the planner* about these codes.
  final ValueChanged<List<String>> onAsk;

  /// An older revision: nothing can be changed.
  final bool readOnly;

  /// Opens the Run view at a brick.
  final ValueChanged<String>? onOpenRun;

  @override
  State<PlanSidePanel> createState() => _PlanSidePanelState();
}

class _PlanSidePanelState extends State<PlanSidePanel> {
  bool _editing = false;
  PlanEditResult? _result;
  String? _resultFor;

  PlanModel get model => widget.session.plan;

  @override
  void didUpdateWidget(PlanSidePanel old) {
    super.didUpdateWidget(old);
    if (old.code != widget.code) {
      _editing = false;
      _result = null;
    }
  }

  Future<void> _send(List<PlanOp> ops, String label) async {
    if (ops.isEmpty) {
      setState(() => _editing = false);
      return;
    }
    final code = widget.code;
    final r = await model.edit(ops, summary: label, label: label);
    if (!mounted) return;
    setState(() {
      _result = r;
      _resultFor = code;
      if (r.ok) _editing = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final plan = widget.plan;
    final code = widget.code;
    final node = code == planProjectCode ? null : plan.node(code);
    if (code != planProjectCode && node == null) {
      return Center(child: Text(s.nodeGone(code), style: context.text.bodySmall));
    }
    final findings = widget.validation.on(code);
    final frozen = node?.frozen ?? false;
    final canEdit = !widget.readOnly && !(node?.superseded ?? false) && !frozen;
    final result = _resultFor == code ? _result : null;
    final title = node?.title ?? (plan.project.title.isEmpty ? s.planProject : plan.project.title);
    // Built whole (not lazily): a node's fields are a few screens at most.
    return SingleChildScrollView(
      key: ValueKey('plan-panel-$code'),
      padding: const EdgeInsets.all(NasaqSpace.s4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.nodeDetails, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
          const SizedBox(height: NasaqSpace.s1),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (node != null) Text(code, style: context.mono(size: 15, weight: FontWeight.w500)),
              node == null
                  ? PlanTypeChip(planProjectCode)
                  : PlanTypeChip(node.type, asas: node.type == 'pillar' && node.inAsas),
              if (node != null) NodeStatusChip(node.status),
              if (node?.isBrick ?? false) BrickKindChip(node!.kind),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Text(
            title,
            textDirection: directionOf(title, Directionality.of(context)),
            style: context.text.titleMedium?.copyWith(
              decoration: (node?.superseded ?? false) ? TextDecoration.lineThrough : null,
            ),
          ),
          if (node?.inAsas ?? false) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(s.asasLead, style: context.text.bodySmall?.copyWith(color: t.onPrimarySoft)),
          ],
          if (frozen) ...[const SizedBox(height: NasaqSpace.s2), InlineNote(s.frozenNote, danger: false)],
          if (node?.superseded ?? false) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.supersededNote(node!.supersededReason ?? ''), danger: false),
          ],
          const SizedBox(height: NasaqSpace.s3),
          if (!_editing) _actions(context, node, canEdit),
          if (model.staging && !widget.readOnly) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.stagingNote, danger: false),
          ],
          if (result != null && !result.ok) ...[const SizedBox(height: NasaqSpace.s3), _refusal(context, result)],
          if (result != null && result.staged) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(s.editStaged, style: context.text.bodySmall?.copyWith(color: t.success)),
          ],
          if (findings.isNotEmpty) ...[_section(context, s.findings), for (final f in findings) FindingRow(f)],
          if (_editing)
            _NodeEditor(
              key: ValueKey('editor-$code'),
              plan: plan,
              node: node,
              busy: model.editing,
              onCancel: () => setState(() {
                _editing = false;
                _result = null;
              }),
              onSave: (set) => _send([if (set.isNotEmpty) UpdateOp(code: code, set: set)], s.editSummary(code)),
            )
          else if (node == null)
            ..._projectFields(context, plan.project, plan.cycles)
          else
            ..._nodeFields(context, node),
          _section(context, s.history),
          _History(session: widget.session, code: code, node: node),
        ],
      ),
    );
  }

  Widget _actions(BuildContext context, PlanNode? node, bool canEdit) {
    final s = context.s;
    final t = context.tokens;
    final code = widget.code;
    final childType = childTypeOf(node?.type ?? 'project');
    return Wrap(
      spacing: NasaqSpace.s2,
      runSpacing: NasaqSpace.s2,
      children: [
        OutlinedButton.icon(
          key: const ValueKey('edit-node'),
          onPressed: canEdit ? () => setState(() => _editing = true) : null,
          icon: NasaqIcon('edit', size: 14, color: canEdit ? t.text : t.textSubtle),
          label: Text(s.editFields),
        ),
        OutlinedButton.icon(
          key: const ValueKey('ask-node'),
          onPressed: widget.readOnly ? null : () => widget.onAsk(code == planProjectCode ? const [] : [code]),
          icon: NasaqIcon('sparkle', size: 14, color: widget.readOnly ? t.textSubtle : t.text),
          label: Text(s.askPlanner),
        ),
        if (widget.onOpenRun != null && !widget.readOnly && (node?.isBrick ?? false) && !node!.superseded)
          OutlinedButton.icon(
            key: const ValueKey('open-in-run'),
            onPressed: () => widget.onOpenRun!(code),
            icon: NasaqIcon('play', size: 14, color: t.text),
            label: Text(node.status == 'ready' || node.status == 'rework' ? s.buildThisBrick : s.openInRun),
          ),
        PopupMenuButton<String>(
          key: const ValueKey('node-menu'),
          enabled: !widget.readOnly && !(node?.superseded ?? false),
          tooltip: s.moreActions,
          onSelected: (v) => switch (v) {
            'add' => _add(context, node),
            'move' => _move(context, node!),
            'supersede' => _supersede(context, node!),
            _ => null,
          },
          itemBuilder: (context) => [
            if (childType != null)
              PopupMenuItem(key: const ValueKey('menu-add'), value: 'add', child: Text(s.addChild(childType))),
            if (node != null && !node.frozen)
              PopupMenuItem(key: const ValueKey('menu-move'), value: 'move', child: Text(s.moveNode)),
            if (node != null && !node.frozen)
              PopupMenuItem(key: const ValueKey('menu-supersede'), value: 'supersede', child: Text(s.supersedeNode)),
          ],
          child: Padding(
            padding: const EdgeInsets.all(NasaqSpace.s2),
            child: NasaqIcon('more', size: 18, color: t.textMuted),
          ),
        ),
      ],
    );
  }

  Widget _refusal(BuildContext context, PlanEditResult r) {
    final s = context.s;
    final t = context.tokens;
    final draft = r.draft;
    return Container(
      key: const ValueKey('edit-refused'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.dangerSoft,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.danger),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          InlineNote(
            draft != null
                ? s.editRefused(draft.errors, r.rev)
                : r.conflict
                ? s.editConflict
                : r.error ?? '',
          ),
          if (draft != null)
            for (final f in draft.findings.where((f) => f.isError)) FindingRow(f, onTapNode: widget.onSelect),
        ],
      ),
    );
  }

  Widget _section(BuildContext context, String title) => Padding(
    padding: const EdgeInsets.only(top: NasaqSpace.s5, bottom: NasaqSpace.s2),
    child: Text(title, style: context.text.labelMedium),
  );

  Widget _field(BuildContext context, String label, Widget value) => Padding(
    padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(label, style: context.text.labelSmall?.copyWith(color: context.tokens.textMuted)),
        const SizedBox(height: 2),
        value,
      ],
    ),
  );

  Widget _text(BuildContext context, String v) {
    final t = context.tokens;
    if (v.isEmpty) return Text(context.s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle));
    return SelectableText(v, textDirection: directionOf(v, Directionality.of(context)), style: context.text.bodyMedium);
  }

  Widget _codes(BuildContext context, List<String> codes) {
    final t = context.tokens;
    if (codes.isEmpty) return Text(context.s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle));
    return Wrap(
      spacing: NasaqSpace.s1,
      runSpacing: NasaqSpace.s1,
      children: [
        for (final c in codes)
          ActionChip(
            key: ValueKey('dep-$c'),
            label: Text(c, style: context.mono(size: 12)),
            onPressed: widget.plan.node(c) == null ? null : () => widget.onSelect(c),
          ),
      ],
    );
  }

  Widget _criteria(BuildContext context, List<PlanCriterion> items) {
    final t = context.tokens;
    if (items.isEmpty) return Text(context.s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle));
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final c in items)
          Padding(
            padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  '• ${c.text}',
                  textDirection: directionOf(c.text, Directionality.of(context)),
                  style: context.text.bodySmall?.copyWith(color: t.text),
                ),
                if (c.check != null)
                  Padding(
                    padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s3, top: 2),
                    child: Directionality(
                      textDirection: TextDirection.ltr,
                      child: Container(
                        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 2),
                        decoration: BoxDecoration(
                          color: t.sunken,
                          borderRadius: BorderRadius.circular(NasaqRadius.xs),
                          border: Border.all(color: t.border),
                        ),
                        child: Text('\$ ${c.check}', style: context.mono(size: 12)),
                      ),
                    ),
                  )
                else
                  Padding(
                    padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s3, top: 2),
                    child: Text(context.s.noCheck, style: context.text.labelSmall?.copyWith(color: t.warning)),
                  ),
              ],
            ),
          ),
      ],
    );
  }

  List<Widget> _nodeFields(BuildContext context, PlanNode n) {
    final s = context.s;
    final t = context.tokens;
    final e = n.estimate;
    Widget f(String label, Widget v) => _field(context, label, v);
    return [
      _section(context, s.fields),
      if (n.description.isNotEmpty) f(s.fieldDescription, _text(context, n.description)),
      if (n.movedFrom != null) f(s.fieldMovedFrom, MonoText(n.movedFrom!, size: 12)),
      switch (n.type) {
        'pillar' => f(s.fieldOutcomes, _codes(context, n.outcomes)),
        'feature' => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            f(s.fieldPriority, Text(n.priority.isEmpty ? s.nothing : s.priority(n.priority))),
            f(s.fieldValue, _text(context, n.value)),
          ],
        ),
        'story' => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            f(s.fieldStatement, _text(context, n.statement)),
            f(s.fieldAcceptance, _criteria(context, n.acceptance)),
          ],
        ),
        _ => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            f(s.fieldDeliverable, _text(context, n.deliverable)),
            f(s.fieldAcceptance, _criteria(context, n.acceptance)),
            f(s.fieldContextFiles, PlanTextList(items: n.context.files, mono: true)),
            f(s.fieldContextSources, _codes(context, n.context.sources)),
            f(s.fieldContextContracts, PlanTextList(items: n.context.contracts, mono: true)),
            f(s.fieldContextNotes, _text(context, n.context.notes)),
            f(s.fieldTouches, PlanTextList(items: n.touches, mono: true)),
            f(s.fieldDependsOn, _codes(context, n.dependsOn)),
            if (n.follows != null) f(s.fieldFollows, _codes(context, [n.follows!])),
            f(
              s.fieldHints,
              n.hints.isEmpty
                  ? Text(s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle))
                  : Wrap(
                      spacing: NasaqSpace.s1,
                      runSpacing: NasaqSpace.s1,
                      children: [
                        for (final x in n.hints.needs) TagChip(x, bg: t.raised, fg: t.text),
                        if (n.hints.suggestedRole != null && n.hints.suggestedRole!.isNotEmpty)
                          TagChip(s.suggestedRole(n.hints.suggestedRole!), bg: t.raised, fg: t.textMuted),
                      ],
                    ),
            ),
            f(s.fieldRisk, Align(alignment: AlignmentDirectional.centerStart, child: PlanRiskChip(n.risk))),
            f(s.fieldHumanGate, Align(alignment: AlignmentDirectional.centerStart, child: HumanGateChips(n.humanGate))),
            f(
              s.fieldEstimate,
              Text(
                s.estimateLong(e.reviewMin, e.aiTurns, e.humanHours, e.confidence),
                key: const ValueKey('estimate-long'),
                style: context.text.bodySmall?.copyWith(color: t.text),
              ),
            ),
          ],
        ),
      },
    ];
  }

  List<Widget> _projectFields(BuildContext context, PlanProject p, List<PlanCycle> cycles) {
    final s = context.s;
    final t = context.tokens;
    Widget f(String label, Widget v) => _field(context, label, v);
    return [
      _section(context, s.fields),
      f(s.fieldVision, _text(context, p.vision)),
      f(
        s.fieldOutcomes,
        p.outcomes.isEmpty
            ? Text(s.nothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle))
            : PlanTextList(
                items: [for (final o in p.outcomes) '${o.id} ${o.text}${o.metric.isEmpty ? '' : ' · ${o.metric}'}'],
              ),
      ),
      f(s.fieldConstraints, PlanTextList(items: p.constraints)),
      f(s.fieldNonGoals, PlanTextList(items: p.nonGoals)),
      f(s.fieldAssumptions, PlanTextList(items: p.assumptions)),
      f(s.fieldOpenQuestions, PlanTextList(items: p.openQuestions)),
      f(s.sources, PlanTextList(items: [for (final x in p.sources) '${x.id} · ${x.gives.isEmpty ? x.path : x.gives}'])),
      f(
        s.fieldRisks,
        PlanTextList(items: [for (final r in p.risks) r.mitigation.isEmpty ? r.text : '${r.text} → ${r.mitigation}']),
      ),
      f(
        s.fieldCycles,
        PlanTextList(
          items: [
            for (final c in cycles)
              '${c.id}: ${c.goal}${c.reviewCapacityMin == null ? '' : ' · ${s.reviewCapacity(c.reviewCapacityMin!)}'}',
          ],
        ),
      ),
    ];
  }

  // ---- Structure ----

  Future<void> _add(BuildContext context, PlanNode? parent) async {
    final type = childTypeOf(parent?.type ?? 'project');
    if (type == null) return;
    final node = await showDialog<Map<String, Object?>>(
      context: context,
      builder: (_) => _AddNodeDialog(type: type, parent: parent?.id),
    );
    if (node == null || !context.mounted) return;
    await _send([AddOp(parent: parent?.id, node: node)], context.s.addSummary(type, parent?.id));
  }

  Future<void> _move(BuildContext context, PlanNode node) async {
    final parentType = parentTypeOf(node.type);
    final current = widget.plan.parentOf(node.id);
    final targets = [
      for (final n in widget.plan.nodes)
        if (n.type == parentType && !n.superseded && n.id != current) n,
    ];
    final to = await showDialog<String>(
      context: context,
      builder: (_) => _MoveDialog(node: node, targets: targets),
    );
    if (to == null || !context.mounted) return;
    await _send([MoveOp(code: node.id, to: to)], context.s.moveSummary(node.id, to));
  }

  Future<void> _supersede(BuildContext context, PlanNode node) async {
    final reason = await showDialog<String>(
      context: context,
      builder: (_) => _SupersedeDialog(node: node),
    );
    if (reason == null || !context.mounted) return;
    await _send([SupersedeOp(code: node.id, reason: reason)], context.s.supersedeSummary(node.id));
  }
}

/// A node's history across revisions: the `plan.node.*` events that name it, newest first.
class _History extends StatelessWidget {
  const _History({required this.session, required this.code, required this.node});
  final WorkspaceSession session;
  final String code;
  final PlanNode? node;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final events = [
      for (final e in session.events.reversed)
        if ((e.kind.startsWith('plan.node.') && '${e.payload['node']}' == code) ||
            (code == planProjectCode && e.kind == 'plan.revision_created'))
          e,
    ];
    final revisions = session.plan.revisions ?? const <PlanRevision>[];
    if (events.isEmpty) {
      return Text(
        session.eventsLive ? s.noHistory : s.historyLoading,
        style: context.text.bodySmall?.copyWith(color: t.textSubtle),
      );
    }
    return Column(
      key: const ValueKey('node-history'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final e in events)
          Builder(
            builder: (context) {
              final rev = e.payload['rev'] is num
                  ? (e.payload['rev'] as num).toInt()
                  : int.tryParse('${e.payload['rev']}');
              final cause = revisions.where((r) => r.rev == rev).firstOrNull?.cause;
              final when = agoUnix(context, e.tsMs ~/ 1000);
              return Padding(
                padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    NasaqIcon(
                      switch (e.kind) {
                        'plan.node.added' => 'plus',
                        'plan.node.moved' => 'arrow-right',
                        'plan.node.superseded' => 'minus',
                        _ => 'edit',
                      },
                      size: 14,
                      color: t.textMuted,
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Text(s.historyLine(e.kind, rev), style: context.text.bodySmall?.copyWith(color: t.text)),
                          if (cause != null && (cause.summary.isNotEmpty || cause.by.isNotEmpty))
                            Text(
                              [cause.summary, cause.by].where((x) => x.isNotEmpty).join(' · '),
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: context.text.labelSmall?.copyWith(color: t.textMuted),
                            ),
                        ],
                      ),
                    ),
                    if (when.isNotEmpty) Text(when, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
                  ],
                ),
              );
            },
          ),
      ],
    );
  }
}

/// The fields of one node as inputs; *Save changes* sends only what changed.
class _NodeEditor extends StatefulWidget {
  const _NodeEditor({
    super.key,
    required this.plan,
    required this.node,
    required this.busy,
    required this.onSave,
    required this.onCancel,
  });
  final MimarPlan plan;

  /// Null: the project block.
  final PlanNode? node;
  final bool busy;
  final ValueChanged<Map<String, Object?>> onSave;
  final VoidCallback onCancel;

  @override
  State<_NodeEditor> createState() => _NodeEditorState();
}

class _CriterionRow {
  _CriterionRow(PlanCriterion c)
    : text = TextEditingController(text: c.text),
      check = TextEditingController(text: c.check ?? '');
  final TextEditingController text, check;
  PlanCriterion get value =>
      PlanCriterion(text: text.text.trim(), check: check.text.trim().isEmpty ? null : check.text.trim());
  void dispose() {
    text.dispose();
    check.dispose();
  }
}

class _NodeEditorState extends State<_NodeEditor> {
  final _c = <String, TextEditingController>{};
  final _acceptance = <_CriterionRow>[];
  String _risk = '', _kind = '', _priority = '', _confidence = '';
  final _gates = <String>{};

  PlanNode? get n => widget.node;

  TextEditingController _ctl(String k, String v) => _c.putIfAbsent(k, () => TextEditingController(text: v));

  @override
  void initState() {
    super.initState();
    final n = widget.node;
    if (n == null) {
      final p = widget.plan.project;
      _ctl('title', p.title);
      _ctl('vision', p.vision);
      _ctl('constraints', p.constraints.join('\n'));
      _ctl('non_goals', p.nonGoals.join('\n'));
      _ctl('assumptions', p.assumptions.join('\n'));
      _ctl('open_questions', p.openQuestions.join('\n'));
      return;
    }
    _ctl('title', n.title);
    _ctl('description', n.description);
    _ctl('outcomes', n.outcomes.join(', '));
    _ctl('value', n.value);
    _ctl('statement', n.statement);
    _ctl('deliverable', n.deliverable);
    _ctl('touches', n.touches.join('\n'));
    _ctl('depends_on', n.dependsOn.join(', '));
    _ctl('files', n.context.files.join('\n'));
    _ctl('sources', n.context.sources.join(', '));
    _ctl('contracts', n.context.contracts.join('\n'));
    _ctl('notes', n.context.notes);
    _ctl('ai_turns', n.estimate.aiTurns?.toString() ?? '');
    _ctl('review_min', n.estimate.reviewMin?.toString() ?? '');
    _ctl('human_hours', n.estimate.humanHours == null ? '' : _num(n.estimate.humanHours!));
    _acceptance.addAll([for (final c in n.acceptance) _CriterionRow(c)]);
    _risk = n.risk;
    _kind = n.kind;
    _priority = n.priority;
    _confidence = n.estimate.confidence;
    _gates.addAll(n.humanGate.where((g) => g != 'none'));
  }

  static String _num(double v) => v == v.roundToDouble() ? '${v.toInt()}' : '$v';

  @override
  void dispose() {
    for (final c in _c.values) {
      c.dispose();
    }
    for (final a in _acceptance) {
      a.dispose();
    }
    super.dispose();
  }

  /// The fields that differ from the node, as `update`'s `set`.
  Map<String, Object?> _changes() {
    final set = <String, Object?>{};
    String v(String k) => _c[k]!.text.trim();
    void text(String k, String old) {
      if (v(k) != old) set[k] = v(k).isEmpty ? null : v(k);
    }

    void list(String k, List<String> old, {bool commas = false}) {
      final now = _lines(_c[k]!.text, commas: commas);
      if (!_sameList(now, old)) set[k] = now;
    }

    final n = this.n;
    if (n == null) {
      final p = widget.plan.project;
      text('title', p.title);
      text('vision', p.vision);
      list('constraints', p.constraints);
      list('non_goals', p.nonGoals);
      list('assumptions', p.assumptions);
      list('open_questions', p.openQuestions);
      return set;
    }
    if (v('title') != n.title) set['title'] = v('title');
    text('description', n.description);
    switch (n.type) {
      case 'pillar':
        list('outcomes', n.outcomes, commas: true);
      case 'feature':
        if (_priority != n.priority) set['priority'] = _priority;
        text('value', n.value);
      case 'story':
        text('statement', n.statement);
        _acceptanceChange(set, n);
      default:
        if (_kind != n.kind) set['kind'] = _kind;
        text('deliverable', n.deliverable);
        _acceptanceChange(set, n);
        list('touches', n.touches);
        list('depends_on', n.dependsOn, commas: true);
        final ctx = BrickContext(
          files: _lines(_c['files']!.text),
          sources: _lines(_c['sources']!.text, commas: true),
          contracts: _lines(_c['contracts']!.text),
          notes: v('notes'),
        );
        if (!_sameList(ctx.files, n.context.files) ||
            !_sameList(ctx.sources, n.context.sources) ||
            !_sameList(ctx.contracts, n.context.contracts) ||
            ctx.notes != n.context.notes) {
          set['context'] = ctx.toJson();
        }
        if (_risk != n.risk) set['risk'] = _risk;
        final gates = _gates.isEmpty
            ? ['none']
            : [
                for (final g in _gateOrder)
                  if (_gates.contains(g)) g,
              ];
        final oldGates = n.humanGate.isEmpty ? ['none'] : n.humanGate;
        if (!_sameList(gates, oldGates)) set['human_gate'] = gates.length == 1 ? gates.first : gates;
        final est = BrickEstimate(
          aiTurns: int.tryParse(v('ai_turns')),
          reviewMin: int.tryParse(v('review_min')),
          humanHours: double.tryParse(v('human_hours')),
          confidence: _confidence,
        );
        final o = n.estimate;
        if (est.aiTurns != o.aiTurns ||
            est.reviewMin != o.reviewMin ||
            est.humanHours != o.humanHours ||
            est.confidence != o.confidence) {
          set['estimate'] = est.toJson();
        }
    }
    return set;
  }

  void _acceptanceChange(Map<String, Object?> set, PlanNode n) {
    final now = [
      for (final a in _acceptance)
        if (a.value.text.isNotEmpty) a.value,
    ];
    if (!_sameList(now, n.acceptance)) set['acceptance'] = [for (final c in now) c.toJson()];
  }

  static const _gateOrder = ['approve_before', 'review', 'approve_after'];

  Widget _input(String key, String label, {int lines = 1, bool mono = false, String? hint, TextInputType? type}) {
    return Padding(
      padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
      child: TextField(
        key: ValueKey('field-$key'),
        controller: _c[key],
        minLines: lines,
        maxLines: lines == 1 ? 1 : lines + 4,
        keyboardType: type,
        style: mono ? context.mono(size: 13) : null,
        textDirection: mono ? TextDirection.ltr : null,
        decoration: InputDecoration(labelText: label, hintText: hint),
      ),
    );
  }

  Widget _choice(
    String key,
    String label,
    String value,
    List<String> options,
    String Function(String) name,
    ValueChanged<String> on,
  ) {
    return Padding(
      padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
      child: DropdownButtonFormField<String>(
        isExpanded: true,
        key: ValueKey('field-$key'),
        initialValue: options.contains(value) ? value : null,
        decoration: InputDecoration(labelText: label),
        items: [for (final o in options) DropdownMenuItem(value: o, child: Text(name(o)))],
        onChanged: (v) => setState(() => on(v ?? '')),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final n = this.n;
    final fields = <Widget>[
      _input('title', s.fieldTitle),
      if (n == null) ...[
        _input('vision', s.fieldVision, lines: 2),
        _input('constraints', s.fieldConstraints, lines: 2, hint: s.onePerLine),
        _input('non_goals', s.fieldNonGoals, lines: 2, hint: s.onePerLine),
        _input('assumptions', s.fieldAssumptions, lines: 2, hint: s.onePerLine),
        _input('open_questions', s.fieldOpenQuestions, lines: 2, hint: s.onePerLine),
      ] else ...[
        _input('description', s.fieldDescription, lines: 2),
        if (n.type == 'pillar') _input('outcomes', s.fieldOutcomes, mono: true, hint: 'O1, O2'),
        if (n.type == 'feature') ...[
          _choice(
            'priority',
            s.fieldPriority,
            _priority,
            const ['must', 'should', 'could', 'wont'],
            s.priority,
            (v) => _priority = v,
          ),
          _input('value', s.fieldValue, lines: 2),
        ],
        if (n.type == 'story') _input('statement', s.fieldStatement, lines: 2),
        if (n.isBrick) ...[
          _choice(
            'kind',
            s.fieldKind,
            _kind,
            const ['code', 'test', 'doc', 'design', 'research', 'spike', 'infra', 'data', 'review'],
            (k) => k,
            (v) => _kind = v,
          ),
          _input('deliverable', s.fieldDeliverable, lines: 2),
        ],
        if (n.type == 'story' || n.isBrick) _acceptanceEditor(context),
        if (n.isBrick) ...[
          _input('touches', s.fieldTouches, lines: 2, mono: true, hint: s.onePerLine),
          _input('depends_on', s.fieldDependsOn, mono: true, hint: '1.2.1.1, 0.1.1.1'),
          _input('files', s.fieldContextFiles, lines: 2, mono: true, hint: s.onePerLine),
          _input('sources', s.fieldContextSources, mono: true, hint: 'SRC1, SRC2'),
          _input('contracts', s.fieldContextContracts, lines: 1, mono: true, hint: s.onePerLine),
          _input('notes', s.fieldContextNotes, lines: 2),
          _choice(
            'risk',
            s.fieldRisk,
            _risk,
            const ['low', 'medium', 'high', 'critical'],
            s.planRiskLabel,
            (v) => _risk = v,
          ),
          Text(s.fieldHumanGate, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: NasaqSpace.s1),
          Wrap(
            spacing: NasaqSpace.s2,
            children: [
              for (final g in _gateOrder)
                FilterChip(
                  key: ValueKey('gate-$g'),
                  label: Text(s.humanGate(g)),
                  selected: _gates.contains(g),
                  onSelected: (on) => setState(() => on ? _gates.add(g) : _gates.remove(g)),
                ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s3),
          Row(
            children: [
              Expanded(child: _input('review_min', s.fieldReviewMin, type: TextInputType.number)),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: _input('ai_turns', s.fieldAiTurns, type: TextInputType.number)),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: _input('human_hours', s.fieldHumanHours, type: TextInputType.number)),
            ],
          ),
          _choice(
            'confidence',
            s.fieldConfidence,
            _confidence,
            const ['low', 'medium', 'high'],
            s.confidenceName,
            (v) => _confidence = v,
          ),
        ],
      ],
    ];
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s4),
      child: Column(
        key: const ValueKey('node-editor'),
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ...fields,
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            children: [
              FilledButton.icon(
                key: const ValueKey('save-node'),
                onPressed: widget.busy ? null : () => widget.onSave(_changes()),
                icon: widget.busy
                    ? const NasaqMark(size: 16, loading: true)
                    : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
                label: Text(s.saveChanges),
              ),
              TextButton(key: const ValueKey('cancel-edit'), onPressed: widget.onCancel, child: Text(s.discardChanges)),
            ],
          ),
        ],
      ),
    );
  }

  Widget _acceptanceEditor(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Padding(
      padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.fieldAcceptance, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: NasaqSpace.s1),
          for (var i = 0; i < _acceptance.length; i++)
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Expanded(
                    child: Column(
                      children: [
                        TextField(
                          key: ValueKey('acceptance-$i'),
                          controller: _acceptance[i].text,
                          decoration: InputDecoration(labelText: s.acceptanceText),
                        ),
                        const SizedBox(height: NasaqSpace.s1),
                        TextField(
                          key: ValueKey('check-$i'),
                          controller: _acceptance[i].check,
                          textDirection: TextDirection.ltr,
                          style: context.mono(size: 13),
                          decoration: InputDecoration(labelText: s.acceptanceCheck, hintText: 'cargo test -p …'),
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    key: ValueKey('remove-acceptance-$i'),
                    tooltip: s.removeItem,
                    onPressed: () => setState(() => _acceptance.removeAt(i).dispose()),
                    icon: NasaqIcon('trash', size: 16, color: t.textMuted),
                  ),
                ],
              ),
            ),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton.icon(
              key: const ValueKey('add-acceptance'),
              onPressed: () => setState(() => _acceptance.add(_CriterionRow(const PlanCriterion(text: '')))),
              icon: NasaqIcon('plus', size: 14, color: t.text),
              label: Text(s.addAcceptance),
            ),
          ),
        ],
      ),
    );
  }
}

/// *Add*: the new node's title and the fields its level needs.
class _AddNodeDialog extends StatefulWidget {
  const _AddNodeDialog({required this.type, required this.parent});
  final String type;
  final String? parent;

  @override
  State<_AddNodeDialog> createState() => _AddNodeDialogState();
}

class _AddNodeDialogState extends State<_AddNodeDialog> {
  final _title = TextEditingController(), _main = TextEditingController();
  final _acceptance = TextEditingController(), _check = TextEditingController(), _touches = TextEditingController();
  final _review = TextEditingController(text: '15'), _turns = TextEditingController(text: '20');
  String _kind = 'code', _risk = 'low', _priority = 'should';

  @override
  void dispose() {
    for (final c in [_title, _main, _acceptance, _check, _touches, _review, _turns]) {
      c.dispose();
    }
    super.dispose();
  }

  Map<String, Object?> _node() {
    final main = _main.text.trim();
    return {
      'type': widget.type,
      'title': _title.text.trim(),
      ...switch (widget.type) {
        'feature' => {'priority': _priority, if (main.isNotEmpty) 'value': main},
        'story' => {if (main.isNotEmpty) 'statement': main},
        'brick' => {
          'kind': _kind,
          'deliverable': main,
          'acceptance': [
            if (_acceptance.text.trim().isNotEmpty)
              {'text': _acceptance.text.trim(), if (_check.text.trim().isNotEmpty) 'check': _check.text.trim()},
          ],
          'touches': _lines(_touches.text),
          'risk': _risk,
          'human_gate': _risk == 'low' ? 'none' : 'review',
          'estimate': {'review_min': ?int.tryParse(_review.text.trim()), 'ai_turns': ?int.tryParse(_turns.text.trim())},
        },
        _ => const <String, Object?>{},
      },
    };
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final brick = widget.type == 'brick';
    return AlertDialog(
      title: Text(s.addChild(widget.type)),
      content: SizedBox(
        width: 460,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (widget.parent != null) ...[
                Text(s.under(widget.parent!), style: context.text.bodySmall),
                const SizedBox(height: NasaqSpace.s2),
              ],
              TextField(
                key: const ValueKey('add-title'),
                controller: _title,
                autofocus: true,
                decoration: InputDecoration(labelText: s.fieldTitle),
                onChanged: (_) => setState(() {}),
              ),
              if (widget.type != 'pillar') ...[
                const SizedBox(height: NasaqSpace.s3),
                TextField(
                  key: const ValueKey('add-main'),
                  controller: _main,
                  minLines: 2,
                  maxLines: 4,
                  decoration: InputDecoration(
                    labelText: switch (widget.type) {
                      'feature' => s.fieldValue,
                      'story' => s.fieldStatement,
                      _ => s.fieldDeliverable,
                    },
                  ),
                ),
              ],
              if (widget.type == 'feature') ...[
                const SizedBox(height: NasaqSpace.s3),
                DropdownButtonFormField<String>(
                  isExpanded: true,
                  initialValue: _priority,
                  decoration: InputDecoration(labelText: s.fieldPriority),
                  items: [
                    for (final p in const ['must', 'should', 'could', 'wont'])
                      DropdownMenuItem(value: p, child: Text(s.priority(p))),
                  ],
                  onChanged: (v) => setState(() => _priority = v ?? _priority),
                ),
              ],
              if (brick) ...[
                const SizedBox(height: NasaqSpace.s3),
                Row(
                  children: [
                    Expanded(
                      child: DropdownButtonFormField<String>(
                        isExpanded: true,
                        key: const ValueKey('add-kind'),
                        initialValue: _kind,
                        decoration: InputDecoration(labelText: s.fieldKind),
                        items: [
                          for (final k in const [
                            'code',
                            'test',
                            'doc',
                            'design',
                            'research',
                            'spike',
                            'infra',
                            'data',
                            'review',
                          ])
                            DropdownMenuItem(value: k, child: Text(k)),
                        ],
                        onChanged: (v) => setState(() => _kind = v ?? _kind),
                      ),
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      child: DropdownButtonFormField<String>(
                        isExpanded: true,
                        key: const ValueKey('add-risk'),
                        initialValue: _risk,
                        decoration: InputDecoration(labelText: s.fieldRisk),
                        items: [
                          for (final r in const ['low', 'medium', 'high', 'critical'])
                            DropdownMenuItem(value: r, child: Text(s.planRiskLabel(r))),
                        ],
                        onChanged: (v) => setState(() => _risk = v ?? _risk),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: NasaqSpace.s3),
                TextField(
                  key: const ValueKey('add-acceptance'),
                  controller: _acceptance,
                  decoration: InputDecoration(labelText: s.acceptanceText),
                ),
                const SizedBox(height: NasaqSpace.s2),
                TextField(
                  key: const ValueKey('add-check'),
                  controller: _check,
                  textDirection: TextDirection.ltr,
                  style: context.mono(size: 13),
                  decoration: InputDecoration(labelText: s.acceptanceCheck),
                ),
                const SizedBox(height: NasaqSpace.s2),
                TextField(
                  key: const ValueKey('add-touches'),
                  controller: _touches,
                  textDirection: TextDirection.ltr,
                  style: context.mono(size: 13),
                  minLines: 1,
                  maxLines: 3,
                  decoration: InputDecoration(labelText: s.fieldTouches, hintText: s.onePerLine),
                ),
                const SizedBox(height: NasaqSpace.s2),
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        key: const ValueKey('add-review'),
                        controller: _review,
                        keyboardType: TextInputType.number,
                        decoration: InputDecoration(labelText: s.fieldReviewMin),
                      ),
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      child: TextField(
                        key: const ValueKey('add-turns'),
                        controller: _turns,
                        keyboardType: TextInputType.number,
                        decoration: InputDecoration(labelText: s.fieldAiTurns),
                      ),
                    ),
                  ],
                ),
              ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('add-confirm'),
          onPressed: _title.text.trim().isEmpty ? null : () => Navigator.pop(context, _node()),
          child: Text(s.addChild(widget.type)),
        ),
      ],
    );
  }
}

/// *Move*: a new parent of the right level; the node keeps its code.
class _MoveDialog extends StatefulWidget {
  const _MoveDialog({required this.node, required this.targets});
  final PlanNode node;
  final List<PlanNode> targets;

  @override
  State<_MoveDialog> createState() => _MoveDialogState();
}

class _MoveDialogState extends State<_MoveDialog> {
  String? _to;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return AlertDialog(
      title: Text(s.moveTitle(widget.node.id)),
      content: SizedBox(
        width: 420,
        child: widget.targets.isEmpty
            ? Text(s.noMoveTargets)
            : DropdownButtonFormField<String>(
                key: const ValueKey('move-to'),
                initialValue: _to,
                isExpanded: true,
                decoration: InputDecoration(labelText: s.moveTo),
                items: [
                  for (final n in widget.targets)
                    DropdownMenuItem(
                      value: n.id,
                      child: Text('${n.id}  ${n.title}', overflow: TextOverflow.ellipsis),
                    ),
                ],
                onChanged: (v) => setState(() => _to = v),
              ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('move-confirm'),
          onPressed: _to == null ? null : () => Navigator.pop(context, _to),
          child: Text(s.moveNode),
        ),
      ],
    );
  }
}

/// *Supersede*: why. The node stays in the plan, marked, and its code is never reused.
class _SupersedeDialog extends StatefulWidget {
  const _SupersedeDialog({required this.node});
  final PlanNode node;

  @override
  State<_SupersedeDialog> createState() => _SupersedeDialogState();
}

class _SupersedeDialogState extends State<_SupersedeDialog> {
  final _reason = TextEditingController();

  @override
  void dispose() {
    _reason.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return AlertDialog(
      title: Text(s.supersedeTitle(widget.node.id)),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(s.supersedeLead, style: context.text.bodySmall),
            const SizedBox(height: NasaqSpace.s3),
            TextField(
              key: const ValueKey('supersede-reason'),
              controller: _reason,
              autofocus: true,
              decoration: InputDecoration(labelText: s.supersedeReason),
              onChanged: (_) => setState(() {}),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('supersede-confirm'),
          style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
          onPressed: _reason.text.trim().isEmpty ? null : () => Navigator.pop(context, _reason.text.trim()),
          child: Text(s.supersedeNode),
        ),
      ],
    );
  }
}
