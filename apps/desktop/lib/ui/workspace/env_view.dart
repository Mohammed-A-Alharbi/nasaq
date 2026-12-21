import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/editor_tabs.dart';
import '../../state/env_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'env_canvas.dart';
import 'env_cards.dart';
import 'env_panel.dart';
import 'inspector.dart' show TerminalOutput;
import 'intake_widgets.dart' show InlineNote;
import 'plan_widgets.dart' show GateStatusChip;

/// Below this width the side panel goes under the canvas instead of beside it.
const _sideBySide = 900.0;

/// The Environment view (Al-Muassis, Stage 3): what is installed, the environment plan as a canvas
/// of steps (C7) or a list, gate G3, isolation, applying step by step with live output and resuming
/// after a stop, and the readiness report. The selected step's side panel says what it does, why,
/// how it is checked, and what to do when it fails or needs you. Everything is the engine's: this
/// view sends commands and draws replies.
class EnvView extends StatefulWidget {
  const EnvView({super.key, required this.session, this.onOpenView, this.onOpenAssign});
  final WorkspaceSession session;

  /// Opens a workspace view (Connections for a secret, Settings for a provider).
  final ValueChanged<WorkspaceView>? onOpenView;

  /// Opens the Assignment view (MIMAR+ and G2).
  final VoidCallback? onOpenAssign;

  @override
  State<EnvView> createState() => _EnvViewState();
}

class _EnvViewState extends State<EnvView> {
  final _fit = ValueNotifier<int>(0);
  String? _selected;
  bool _table = false, _cardsOpen = true;

  WorkspaceSession get session => widget.session;
  EnvModel get model => session.env;

  @override
  void dispose() {
    _fit.dispose();
    super.dispose();
  }

  void _select(String id) => setState(() => _selected = id);

