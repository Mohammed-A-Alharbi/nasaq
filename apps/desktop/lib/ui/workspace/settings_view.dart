import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/app_prefs.dart';
import '../widgets/nasaq_icon.dart';
import 'mode.dart';
import 'page.dart';
import 'provider_forms.dart';

/// Providers, model, permission mode, theme, language and engine.
class SettingsView extends StatelessWidget {
  const SettingsView({super.key, required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Align(
      alignment: AlignmentDirectional.topStart,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 820),
        child: WorkspacePage(
          title: s.settings,
          children: [
            PrefSection(
              title: s.providers,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (session.providers.isEmpty)
                    Padding(
                      padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
                      child: Text(s.noProviders, style: context.text.bodySmall),
                    ),
                  for (final p in session.providers)
                    Padding(
                      padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                      child: Card(
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
                          child: Row(
                            children: [
                              NasaqIcon('key', size: 18, color: t.textMuted),
                              const SizedBox(width: NasaqSpace.s3),
                              MonoText(p.name, weight: FontWeight.w500),
                              const SizedBox(width: NasaqSpace.s2),
                              Text(p.kind, style: context.text.bodySmall),
                              if (p.isDefault) ...[
                                const SizedBox(width: NasaqSpace.s2),
                                Container(
                                  padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
                                  decoration: BoxDecoration(
                                    color: t.primarySoft,
                                    borderRadius: BorderRadius.circular(NasaqRadius.xs),
                                  ),
                                  child: Text(
                                    s.defaultBadge,
                                    style: context.text.labelMedium?.copyWith(color: t.onPrimarySoft, fontSize: 12),
                                  ),
                                ),
                              ],
                              const Spacer(),
                              if (p.defaultModel != null) MonoText(p.defaultModel!, color: t.textMuted, size: 12),
                            ],
                          ),
                        ),
                      ),
                    ),
                  const SizedBox(height: NasaqSpace.s3),
                  AddProviderForm(session: session, primary: false),
                ],
              ),
            ),
            PrefSection(
              title: s.model,
              child: ModelPicker(session: session),
            ),
            PrefSection(
              title: s.permissionMode,
              lead: s.permissionLead,
              child: Column(
                children: [
                  for (final m in session.modes)
                    Padding(
                      padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                      child: _ModeOption(mode: m, session: session),
                    ),
                ],
              ),
            ),
            PrefSection(
              title: s.theme,
              child: const Align(alignment: AlignmentDirectional.centerStart, child: ThemePicker()),
            ),
            PrefSection(
              title: s.language,
              child: const Align(alignment: AlignmentDirectional.centerStart, child: LanguagePicker()),
            ),
            PrefSection(
              title: s.engine,
              lead: s.engineHelp,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (session.ready != null)
                    Padding(
                      padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
                      child: Row(
                        children: [
                          MonoText(s.engineVersion(session.ready!.version), color: t.textMuted, size: 12),
                          const SizedBox(width: NasaqSpace.s3),
                          Flexible(child: MonoText(session.ready!.cwd, color: t.textSubtle, size: 12, maxLines: 1)),
                        ],
                      ),
                    ),
                  const EnginePathField(),
                  const SizedBox(height: NasaqSpace.s3),
                  Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: OutlinedButton.icon(
                      onPressed: session.start,
                      icon: const NasaqIcon('runs', size: 16),
                      label: Text(s.restartEngine),
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _ModeOption extends StatelessWidget {
  const _ModeOption({required this.mode, required this.session});
  final String mode;
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final selected = session.mode == mode;
    final danger = mode == 'bypass';
    final accent = danger ? t.danger : t.onPrimarySoft;
    return Material(
      color: selected ? (danger ? t.dangerSoft : t.primarySoft) : t.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        side: BorderSide(color: selected ? accent : (danger ? t.danger.withValues(alpha: 0.4) : t.border)),
      ),
      child: InkWell(
        customBorder: RoundedRectangleBorder(borderRadius: BorderRadius.circular(NasaqRadius.md)),
        onTap: () => chooseMode(context, session, mode),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
          child: Row(
            children: [
              Container(
                width: 18,
                height: 18,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  border: Border.all(color: selected ? accent : t.borderStrong, width: selected ? 5 : 1.5),
                ),
              ),
              const SizedBox(width: NasaqSpace.s3),
              SizedBox(
                width: 64,
                child: MonoText(mode, color: danger ? t.danger : t.text, weight: FontWeight.w500),
              ),
              Expanded(
                child: Text(
                  context.s.modeExplain(mode),
                  style: context.text.bodyMedium?.copyWith(color: danger ? t.danger : t.textMuted),
                ),
              ),
              if (danger) NasaqIcon('warning', size: 18, color: t.danger),
            ],
          ),
        ),
      ),
    );
  }
}
