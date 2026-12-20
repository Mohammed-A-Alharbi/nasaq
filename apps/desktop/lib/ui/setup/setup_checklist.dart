import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/setup_model.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import '../workspace/capabilities_view.dart' show NoticeLine, TagChip;

/// Opens the screen a fix names: `settings`, `roles`, `capabilities` or `projects`.
typedef SetupViewOpener = void Function(String view);

/// The getting-started checklist from `setup_status`: a check or an open circle per item, its
/// title and the engine's detail, and for each item that isn't done one action: open a view, send
/// the engine command (showing progress until it replies), or the terminal command to copy.
class SetupChecklist extends StatelessWidget {
  const SetupChecklist({super.key, required this.model, required this.onOpenView, this.onHide, this.titled = true});
  final SetupModel model;
  final SetupViewOpener onOpenView;

  /// Hides the checklist; offered once everything required is done.
  final VoidCallback? onHide;

  /// Whether the card shows its own title and lead (on the home screen; Settings has a section title).
  final bool titled;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: model, builder: _build);

  Widget _build(BuildContext context, Widget? _) {
    final s = context.s;
    final lang = s.isArabic ? 'ar' : 'en';
    if (model.lang != lang) {
      WidgetsBinding.instance.addPostFrameCallback((_) => model.useLanguage(lang));
    }
    final t = context.tokens;
    final status = model.status;
    final items = status?.items ?? const <SetupItem>[];
    // One filled button: the first step that isn't done.
    final next = items.where((i) => !i.ok && i.fix != null).firstOrNull?.id;
    return Container(
      key: const ValueKey('setup-checklist'),
      padding: const EdgeInsets.all(NasaqSpace.s5),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            runSpacing: NasaqSpace.s1,
            children: [
              Wrap(
                spacing: NasaqSpace.s3,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (titled) Text(s.getStarted, style: context.text.titleMedium),
                  if (status != null)
                    TagChip(
                      s.setupProgress(status.done, status.total),
                      key: const ValueKey('setup-progress'),
                      bg: status.ready ? t.successSoft : t.raised,
                      fg: status.ready ? t.success : t.textMuted,
                    ),
                ],
              ),
              Wrap(
                children: [
                  TextButton(
                    key: const ValueKey('setup-refresh'),
                    onPressed: model.loading ? null : model.refresh,
                    child: Text(s.checkAgain),
                  ),
                  if (onHide != null && status != null && status.ready)
                    TextButton(key: const ValueKey('setup-hide'), onPressed: onHide, child: Text(s.hideChecklist)),
                ],
              ),
            ],
          ),
          if (titled) ...[
            const SizedBox(height: NasaqSpace.s1),
            Text(s.getStartedLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ],
          if (status != null && status.ready) ...[
            const SizedBox(height: NasaqSpace.s2),
            Row(
              key: const ValueKey('setup-ready'),
              children: [
                NasaqIcon('success', size: 16, color: t.success),
                const SizedBox(width: NasaqSpace.s2),
                Flexible(
                  child: Text(s.setupReady, style: context.text.bodyMedium?.copyWith(color: t.success)),
                ),
              ],
            ),
          ],
          if (model.error != null) NoticeLine(model.error!, danger: true, key: const ValueKey('setup-error')),
          const SizedBox(height: NasaqSpace.s3),
          for (final (n, item) in items.indexed) ...[
            if (n > 0) Divider(height: NasaqSpace.s6, color: t.border),
            _SetupRow(
              key: ValueKey('setup-${item.id}'),
              item: item,
              primary: item.id == next,
              model: model,
              onOpenView: onOpenView,
            ),
          ],
        ],
      ),
    );
  }
}

class _SetupRow extends StatelessWidget {
  const _SetupRow({
    super.key,
    required this.item,
    required this.primary,
    required this.model,
    required this.onOpenView,
  });
  final SetupItem item;
  final bool primary;
  final SetupModel model;
  final SetupViewOpener onOpenView;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final ambient = Directionality.of(context);
    final error = model.errors[item.id];
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: const EdgeInsets.only(top: 2),
          child: item.ok
              ? NasaqIcon('success', key: ValueKey('setup-done-${item.id}'), size: 20, color: t.success)
              : Container(
                  key: ValueKey('setup-open-${item.id}'),
                  width: 20,
                  height: 20,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    border: Border.all(color: item.required ? t.warning : t.borderStrong, width: 1.5),
                  ),
                ),
        ),
        const SizedBox(width: NasaqSpace.s3),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Wrap(
                spacing: NasaqSpace.s2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(
                    s.setupTitle(item.id, item.title),
                    style: context.text.titleSmall?.copyWith(color: item.ok ? t.textMuted : t.text),
                  ),
                  if (item.required && !item.ok) TagChip(s.setupRequired, bg: t.warningSoft, fg: t.warning),
                ],
              ),
              const SizedBox(height: 2),
              // The engine's detail is English; it reads in its own direction.
              Text(
                item.detail,
                textDirection: directionOf(item.detail, ambient),
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
              if (!item.ok && item.fix != null) ...[const SizedBox(height: NasaqSpace.s2), _fix(context, item.fix!)],
              if (error != null) NoticeLine(error, danger: true, key: ValueKey('setup-error-${item.id}')),
            ],
          ),
        ),
      ],
    );
  }

  Widget _fix(BuildContext context, SetupFix fix) {
    final s = context.s;
    final t = context.tokens;
    final label = s.setupFix(item.id, fix.label);
    if (fix.actionCmd != null && model.running(item.id)) {
      return Row(
        key: ValueKey('setup-running-${item.id}'),
        children: [
          const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2)),
          const SizedBox(width: NasaqSpace.s2),
          Flexible(
            child: Text(s.preparingTakesMinutes, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
          ),
        ],
      );
    }
    final VoidCallback? onPressed = fix.actionCmd != null
        ? () => model.runFix(item)
        : fix.view != null
        ? () => onOpenView(fix.view!)
        : null;
    if (onPressed == null) {
      return fix.command.isEmpty ? const SizedBox.shrink() : _CommandLine(fix.command, id: item.id);
    }
    final key = ValueKey('setup-fix-${item.id}');
    return Align(
      alignment: AlignmentDirectional.centerStart,
      child: primary
          ? FilledButton(key: key, onPressed: onPressed, child: Text(label))
          : OutlinedButton(key: key, onPressed: onPressed, child: Text(label)),
    );
  }
}

/// A terminal command in Mono, left to right, with a copy button.
class _CommandLine extends StatelessWidget {
  const _CommandLine(this.command, {required this.id});
  final String command, id;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.runInTerminal, style: context.text.labelMedium?.copyWith(color: t.textMuted)),
        const SizedBox(height: NasaqSpace.s1),
        Container(
          padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s3, end: NasaqSpace.s1),
          decoration: BoxDecoration(color: t.sunken, borderRadius: BorderRadius.circular(NasaqRadius.md)),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Flexible(child: MonoText(command, key: ValueKey('setup-command-$id'), size: 13)),
              IconButton(
                key: ValueKey('setup-copy-$id'),
                tooltip: s.copyCommand,
                onPressed: () {
                  Clipboard.setData(ClipboardData(text: command));
                  ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text(s.commandCopied)));
                },
                icon: NasaqIcon('copy', size: 16, color: t.textMuted),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
