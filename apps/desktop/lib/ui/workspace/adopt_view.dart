import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/existing_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../preview/markdown_view.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;
import 'env_widgets.dart' show ToneBox;
import 'existing_widgets.dart';
import 'intake_widgets.dart' show InlineNote;
import 'plan_view.dart' show PlanCard;

/// Below this width the draft goes under the discovery instead of beside it.
const _sideBySide = 1100.0;

/// Adopting a repository NASAQ has never seen (pipeline.md §9.6, case C): what discovery found
/// (languages, build systems, package managers, test commands, layout and areas, instruction
/// files, CI, `.env.example` names only, Git, the environment detected without running anything,
/// lines that tried to instruct an AI), the proposed `NASAQ.md` in an editor with a preview, what
/// approval writes, and the decision: *Approve*, *Approve with my edits* or *Cancel*. Nothing in the
/// repository changes before approval; a repository that changed since discovery has to be
/// discovered again.
class AdoptView extends StatefulWidget {
  const AdoptView({super.key, required this.session, this.onOpenBoard, this.onOpenPlan});
  final WorkspaceSession session;
  final VoidCallback? onOpenBoard, onOpenPlan;

  @override
  State<AdoptView> createState() => _AdoptViewState();
}

class _AdoptViewState extends State<AdoptView> {
  final _draft = TextEditingController();
  String? _draftOf;
  bool _preview = false;

  ExistingModel get model => widget.session.existing;

  @override
  void dispose() {
    _draft.dispose();
    super.dispose();
  }

  /// Puts the proposal's draft in the editor once per proposal (a new discovery replaces it).
  void _syncDraft(AdoptProposal p) {
    final id = '${p.treeHash}:${p.createdUnix}';
    if (_draftOf == id) return;
    _draftOf = id;
    _draft.text = p.nasaqMd;
  }

  bool _edited(AdoptProposal p) => _draft.text.trim() != p.nasaqMd.trim();

