import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/draft.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'attachments.dart';
import 'intake_widgets.dart';

/// The planning modes a request can ask for; `auto` lets intake pick by size.
const planningModes = ['auto', 'lamha', 'mujaz', 'mufassal', 'shamil'];

/// The `cloud` choices for sources, as in Capabilities → Privacy.
const sourcesCloudChoices = ['never', 'ask', 'allow'];

/// *New request*: the text, attachments (dropped on the workspace, pasted with Ctrl+V, picked or by path,
/// the same way as the chat), and preferences: planning mode, clarifying questions, and whether
/// sources may go to a cloud model (the project's setting unless changed). *Start intake* sends
/// `submit_task` and shows the intake stage's progress until the engine answers with the request.
class RequestComposer extends StatefulWidget {
  const RequestComposer({
    super.key,
    required this.session,
    required this.draft,
    required this.onSubmitted,
    required this.onCancel,
    this.clipboard,
  });
  final WorkspaceSession session;
  final Draft draft;

  /// Called with the request the engine made, to open it.
  final ValueChanged<TaskInfo> onSubmitted;
  final VoidCallback onCancel;
  final ClipboardReader? clipboard;

  @override
  State<RequestComposer> createState() => _RequestComposerState();
}

class _RequestComposerState extends State<RequestComposer> {
  final _c = TextEditingController();
  final _focus = FocusNode(debugLabel: 'request');
  String _mode = 'auto';
  bool _ask = true;

  /// The sources choice when it differs from the project's; null follows the project.
  String? _cloud;

  WorkspaceSession get session => widget.session;
  ClipboardReader get _clip => widget.clipboard ?? const ClipboardReader();

  @override
  void initState() {
    super.initState();
    _c.addListener(_changed);
    widget.draft.addListener(_changed);
  }

