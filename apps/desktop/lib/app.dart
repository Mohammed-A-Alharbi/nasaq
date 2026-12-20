import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'brand/nasaq_theme.dart';
import 'state/settings.dart';
import 'ui/projects/projects_screen.dart';

/// Gives every screen the app settings.
class SettingsScope extends InheritedNotifier<AppSettings> {
  const SettingsScope({super.key, required AppSettings settings, required super.child}) : super(notifier: settings);

  static AppSettings of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<SettingsScope>()!.notifier!;
}

/// The NASAQ desktop app: Night by default, Arabic and English.
class NasaqApp extends StatelessWidget {
  const NasaqApp({super.key, required this.settings, this.home});
  final AppSettings settings;

  /// Overrides the first screen (tests).
  final Widget? home;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: settings,
      builder: (context, _) {
        final locale = Locale(settings.language.name);
        return SettingsScope(
          settings: settings,
          child: MaterialApp(
            title: 'NASAQ',
            debugShowCheckedModeBanner: false,
            locale: locale,
            supportedLocales: const [Locale('ar'), Locale('en')],
            localizationsDelegates: GlobalMaterialLocalizations.delegates,
            theme: NasaqTheme.light(locale),
            darkTheme: NasaqTheme.dark(locale),
            themeMode: switch (settings.theme) {
              ThemeChoice.night => ThemeMode.dark,
              ThemeChoice.day => ThemeMode.light,
              ThemeChoice.system => ThemeMode.system,
            },
            home: home ?? const ProjectsScreen(),
          ),
        );
      },
    );
  }
}
