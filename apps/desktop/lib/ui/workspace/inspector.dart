import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';

/// The right-hand panel: a header with a close button over [child].
class InspectorPanel extends StatelessWidget {
  const InspectorPanel({super.key, required this.onClose, this.width = 380, required this.child});
  final VoidCallback onClose;
  final double width;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    return Container(
      width: width,
      decoration: BoxDecoration(
        color: t.surface,
        border: BorderDirectional(start: BorderSide(color: t.border)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 48,
            padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s4, end: NasaqSpace.s1),
            decoration: BoxDecoration(
              border: Border(bottom: BorderSide(color: t.border)),
            ),
            child: Row(
              children: [
                Expanded(child: Text(s.inspector, style: context.text.labelMedium)),
                IconButton(
                  tooltip: s.closeInspector,
                  onPressed: onClose,
                  icon: NasaqIcon('close', size: 16, color: t.textMuted),
                ),
              ],
            ),
          ),
          Expanded(child: child),
        ],
      ),
    );
  }
}

/// A centred hint for an empty inspector.
class InspectorHint extends StatelessWidget {
  const InspectorHint(this.text, {super.key});
  final String text;

  @override
  Widget build(BuildContext context) => Center(
    child: Padding(
      padding: const EdgeInsets.all(NasaqSpace.s6),
      child: Text(text, textAlign: TextAlign.center, style: context.text.bodySmall),
    ),
  );
}

/// The selected tool step: tool, subject, status and output.
class Inspector extends StatelessWidget {
  const Inspector({super.key, required this.session, required this.onClose, this.width = 380});
  final WorkspaceSession session;
  final VoidCallback onClose;
  final double width;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final tool = session.selectedTool;
    return InspectorPanel(
      onClose: onClose,
      width: width,
      child: tool == null
          ? InspectorHint(s.selectStep)
          : ListView(
              padding: const EdgeInsets.all(NasaqSpace.s4),
              children: [
                Row(
                  children: [
                    NasaqIcon(
                      tool.running ? 'clock' : (tool.ok! ? 'success' : 'error'),
                      size: 16,
                      color: tool.running ? t.textMuted : (tool.ok! ? t.success : t.danger),
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Text(
                      tool.running ? s.running : (tool.ok! ? s.succeeded : s.outcomeFailed),
                      style: context.text.labelMedium,
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    MonoText(tool.tool, color: t.textMuted, size: 12),
                  ],
                ),
                const SizedBox(height: NasaqSpace.s3),
                if (tool.subject.isNotEmpty)
                  Directionality(
                    textDirection: TextDirection.ltr,
                    child: SelectableText(tool.subject, style: context.mono()),
                  ),
                const SizedBox(height: NasaqSpace.s4),
                Row(
                  children: [
                    Expanded(child: Text(s.output, style: context.text.labelMedium)),
                    if (tool.output.isNotEmpty)
                      IconButton(
                        tooltip: s.copyOutput,
                        onPressed: () => Clipboard.setData(ClipboardData(text: tool.output)),
                        icon: NasaqIcon('copy', size: 16, color: t.textMuted),
                      ),
                  ],
                ),
                const SizedBox(height: NasaqSpace.s2),
                TerminalOutput(tool.output.isEmpty ? s.noOutput : tool.output),
              ],
            ),
    );
  }
}

/// Tool output: Pitch Black in both themes (DESIGN-GUIDE §3.4), Mono, left to right.
class TerminalOutput extends StatelessWidget {
  const TerminalOutput(this.text, {super.key});
  final String text;

  @override
  Widget build(BuildContext context) => Directionality(
    textDirection: TextDirection.ltr,
    child: Container(
      padding: const EdgeInsets.all(NasaqSpace.s3),
      decoration: BoxDecoration(
        color: NasaqColors.black,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: context.tokens.border),
      ),
      child: SelectableText(text, style: NasaqFonts.code.copyWith(color: NasaqColors.white, fontSize: 12)),
    ),
  );
}
