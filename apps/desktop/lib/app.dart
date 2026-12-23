import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'brand/nasaq_theme.dart';
import 'state/settings.dart';
import 'state/sounds.dart';
import 'ui/projects/projects_screen.dart';

/// Gives every screen the app settings.
class SettingsScope extends InheritedNotifier<AppSettings> {
  const SettingsScope({super.key, required AppSettings settings, required super.child}) : super(notifier: settings);

  static AppSettings of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<SettingsScope>()!.notifier!;
}

/// Gives every screen the app's interaction sounds, shared by all its engines.
class SoundsScope extends InheritedWidget {
  const SoundsScope({super.key, required this.sounds, required super.child});
  final Sounds sounds;

  /// The app's sounds; null outside the app (some tests), where each session keeps its own.
  static Sounds? maybeOf(BuildContext context) => context.getInheritedWidgetOfExactType<SoundsScope>()?.sounds;

  @override
  bool updateShouldNotify(SoundsScope oldWidget) => sounds != oldWidget.sounds;
}

/// The NASAQ desktop app: Night by default, Arabic and English.
class NasaqApp extends StatelessWidget {
  const NasaqApp({super.key, required this.settings, this.home, this.sounds});
  final AppSettings settings;

  /// The interaction sounds every engine of the app plays (one `app_open`, one 300 ms rule).
  final Sounds? sounds;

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
            builder: sounds == null ? null : (context, child) => SoundsScope(sounds: sounds!, child: child!),
          ),
        );
      },
    );
  }
}