  @override
  void dispose() {
    widget.draft.removeListener(_changed);
    _c.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _changed() => setState(() {});

  /// The project's `cloud` setting in force, if the settings were read.
  String? get _projectCloud {
    final v = session.settings?['cloud']?.effective;
    return v == null ? null : '$v';
  }

  bool get _canStart => (_c.text.trim().isNotEmpty || !widget.draft.isEmpty) && !session.intake.submitting;

  Future<void> _start() async {
    if (!_canStart) return;
    final d = widget.draft;
    // A typed path of a file attaches it; the request is written next.
    if (attachTypedPaths(d, _c, session.projectPath)) return;
    final (task, _) = await session.intake.submit(
      d.compose(_c.text),
      paths: d.paths,
      blobs: d.blobs,
      preferences: TaskPreferences(planningMode: _mode, clarification: _ask ? 'ask' : 'skip', sourcesCloud: _cloud),
    );
    if (task == null || !mounted) return;
    _c.clear();
    d.clear();
    widget.onSubmitted(task);
  }

  Future<void> _pick() async {
    await pickInto(widget.draft);
    _focus.requestFocus();
  }

  Future<void> _byPath() async {
    await attachByPath(context, widget.draft, session.projectPath);
    _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final intake = session.intake;
    final busy = intake.submitting;
    final run = busy ? intakeRun(session, since: intake.submittedAt) : null;
    final projectCloud = _projectCloud;
    final cloudShown = _cloud ?? projectCloud ?? 'ask';
    return Container(
      key: const ValueKey('request-composer'),
      padding: const EdgeInsets.all(NasaqSpace.s4),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: _focus.hasFocus ? t.focus : t.borderStrong),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.newRequest, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s3),
          if (!widget.draft.isEmpty) ...[DraftChips(draft: widget.draft), const SizedBox(height: NasaqSpace.s2)],
          Focus(
            onFocusChange: (_) => setState(() {}),
            child: AttachmentPaste(
              draft: widget.draft,
              box: _c,
              clipboard: _clip,
              base: session.projectPath,
              child: TextField(
                key: const ValueKey('request-text'),
                controller: _c,
                focusNode: _focus,
                autofocus: true,
                enabled: !busy,
                minLines: 4,
                maxLines: 14,
                keyboardType: TextInputType.multiline,
                textInputAction: TextInputAction.newline,
                decoration: InputDecoration(
                  labelText: s.requestText,
                  hintText: s.requestHint,
                  alignLabelWithHint: true,
                ),
              ),
            ),
          ),
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s1,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              TextButton.icon(
                key: const ValueKey('request-attach'),
                onPressed: busy ? null : _pick,
                icon: NasaqIcon('link', size: 16, color: t.textMuted),
                label: Text(s.attachFiles),
              ),
              TextButton.icon(
                key: const ValueKey('request-attach-by-path'),
                onPressed: busy ? null : _byPath,
                icon: NasaqIcon('file', size: 16, color: t.textMuted),
                label: Text(s.attachByPathShort),
              ),
              Padding(
                padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s1),
                child: Text(s.requestAttachKeys, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s4),
          Text(s.preferences, style: context.text.labelMedium),
          const SizedBox(height: NasaqSpace.s2),
          Wrap(
            spacing: NasaqSpace.s6,
            runSpacing: NasaqSpace.s4,
            crossAxisAlignment: WrapCrossAlignment.start,
            children: [
              _Labelled(
                label: s.planningMode,
                child: SizedBox(
                  width: 260,
                  child: DropdownButton<String>(
                    key: const ValueKey('request-mode'),
                    icon: const NasaqIcon('chevron-down', size: 16),
                    isExpanded: true,
                    value: _mode,
                    onChanged: busy ? null : (v) => setState(() => _mode = v ?? 'auto'),
                    items: [
                      for (final m in planningModes)
                        DropdownMenuItem(
                          value: m,
                          child: Text(s.planningModeLabel(m), overflow: TextOverflow.ellipsis),
                        ),
                    ],
                  ),
                ),
              ),
              _Labelled(
                label: s.askClarifying,
                lead: _ask ? null : s.askClarifyingLead,
                child: Switch(
                  key: const ValueKey('request-ask'),
                  value: _ask,
                  onChanged: busy ? null : (v) => setState(() => _ask = v),
                ),
              ),
              _Labelled(
                label: s.sourcesCloud,
                lead: projectCloud == null ? s.sourcesCloudUnknown : s.sourcesCloudDefault(projectCloud),
                child: SegmentedButton<String>(
                  key: const ValueKey('request-cloud'),
                  showSelectedIcon: false,
                  segments: [
                    for (final c in sourcesCloudChoices) ButtonSegment(value: c, label: Text(s.cloudChoice(c))),
                  ],
                  selected: {cloudShown},
                  onSelectionChanged: busy
                      ? null
                      : (v) => setState(() => _cloud = v.first == (projectCloud ?? 'ask') ? null : v.first),
                ),
              ),
            ],
          ),
          if (intake.submitError != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineNote(intake.submitError!, key: const ValueKey('request-error')),
          ],
          const SizedBox(height: NasaqSpace.s4),
          if (busy) _Progress(run: run),
          if (busy) const SizedBox(height: NasaqSpace.s3),
          Wrap(
            alignment: WrapAlignment.end,
            crossAxisAlignment: WrapCrossAlignment.center,
            runSpacing: NasaqSpace.s2,
            children: [
              TextButton(
                onPressed: busy
                    ? null
                    : () {
                        intake.clearSubmitError();
                        widget.onCancel();
                      },
                child: Text(s.cancelRequest),
              ),
              const SizedBox(width: NasaqSpace.s2),
              FilledButton.icon(
                key: const ValueKey('start-intake'),
                onPressed: _canStart ? _start : null,
                icon: NasaqIcon('play', size: 16, color: _canStart ? context.colors.onPrimary : t.textSubtle),
                label: Text(s.startIntake),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// A preference: its label (and a line under it), then the control.
class _Labelled extends StatelessWidget {
  const _Labelled({required this.label, this.lead, required this.child});
  final String label;
  final String? lead;
  final Widget child;

  @override
  Widget build(BuildContext context) => ConstrainedBox(
    constraints: const BoxConstraints(maxWidth: 360),
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(label, style: context.text.bodyMedium),
        const SizedBox(height: NasaqSpace.s1),
        child,
        if (lead != null) ...[
          const SizedBox(height: NasaqSpace.s1),
          Text(lead!, style: context.text.bodySmall?.copyWith(color: context.tokens.textMuted)),
        ],
      ],
    ),
  );
}

/// The intake stage's progress while a request is being taken in.
class _Progress extends StatelessWidget {
  const _Progress({required this.run});
  final StageRun? run;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = run;
    final hasSteps = r != null && r.total > 0;
    return Container(
      key: const ValueKey('intake-progress'),
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const LiveDot(size: 7),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(r == null ? s.intakeStarting : s.intakeRunning, style: context.text.labelMedium)),
              if (hasSteps)
                Text(s.stepOf(r.step, r.total), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            ],
          ),
          if (hasSteps) ...[
            const SizedBox(height: NasaqSpace.s2),
            ClipRRect(
              borderRadius: BorderRadius.circular(NasaqRadius.pill),
              child: LinearProgressIndicator(
                value: (r.step / r.total).clamp(0, 1).toDouble(),
                minHeight: 4,
                color: t.dot,
                backgroundColor: t.raised,
              ),
            ),
          ],
          if (r != null && r.message.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(r.message, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
        ],
      ),
    );
  }
}
