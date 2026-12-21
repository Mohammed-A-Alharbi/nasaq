import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';

/// The colours and icon a step state is drawn with.
(Color bg, Color fg, String icon) envStateStyle(NasaqTokens t, String state) => switch (state) {
  'done' => (t.successSoft, t.success, 'check'),
  'failed' => (t.dangerSoft, t.danger, 'close'),
  'needs_input' => (t.warningSoft, t.warning, 'help'),
  'running' => (t.infoSoft, t.info, 'play'),
  'skipped' => (t.raised, t.textMuted, 'arrow-right'),
  _ => (t.raised, t.textMuted, 'clock'),
};

/// A step's state as a chip: pending, running (with the live dot), done, failed, skipped, needs input.
class EnvStateChip extends StatelessWidget {
  const EnvStateChip(this.state, {super.key, this.live = true});
  final String state;

  /// Whether a running step shows the live dot (one per region).
  final bool live;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg, icon) = envStateStyle(t, state);
    return Container(
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (state == 'running' && live) const LiveDot(size: 6) else NasaqIcon(icon, size: 11, color: fg),
          const SizedBox(width: 3),
          Flexible(
            child: Text(
              context.s.envState(state),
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

/// A step's change: `+` add, `~` fix (drift from env.lock), `=` check (changes nothing it doesn't own).
class EnvChangeMark extends StatelessWidget {
  const EnvChangeMark(this.change, {super.key});
  final String change;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (sign, bg, fg) = switch (change) {
      'add' => ('+', t.successSoft, t.success),
      'fix' => ('~', t.warningSoft, t.warning),
      _ => ('=', t.raised, t.textMuted),
    };
    return Tooltip(
      message: context.s.envChange(change),
      child: Container(
        width: 20,
        height: 18,
        alignment: Alignment.center,
        decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.xs)),
        child: Text(
          sign,
          style: context.mono(color: fg, size: 12, weight: FontWeight.w500),
        ),
      ),
    );
  }
}

/// A command to run yourself, in Mono and left to right, with the shell it is for and a copy button.
class CommandBlock extends StatelessWidget {
  const CommandBlock({super.key, required this.label, required this.command, required this.id});

  /// The shell it is for (`Windows (PowerShell)`).
  final String label;
  final String command;

  /// Keys: `command-<id>` and `copy-<id>`.
  final String id;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(label, style: context.text.labelSmall?.copyWith(color: t.textMuted)),
        const SizedBox(height: 2),
        Container(
          padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s3, end: NasaqSpace.s1),
          decoration: BoxDecoration(color: t.sunken, borderRadius: BorderRadius.circular(NasaqRadius.md)),
          child: Directionality(
            textDirection: TextDirection.ltr,
            child: Row(
              children: [
                Expanded(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
                    child: SelectableText(command, key: ValueKey('command-$id'), style: context.mono(size: 12)),
                  ),
                ),
                IconButton(
                  key: ValueKey('copy-$id'),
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
        ),
      ],
    );
  }
}

/// The commands of a guide or diagnosis for Windows and Linux; the one for this computer first.
List<Widget> osCommands(
  BuildContext context, {
  required String? windows,
  required String? linux,
  required String id,
  String family = 'windows',
}) {
  final s = context.s;
  final win = windows == null ? null : CommandBlock(label: s.windowsShell, command: windows, id: '$id-windows');
  final lin = linux == null ? null : CommandBlock(label: s.linuxShell, command: linux, id: '$id-linux');
  final order = family == 'windows' ? [win, lin] : [lin, win];
  return [
    for (final w in order)
      if (w != null)
        Padding(
          padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
          child: w,
        ),
  ];
}

/// A step a person has to do: what to install, the commands for Windows and Linux, the docs, and
/// what to do after.
class GuideBlock extends StatelessWidget {
  const GuideBlock({super.key, required this.guide, required this.id, this.family = 'windows'});
  final EnvGuide guide;
  final String id;

  /// This computer's system, from detection: its command goes first.
  final String family;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final g = guide;
    return Column(
      key: ValueKey('guide-$id'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (g.summary.isNotEmpty) ...[
          Text(g.summary, style: context.text.bodySmall?.copyWith(color: t.text)),
          const SizedBox(height: NasaqSpace.s2),
        ],
        ...osCommands(context, windows: g.windows, linux: g.linux, id: id, family: family),
        if (g.docs != null)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton.icon(
              key: ValueKey('docs-$id'),
              onPressed: () {
                final u = Uri.tryParse(g.docs!);
                if (u != null) launchUrl(u);
              },
              icon: NasaqIcon('arrow-up-right', size: 14, color: t.text),
              label: Text(s.openDocs(Uri.tryParse(g.docs!)?.host ?? g.docs!)),
            ),
          ),
        if (g.then == 'retry_env_step')
          Text(s.guideThenRetry, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
      ],
    );
  }
}

/// A labelled block in a card or panel: a small title, then [child].
class EnvField extends StatelessWidget {
  const EnvField({super.key, required this.label, required this.child});
  final String label;
  final Widget child;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(label, style: context.text.labelSmall?.copyWith(color: context.tokens.textMuted)),
        const SizedBox(height: 2),
        child,
      ],
    ),
  );
}

/// A tinted note box: [title] in the tone's colour, then [body].
class ToneBox extends StatelessWidget {
  const ToneBox({super.key, required this.bg, required this.fg, required this.title, this.children = const []});
  final Color bg, fg;
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.all(NasaqSpace.s3),
    decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.md)),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(title, style: context.text.labelMedium?.copyWith(color: fg)),
        if (children.isNotEmpty) const SizedBox(height: NasaqSpace.s1),
        ...children,
      ],
    ),
  );
}

/// Asks for a reason (skipping a step, sending G3 back); null when cancelled. [confirm] is the
/// button that sends it, enabled once there is text.
Future<String?> askEnvReason(
  BuildContext context, {
  required String title,
  required String label,
  required String confirm,
}) => showDialog<String>(
  context: context,
  builder: (_) => _ReasonDialog(title: title, label: label, confirm: confirm),
);

class _ReasonDialog extends StatefulWidget {
  const _ReasonDialog({required this.title, required this.label, required this.confirm});
  final String title, label, confirm;

  @override
  State<_ReasonDialog> createState() => _ReasonDialogState();
}

class _ReasonDialogState extends State<_ReasonDialog> {
  final _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final ok = _text.text.trim().isNotEmpty;
    return AlertDialog(
      title: Text(widget.title),
      content: SizedBox(
        width: 440,
        child: TextField(
          key: const ValueKey('reason-text'),
          controller: _text,
          autofocus: true,
          minLines: 2,
          maxLines: 5,
          decoration: InputDecoration(labelText: widget.label),
          onChanged: (_) => setState(() {}),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(context.s.cancel)),
        FilledButton(
          key: const ValueKey('reason-confirm'),
          onPressed: ok ? () => Navigator.pop(context, _text.text.trim()) : null,
          child: Text(widget.confirm),
        ),
      ],
    );
  }
}
