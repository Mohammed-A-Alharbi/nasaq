import 'package:flutter/material.dart';

import '../../app.dart';
import '../../brand/nasaq_theme.dart';
import '../../engine/engine_process.dart';
import '../../state/settings.dart';
import '../context.dart';
import 'markdown.dart';
import 'nasaq_icon.dart';

/// A labelled settings section.
class PrefSection extends StatelessWidget {
  const PrefSection({super.key, required this.title, this.lead, required this.child});
  final String title;
  final String? lead;
  final Widget child;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: NasaqSpace.s8),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(title, style: context.text.titleMedium),
        if (lead != null)
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s1),
            child: InlineCodeText(lead!, style: context.text.bodySmall),
          ),
        const SizedBox(height: NasaqSpace.s3),
        child,
      ],
    ),
  );
}

/// Night / Day / System.
class ThemePicker extends StatelessWidget {
  const ThemePicker({super.key});

  @override
  Widget build(BuildContext context) {
    final settings = SettingsScope.of(context);
    final s = context.s;
    return SegmentedButton<ThemeChoice>(
      showSelectedIcon: false,
      segments: [
        ButtonSegment(value: ThemeChoice.night, label: Text(s.night), icon: const NasaqIcon('moon', size: 16)),
        ButtonSegment(value: ThemeChoice.day, label: Text(s.day), icon: const NasaqIcon('sun', size: 16)),
        ButtonSegment(value: ThemeChoice.system, label: Text(s.system)),
      ],
      selected: {settings.theme},
      onSelectionChanged: (v) => settings.theme = v.first,
    );
  }
}

/// English / العربية.
class LanguagePicker extends StatelessWidget {
  const LanguagePicker({super.key});

  @override
  Widget build(BuildContext context) {
    final settings = SettingsScope.of(context);
    return SegmentedButton<Language>(
      showSelectedIcon: false,
      segments: const [
        ButtonSegment(value: Language.en, label: Text('English')),
        ButtonSegment(value: Language.ar, label: Text('العربية')),
      ],
      selected: {settings.language},
      onSelectionChanged: (v) => settings.language = v.first,
    );
  }
}

/// The engine path field, saved on submit.
class EnginePathField extends StatefulWidget {
  const EnginePathField({super.key, this.onSaved});
  final VoidCallback? onSaved;

  @override
  State<EnginePathField> createState() => _EnginePathFieldState();
}

class _EnginePathFieldState extends State<EnginePathField> {
  TextEditingController? _c;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _c ??= TextEditingController(text: SettingsScope.of(context).enginePath);
  }

  @override
  void dispose() {
    _c?.dispose();
    super.dispose();
  }

  void _save() {
    SettingsScope.of(context).enginePath = _c!.text;
    widget.onSaved?.call();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final settings = SettingsScope.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Directionality(
                textDirection: TextDirection.ltr,
                child: TextField(
                  controller: _c,
                  style: context.mono(),
                  decoration: InputDecoration(hintText: s.enginePathHint),
                  onSubmitted: (_) => _save(),
                ),
              ),
            ),
            const SizedBox(width: NasaqSpace.s2),
            OutlinedButton(onPressed: _save, child: Text(s.saveEnginePath)),
          ],
        ),
        const SizedBox(height: NasaqSpace.s2),
        Builder(
          builder: (context) {
            final (exe, source) = locateEngine(settings.enginePath);
            return Row(
              children: [
                Flexible(child: MonoText(exe, color: context.tokens.textMuted, size: 12, maxLines: 1)),
                const SizedBox(width: NasaqSpace.s2),
                Text(s.engineSource(source.name), style: context.text.bodySmall),
              ],
            );
          },
        ),
      ],
    );
  }
}

/// Theme, language and engine path, for the projects screen.
Future<void> showAppSettings(BuildContext context) => showDialog<void>(
  context: context,
  builder: (context) {
    final s = context.s;
    return AlertDialog(
      title: Text(s.appSettings),
      content: SizedBox(
        width: 520,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            PrefSection(title: s.theme, child: const ThemePicker()),
            PrefSection(title: s.language, child: const LanguagePicker()),
            PrefSection(title: s.enginePath, lead: s.engineHelp, child: const EnginePathField()),
          ],
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(s.done))],
    );
  },
);