  Future<void> _cancel() async {
    final s = context.s;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.cancelAdoptTitle),
        content: Text(s.cancelAdoptBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.keepProposal)),
          FilledButton(
            key: const ValueKey('confirm-cancel-adopt'),
            style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.cancelAdopt),
          ),
        ],
      ),
    );
    if (ok == true) await model.decide('cancel');
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final p = model.proposal;
    if (p != null) _syncDraft(p);
    final header = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.adoptRepository, style: context.text.displaySmall),
        const SizedBox(height: NasaqSpace.s1),
        Text(s.adoptLead, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
        const SizedBox(height: NasaqSpace.s3),
        Container(
          key: const ValueKey('adopt-readonly-note'),
          padding: const EdgeInsets.all(NasaqSpace.s3),
          decoration: BoxDecoration(color: t.successSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
          child: Row(
            children: [
              NasaqIcon('shield', size: 16, color: t.success),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(s.nothingChangesBeforeApproval, style: context.text.bodySmall?.copyWith(color: t.text)),
              ),
            ],
          ),
        ),
      ],
    );
    final body = <Widget>[];
    final adopted = model.adopted;
    if (adopted != null) {
      body.add(_AdoptedCard(adopted: adopted, onOpenBoard: widget.onOpenBoard, onOpenPlan: widget.onOpenPlan));
    } else if (p == null) {
      body.add(_discoverCard(context));
    } else {
      body.add(
        LayoutBuilder(
          builder: (context, box) {
            final discovery = _DiscoveryCard(proposal: p);
            final draft = _draftCard(context, p);
            if (box.maxWidth < _sideBySide) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  draft,
                  const SizedBox(height: NasaqSpace.s4),
                  discovery,
                ],
              );
            }
            return Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(flex: 5, child: discovery),
                const SizedBox(width: NasaqSpace.s4),
                Expanded(flex: 6, child: draft),
              ],
            );
          },
        ),
      );
    }
    return ListView(
      key: const ValueKey('adopt-view'),
      padding: const EdgeInsets.all(NasaqSpace.s6),
      children: [
        header,
        const SizedBox(height: NasaqSpace.s4),
        ...body,
      ],
    );
  }

  Widget _discoverCard(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final busy = model.discovering;
    return PlanCard(
      key: const ValueKey('adopt-discover-card'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(s.discoverTitle, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s1),
          Text(s.discoverLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          const SizedBox(height: NasaqSpace.s3),
          FilledButton.icon(
            key: const ValueKey('adopt-discover'),
            onPressed: busy ? null : () => model.discover(),
            icon: busy
                ? const NasaqMark(size: 16, loading: true)
                : NasaqIcon('search', size: 16, color: context.colors.onPrimary),
            label: Text(busy ? s.discovering : s.discoverRepository),
          ),
          if (model.discoverError != null) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(model.discoverError!, key: const ValueKey('adopt-discover-error')),
          ],
        ],
      ),
    );
  }

  Widget _draftCard(BuildContext context, AdoptProposal p) {
    final s = context.s;
    final t = context.tokens;
    final busy = model.deciding;
    final res = model.adoptResult;
    final edited = _edited(p);
    final readOnly = p.nasaqMdExists;
    final editor = _preview
        ? Container(
            key: const ValueKey('adopt-preview'),
            constraints: const BoxConstraints(minHeight: 320, maxHeight: 520),
            padding: const EdgeInsets.all(NasaqSpace.s3),
            decoration: BoxDecoration(
              color: t.sunken,
              borderRadius: BorderRadius.circular(NasaqRadius.md),
              border: Border.all(color: t.border),
            ),
            child: SingleChildScrollView(child: MarkdownView(source: _draft.text)),
          )
        : Directionality(
            // NASAQ.md is a file: written and read left to right, like code.
            textDirection: TextDirection.ltr,
            child: TextField(
              key: const ValueKey('adopt-draft'),
              controller: _draft,
              readOnly: readOnly,
              minLines: 14,
              maxLines: 22,
              onChanged: (_) => setState(() {}),
              style: context.mono(size: 13),
              decoration: InputDecoration(
                filled: true,
                fillColor: t.sunken,
                border: OutlineInputBorder(borderRadius: BorderRadius.circular(NasaqRadius.md)),
              ),
            ),
          );
    return PlanCard(
      key: const ValueKey('adopt-draft-card'),
      tone: res?.conflict ?? false ? t.warning : null,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Wrap(
                  spacing: NasaqSpace.s2,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(s.proposedNasaqMd, style: context.text.titleMedium),
                    const MonoText('NASAQ.md', size: 12),
                    if (edited) TagChip(s.editedByYou, key: const ValueKey('adopt-edited'), bg: t.infoSoft, fg: t.info),
                  ],
                ),
              ),
              SegmentedButton<bool>(
                key: const ValueKey('adopt-draft-mode'),
                showSelectedIcon: false,
                segments: [
                  ButtonSegment(value: false, label: Text(s.editDraft)),
                  ButtonSegment(value: true, label: Text(s.previewDraft)),
                ],
                selected: {_preview},
                onSelectionChanged: (v) => setState(() => _preview = v.first),
              ),
            ],
          ),
          if (readOnly) ...[
            const SizedBox(height: NasaqSpace.s2),
            InlineNote(s.nasaqMdExists, danger: false, key: const ValueKey('adopt-md-exists')),
          ],
          const SizedBox(height: NasaqSpace.s3),
          editor,
          SubHeading(s.approvalWrites),
          PathList(p.writes, keyPrefix: 'adopt-write'),
          if (p.plan != null) ...[
            SubHeading(s.firstPlanTitle),
            for (final n in p.plan!.tree)
              Padding(
                key: ValueKey('adopt-pillar-${n.id}'),
                padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
                child: Row(
                  children: [
                    MonoText(n.id, size: 12, weight: FontWeight.w500),
                    const SizedBox(width: NasaqSpace.s2),
                    Text(n.title, style: context.text.bodySmall),
                    if (n.rollingWave) ...[
                      const SizedBox(width: NasaqSpace.s2),
                      TagChip(s.rollingWave, bg: t.raised, fg: t.textMuted),
                    ],
                  ],
                ),
              ),
          ],
          if (res != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            if (res.conflict)
              ToneBox(
                key: const ValueKey('adopt-conflict'),
                bg: t.warningSoft,
                fg: t.warning,
                title: s.repoChangedTitle,
                children: [
                  Text(res.error ?? '', style: context.text.bodySmall),
                  const SizedBox(height: NasaqSpace.s2),
                  Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: OutlinedButton.icon(
                      key: const ValueKey('adopt-rediscover'),
                      onPressed: model.discovering ? null : () => model.discover(refresh: true),
                      icon: NasaqIcon('search', size: 14, color: t.text),
                      label: Text(s.discoverAgain),
                    ),
                  ),
                ],
              )
            else if (res.notAllowed)
              ToneBox(
                key: const ValueKey('adopt-not-allowed'),
                bg: t.warningSoft,
                fg: t.warning,
                title: s.adoptNotAllowed,
                children: [Text(res.error ?? '', style: context.text.bodySmall)],
              )
            else
              InlineNote(res.error ?? '', key: const ValueKey('adopt-error')),
          ],
          const SizedBox(height: NasaqSpace.s4),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (edited && !readOnly)
                FilledButton.icon(
                  key: const ValueKey('adopt-approve-edits'),
                  onPressed: busy ? null : () => model.decide('approve_with_edits', nasaqMd: _draft.text),
                  icon: busy
                      ? const NasaqMark(size: 16, loading: true)
                      : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
                  label: Text(s.approveWithMyEdits),
                )
              else
                FilledButton.icon(
                  key: const ValueKey('adopt-approve'),
                  onPressed: busy ? null : () => model.decide('approve'),
                  icon: busy
                      ? const NasaqMark(size: 16, loading: true)
                      : NasaqIcon('check', size: 16, color: context.colors.onPrimary),
                  label: Text(s.approveAdoption),
                ),
              if (edited && !readOnly)
                OutlinedButton(
                  key: const ValueKey('adopt-approve-original'),
                  onPressed: busy ? null : () => model.decide('approve'),
                  child: Text(s.approveOriginal),
                ),
              if (edited && !readOnly)
                TextButton(
                  key: const ValueKey('adopt-reset-draft'),
                  onPressed: () => setState(() => _draft.text = p.nasaqMd),
                  child: Text(s.resetDraft),
                ),
              TextButton(
                key: const ValueKey('adopt-cancel'),
                onPressed: busy ? null : _cancel,
                child: Text(s.cancelAdopt, style: TextStyle(color: t.danger)),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Text(s.adoptApprovalNote, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
        ],
      ),
    );
  }
}