  Future<void> _showFiles() async {
    await model.loadFiles();
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (_) => ListenableBuilder(
        listenable: model,
        builder: (context, _) => _FilesDialog(files: model.files),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final current = model.current;
    final plan = model.plan;
    return LayoutBuilder(
      builder: (context, box) {
        if (current == null && model.loadError == null) {
          return const Center(child: NasaqMark(size: 40, loading: true));
        }
        final top = <Widget>[
          _header(context, plan),
          if (model.loadError != null && current == null) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(model.loadError!),
          ],
          if (plan == null) ...[
            const SizedBox(height: NasaqSpace.s4),
            EnvStartCard(
              model: model,
              g2: session.assign.gate?.status ?? session.assign.current?.gate,
              onOpenAssign: widget.onOpenAssign,
            ),
            const SizedBox(height: NasaqSpace.s3),
            EnvDetectionCard(model: model),
          ],
          if (plan != null && _cardsOpen) ...[const SizedBox(height: NasaqSpace.s4), ..._cards(context, plan)],
        ];
        final cards = ConstrainedBox(
          constraints: BoxConstraints(maxHeight: plan == null ? box.maxHeight - 48 : box.maxHeight * 0.45),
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
                const SizedBox(height: NasaqSpace.s3),
                Expanded(child: _body(context, plan, box.maxWidth)),
              ],
            ],
          ),
        );
      },
    );
  }

  /// G3 and the apply side by side, then isolation and detection, then the readiness report.
  List<Widget> _cards(BuildContext context, EnvPlan plan) {
    Widget pair(Widget a, Widget b) => LayoutBuilder(
      builder: (context, box) => box.maxWidth < 980
          ? Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                a,
                const SizedBox(height: NasaqSpace.s3),
                b,
              ],
            )
          : Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(child: a),
                const SizedBox(width: NasaqSpace.s3),
                Expanded(child: b),
              ],
            ),
    );
    final r = model.readiness;
    return [
      pair(EnvGateCard(model: model, plan: plan), EnvApplyCard(session: session, plan: plan, onSelect: _select)),
      if (r != null) ...[
        const SizedBox(height: NasaqSpace.s3),
        EnvReadinessCard(report: r, current: model.readinessCurrent, onSelect: _select),
      ],
      const SizedBox(height: NasaqSpace.s3),
      pair(EnvIsolationCard(model: model), EnvDetectionCard(model: model)),
      if (plan.warnings.isNotEmpty) ...[
        const SizedBox(height: NasaqSpace.s3),
        for (final w in plan.warnings) InlineNote(w, danger: false),
      ],
    ];
  }

  Widget _header(BuildContext context, EnvPlan? plan) {
    final s = context.s;
    final t = context.tokens;
    final title = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.environment, style: context.text.displaySmall),
        const SizedBox(height: NasaqSpace.s1),
        Text(
          s.envLead,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: context.text.bodyMedium?.copyWith(color: t.textMuted),
        ),
        if (plan != null) ...[
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (plan.request != null) TagChip(plan.request!, bg: t.raised, fg: t.text),
              TagChip(s.envPlanLabel(plan.id), key: const ValueKey('env-plan-id'), bg: t.raised, fg: t.text),
              if (plan.assignRev != null) TagChip(s.assignRevLabel(plan.assignRev!), bg: t.raised, fg: t.textMuted),
              TagChip(s.tierLabel(plan.isolation.tier), bg: t.raised, fg: t.textMuted),
              GateStatusChip(model.gateStatus, auto: model.gate?.auto ?? false, gate: 'G3'),
              if (model.ready)
                TagChip(s.readyLabel, key: const ValueKey('env-ready-chip'), bg: t.successSoft, fg: t.success),
            ],
          ),
        ],
      ],
    );
    if (plan == null) return title;
    final actions = Wrap(
      spacing: NasaqSpace.s2,
      runSpacing: NasaqSpace.s2,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        SegmentedButton<bool>(
          key: const ValueKey('env-mode'),
          showSelectedIcon: false,
          segments: [
            ButtonSegment(
              value: false,
              label: Text(s.stepsCanvas),
              icon: NasaqIcon('route', size: 14, color: t.text),
            ),
            ButtonSegment(
              value: true,
              label: Text(s.tableView),
              icon: NasaqIcon('menu', size: 14, color: t.text),
            ),
          ],
          selected: {_table},
          onSelectionChanged: (v) => setState(() => _table = v.first),
        ),
        if (!_table) TextButton(key: const ValueKey('env-fit'), onPressed: () => _fit.value++, child: Text(s.fitBoard)),
        TextButton(
          key: const ValueKey('env-cards'),
          onPressed: () => setState(() => _cardsOpen = !_cardsOpen),
          child: Text(_cardsOpen ? s.hideSummary : s.showSummary),
        ),
        TextButton(key: const ValueKey('env-files'), onPressed: _showFiles, child: Text(s.envFiles)),
        OutlinedButton.icon(
          key: const ValueKey('env-plan-again'),
          onPressed: model.planning || model.applying ? null : () => model.makePlan(),
          icon: model.planning ? const NasaqMark(size: 14, loading: true) : NasaqIcon('runs', size: 14, color: t.text),
          label: Text(s.planAgain),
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

  Widget _body(BuildContext context, EnvPlan plan, double width) {
    final t = context.tokens;
    final selected = _selected != null && plan.step(_selected!) != null ? _selected : null;
    final canvas = Container(
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        color: _table ? t.surface : t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: plan.steps.isEmpty
          ? Center(
              child: Padding(
                padding: const EdgeInsets.all(NasaqSpace.s6),
                child: Text(
                  context.s.nothingToSetUp,
                  textAlign: TextAlign.center,
                  style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                ),
              ),
            )
          : _table
          ? EnvTable(model: model, plan: plan, selected: selected, onSelect: _select)
          : EnvCanvas(session: session, plan: plan, selected: selected, onSelect: _select, fitSignal: _fit),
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
                  context.s.selectStepHint,
                  textAlign: TextAlign.center,
                  style: context.text.bodySmall?.copyWith(color: t.textMuted),
                ),
              ),
            )
          : EnvSidePanel(session: session, step: plan.step(selected)!, onOpenView: widget.onOpenView),
    );
    if (width < _sideBySide) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(flex: 3, child: canvas),
          const SizedBox(height: NasaqSpace.s3),
          Expanded(flex: 2, child: panel),
        ],
      );
    }
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(child: canvas),
        const SizedBox(width: NasaqSpace.s3),
        SizedBox(width: 400, child: panel),
      ],
    );
  }
}

/// `env.toml`, `env.lock` and the container definition, as the engine read them.
class _FilesDialog extends StatelessWidget {
  const _FilesDialog({required this.files});
  final EnvFilesMessage? files;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final f = files;
    Widget file(String key, EnvFile e, String name) => Padding(
      key: ValueKey('env-file-$key'),
      padding: const EdgeInsets.only(bottom: NasaqSpace.s4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          MonoText(e.path.isEmpty ? name : e.path, size: 12, weight: FontWeight.w500),
          const SizedBox(height: NasaqSpace.s1),
          if (!e.exists)
            Text(s.fileNotWrittenYet, style: context.text.bodySmall?.copyWith(color: t.textMuted))
          else
            TerminalOutput(e.text),
        ],
      ),
    );
    return AlertDialog(
      title: Text(s.envFiles),
      content: SizedBox(
        width: 640,
        height: 520,
        child: f == null
            ? const Center(child: NasaqMark(size: 32, loading: true))
            : SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    file('toml', f.envToml, '.nasaq/env/env.toml'),
                    file('lock', f.envLock, '.nasaq/env/env.lock'),
                    file('container', f.container, '.nasaq/env/container/devcontainer.json'),
                  ],
                ),
              ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(s.close))],
    );
  }
}
