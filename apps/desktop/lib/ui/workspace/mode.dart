import 'package:flutter/material.dart';

import '../../state/workspace_session.dart';
import '../context.dart';

/// The colour a permission mode is shown in: bypass in danger, the rest muted.
Color modeColor(BuildContext context, String mode) => switch (mode) {
  'bypass' => context.tokens.danger,
  'auto' => context.tokens.warning,
  _ => context.tokens.onPrimarySoft,
};

/// Switches mode; bypass asks for confirmation first.
Future<void> chooseMode(BuildContext context, WorkspaceSession session, String mode) async {
  if (mode == session.mode) return;
  if (mode == 'bypass') {
    final s = context.s;
    final t = context.tokens;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.bypassConfirmTitle),
        content: SizedBox(width: 460, child: Text(s.bypassConfirmBody)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: t.danger, foregroundColor: t.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.switchToBypass),
          ),
        ],
      ),
    );
    if (ok != true) return;
  }
  await session.setMode(mode);
}