/// What discovery found, section by section. Ids, paths, commands and names stay in Mono.
class _DiscoveryCard extends StatelessWidget {
  const _DiscoveryCard({required this.proposal});
  final AdoptProposal proposal;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final d = proposal.discovery;
    final env = proposal.environment;
    final muted = context.text.bodySmall?.copyWith(color: t.textMuted);
    Widget found(List<AdoptFound> items, String key) => Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final f in items)
          Padding(
            key: ValueKey('$key-${f.id}'),
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
            child: Row(
              children: [
                MonoText(f.id, size: 12, weight: FontWeight.w500),
                const SizedBox(width: NasaqSpace.s2),
                Flexible(child: MonoText(f.file, size: 12, color: t.textMuted)),
              ],
            ),
          ),
      ],
    );
    Widget none() => Text(s.noneFound, style: muted);
    return PlanCard(
      key: const ValueKey('adopt-discovery'),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(s.discoveredTitle, style: context.text.titleMedium),
              MonoText(d.name, size: 13, weight: FontWeight.w500),
              Text(s.filesCount(proposal.files), style: muted),
            ],
          ),
          if (proposal.root.isNotEmpty) MonoText(proposal.root, size: 12, color: t.textMuted),
          SubHeading(s.languagesTitle),
          if (d.languages.isEmpty) none(),
          for (final l in d.languages)
            Padding(
              key: ValueKey('adopt-lang-${l.id}'),
              padding: const EdgeInsets.only(top: 3),
              child: Row(
                children: [
                  SizedBox(width: 96, child: MonoText(l.id, size: 12)),
                  Expanded(
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(NasaqRadius.pill),
                      child: LinearProgressIndicator(
                        value: l.share.clamp(0, 1).toDouble(),
                        minHeight: 6,
                        backgroundColor: t.raised,
                        color: t.info,
                      ),
                    ),
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  SizedBox(width: 92, child: Text(s.langShare(l.share, l.files), style: muted)),
                ],
              ),
            ),
          SubHeading(s.buildSystemsTitle),
          if (d.buildSystems.isEmpty) none() else found(d.buildSystems, 'adopt-build'),
          SubHeading(s.packageManagersTitle),
          if (d.packageManagers.isEmpty) none() else found(d.packageManagers, 'adopt-pm'),
          SubHeading(s.testCommandsTitle),
          if (d.testCommands.isEmpty) none(),
          for (final c in d.testCommands)
            Padding(
              key: ValueKey('adopt-test-${c.command}'),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
              child: Wrap(
                spacing: NasaqSpace.s2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  MonoText(c.command, size: 12, weight: FontWeight.w500),
                  if (c.from.isNotEmpty) Text(s.fromFile, style: muted),
                  if (c.from.isNotEmpty) MonoText(c.from, size: 12, color: t.textMuted),
                ],
              ),
            ),
          SubHeading(s.layoutTitle),
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            children: [
              for (final l in d.layout)
                Container(
                  key: ValueKey('adopt-layout-${l.path}'),
                  padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 2),
                  decoration: BoxDecoration(color: t.raised, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      MonoText('${l.path}/', size: 12),
                      const SizedBox(width: NasaqSpace.s1),
                      Text('${s.layoutKind(l.kind)} · ${l.files}', style: context.text.labelSmall),
                    ],
                  ),
                ),
            ],
          ),
          if (d.areas.isNotEmpty) ...[
            SubHeading(s.areasTitle),
            for (final a in d.areas)
              Padding(
                key: ValueKey('adopt-area-${a.path}'),
                padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
                child: Row(
                  children: [
                    Text(a.title, style: context.text.labelMedium),
                    const SizedBox(width: NasaqSpace.s2),
                    MonoText('${a.path}/', size: 12, color: t.textMuted),
                    const SizedBox(width: NasaqSpace.s2),
                    Flexible(child: MonoText(a.languages.join(', '), size: 12, color: t.textMuted)),
                  ],
                ),
              ),
          ],
          SubHeading(s.instructionFilesTitle),
          if (d.instructions.isEmpty && d.readme == null) none(),
          for (final i in d.instructions)
            Padding(
              key: ValueKey('adopt-instr-${i.file}'),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      MonoText(i.file, size: 12, weight: FontWeight.w500),
                      const SizedBox(width: NasaqSpace.s2),
                      Text(s.linesCount(i.lines), style: muted),
                    ],
                  ),
                  if (i.excerpt.isNotEmpty)
                    Text(
                      i.excerpt,
                      maxLines: 3,
                      overflow: TextOverflow.ellipsis,
                      textDirection: directionOf(i.excerpt, Directionality.of(context)),
                      textAlign: startAlign(context),
                      style: muted,
                    ),
                ],
              ),
            ),
          if (d.readme != null)
            Padding(
              key: const ValueKey('adopt-readme'),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: NasaqSpace.s1),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  MonoText(d.readme!.file, size: 12, weight: FontWeight.w500),
                  if (d.readme!.summary.isNotEmpty)
                    Text(
                      d.readme!.summary,
                      textDirection: directionOf(d.readme!.summary, Directionality.of(context)),
                      textAlign: startAlign(context),
                      style: muted,
                    ),
                ],
              ),
            ),
          if (d.suspicious.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s3),
            ToneBox(
              key: const ValueKey('adopt-suspicious'),
              bg: t.warningSoft,
              fg: t.warning,
              title: s.adoptSuspiciousTitle,
              children: [
                for (final l in d.suspicious)
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        MonoText(l.line == null ? l.file : '${l.file}:${l.line}', size: 12, color: t.textMuted),
                        const SizedBox(width: NasaqSpace.s2),
                        Expanded(
                          child: Text(
                            '“${l.text}”',
                            textDirection: directionOf(l.text, Directionality.of(context)),
                            textAlign: startAlign(context),
                            style: context.text.bodySmall?.copyWith(fontStyle: FontStyle.italic),
                          ),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ],
          SubHeading(s.ciTitle),
          if (d.ci.isEmpty) none(),
          for (final c in d.ci)
            Padding(
              key: ValueKey('adopt-ci-${c.file}'),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
              child: Wrap(
                spacing: NasaqSpace.s2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  MonoText(c.file, size: 12, weight: FontWeight.w500),
                  if (c.system.isNotEmpty) MonoText(c.system, size: 12, color: t.textMuted),
                  if (c.jobs.isNotEmpty) Text(s.ciJobs(c.jobs.length), style: muted),
                  if (c.jobs.isNotEmpty) MonoText(c.jobs.join(', '), size: 12, color: t.textMuted),
                ],
              ),
            ),
          SubHeading(s.envNamesTitle),
          if (d.envNames.isEmpty) none(),
          for (final e in d.envNames)
            Padding(
              key: ValueKey('adopt-env-${e.file}'),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  MonoText(e.file, size: 12, color: t.textMuted),
                  Wrap(
                    spacing: NasaqSpace.s2,
                    runSpacing: 2,
                    children: [for (final n in e.names) MonoText(n, size: 12, weight: FontWeight.w500)],
                  ),
                ],
              ),
            ),
          if (d.envNames.isNotEmpty) Text(s.namesOnly, key: const ValueKey('adopt-names-only'), style: muted),
          SubHeading(s.gitTitle),
          if (!d.git.repo)
            Text(s.noGit, style: muted)
          else
            Wrap(
              spacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                MonoText(d.git.branch ?? '?', size: 12, weight: FontWeight.w500),
                MonoText(d.git.shortHead, size: 12, color: t.textMuted),
                Text(s.uncommittedCount(d.git.uncommittedCount), style: muted),
              ],
            ),
          SubHeading(s.adoptEnvironmentTitle),
          for (final r in env.runtimes)
            Padding(
              key: ValueKey('adopt-runtime-${r.name}'),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: 2),
              child: Wrap(
                spacing: NasaqSpace.s2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  MonoText('${r.name} ${r.version ?? ''}'.trim(), size: 12, weight: FontWeight.w500),
                  TagChip(
                    s.runtimeSource(r.source),
                    bg: r.source == 'missing' ? t.warningSoft : t.raised,
                    fg: r.source == 'missing' ? t.warning : t.textMuted,
                  ),
                  if (r.evidence.isNotEmpty) MonoText(r.evidence, size: 12, color: t.textMuted),
                ],
              ),
            ),
          if (env.tools.isNotEmpty)
            Padding(
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, top: NasaqSpace.s1),
              child: Wrap(
                spacing: NasaqSpace.s3,
                runSpacing: 2,
                children: [
                  for (final tool in env.tools)
                    MonoText(
                      tool.found ? '${tool.id} ${tool.version ?? ''}'.trim() : '${tool.id} ✗',
                      size: 12,
                      color: tool.found ? t.text : t.warning,
                    ),
                ],
              ),
            ),
          Text(s.detectedWithoutRunning, style: muted),
          if (d.skipped.isNotEmpty) ...[
            SubHeading(s.skippedTitle),
            Wrap(
              spacing: NasaqSpace.s2,
              children: [for (final k in d.skipped) MonoText(k, size: 12, color: t.textMuted)],
            ),
          ],
        ],
      ),
    );
  }
}

