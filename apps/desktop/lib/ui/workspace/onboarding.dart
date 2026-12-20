import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import 'provider_forms.dart';

/// Shown while `ready.connected` is false: paste a key, then pick a model.
class Onboarding extends StatelessWidget {
  const Onboarding({super.key, required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final pickModel = session.choosingModel;
    final s = context.s;
    final t = context.tokens;
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(NasaqSpace.s8),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 620),
          child: Container(
            padding: const EdgeInsets.all(NasaqSpace.s8),
            decoration: BoxDecoration(
              color: t.surface,
              borderRadius: BorderRadius.circular(NasaqRadius.xl),
              border: Border.all(color: t.border),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                const NasaqMark(size: 48),
                const SizedBox(height: NasaqSpace.s5),
                Text(pickModel ? s.pickModelTitle : s.onboardTitle, style: context.text.displaySmall),
                const SizedBox(height: NasaqSpace.s2),
                Text(
                  pickModel ? s.pickModelLead : s.onboardLead,
                  style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                ),
                const SizedBox(height: NasaqSpace.s6),
                if (!pickModel)
                  AddProviderForm(add: session.addProvider, onAdded: () => session.choosingModel = true)
                else ...[
                  ModelPicker(session: session, onPicked: session.finishOnboarding),
                  const SizedBox(height: NasaqSpace.s4),
                  TextButton(onPressed: session.finishOnboarding, child: Text(s.keepDefaultModel)),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
