import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/app_prefs.dart';
import '../widgets/markdown.dart';
import '../widgets/nasaq_icon.dart';

/// The engine couldn't start or exited: what happened, its stderr tail, and Restart engine.
class EngineDown extends StatelessWidget {
  const EngineDown({super.key, required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final exit = session.exit;
    final notFound = exit?.startError != null;
    final tail = exit?.stderrTail ?? const [];
    return Align(
      alignment: AlignmentDirectional.topCenter,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 760),
        child: ListView(
          padding: const EdgeInsets.all(NasaqSpace.s8),
          children: [
            Container(
              padding: const EdgeInsets.all(NasaqSpace.s6),
              decoration: BoxDecoration(
                color: t.surface,
                borderRadius: BorderRadius.circular(NasaqRadius.lg),
                border: Border.all(color: t.danger.withValues(alpha: 0.5)),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      NasaqIcon('error', color: t.danger, size: 24),
                      const SizedBox(width: NasaqSpace.s3),
                      Text(notFound ? s.engineNotFound : s.engineStopped, style: context.text.headlineSmall),
                    ],
                  ),
                  const SizedBox(height: NasaqSpace.s3),
                  if (notFound) MonoText(exit!.startError!, color: t.danger, size: 12),
                  if (!notFound && exit?.code != null)
                    Text(s.engineExitCode(exit!.code!), style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
                  if (tail.isNotEmpty) ...[
                    const SizedBox(height: NasaqSpace.s4),
                    Text(s.stderrTail, style: context.text.labelMedium),
                    const SizedBox(height: NasaqSpace.s2),
                    CodeBlock(tail.join('\n'), maxHeight: 280),
                  ],
                  const SizedBox(height: NasaqSpace.s5),
                  FilledButton.icon(
                    onPressed: session.start,
                    icon: NasaqIcon('runs', size: 16, color: context.colors.onPrimary),
                    label: Text(s.restartEngine),
                  ),
                ],
              ),
            ),
            const SizedBox(height: NasaqSpace.s6),
            PrefSection(title: s.enginePath, lead: s.engineHelp, child: const EnginePathField()),
          ],
        ),
      ),
    );
  }
}