/// The adoption was written: the request, plan rev 1, the files, the environment and the baseline.
class _AdoptedCard extends StatelessWidget {
  const _AdoptedCard({required this.adopted, this.onOpenBoard, this.onOpenPlan});
  final AdoptedMessage adopted;
  final VoidCallback? onOpenBoard, onOpenPlan;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final a = adopted;
    return PlanCard(
      key: const ValueKey('adopted'),
      tone: t.success,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              NasaqIcon('success', size: 20, color: t.success),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.adoptedTitle, style: context.text.titleMedium)),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s4,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              MonoText(a.request, size: 12, weight: FontWeight.w500),
              if (a.planRev != null) Text(s.revLabel(a.planRev!), style: context.text.bodySmall),
              if (a.gate != null) Text('G1 · ${s.gateStatus(a.gate!.status)}', style: context.text.bodySmall),
              Text(
                a.env.error != null
                    ? s.adoptedEnvFailed(a.env.error!)
                    : s.adoptedEnv(a.env.steps, approved: a.env.gate == 'approved'),
                style: context.text.bodySmall?.copyWith(color: a.env.error != null ? t.danger : t.textMuted),
              ),
              if (a.baseline != null) ...[
                Text(s.baselineCommit, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                MonoText(a.baseline!.length > 7 ? a.baseline!.substring(0, 7) : a.baseline!, size: 12),
              ] else if (a.baselineError != null)
                Text(s.baselineFailed(a.baselineError!), style: context.text.bodySmall?.copyWith(color: t.warning)),
            ],
          ),
          SubHeading(s.writtenFiles(a.written.length)),
          PathList(a.written, keyPrefix: 'adopted-file'),
          const SizedBox(height: NasaqSpace.s3),
          Wrap(
            spacing: NasaqSpace.s2,
            children: [
              if (onOpenBoard != null)
                FilledButton(
                  key: const ValueKey('adopted-open-board'),
                  onPressed: onOpenBoard,
                  child: Text(s.openBoard),
                ),
              if (onOpenPlan != null)
                OutlinedButton(
                  key: const ValueKey('adopted-open-plan'),
                  onPressed: onOpenPlan,
                  child: Text(s.openPlan),
                ),
            ],
          ),
        ],
      ),
    );
  }
}
