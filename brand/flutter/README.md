# NASAQ in Flutter

`nasaq_theme.dart` has not been compiled here. It targets Flutter 3.27 or newer; run `flutter analyze` after adding it and adjust any theme-class names if your SDK is older.

## 1. Fonts

IBM Plex Sans Arabic and IBM Plex Mono are open source (SIL OFL). Download the TTF files from Google Fonts or the IBM Plex GitHub releases, put them in `assets/fonts/`, and declare them under the family names the theme expects:

```yaml
dependencies:
  flutter_svg: ^2.0.0
  flutter_localizations:
    sdk: flutter

flutter:
  uses-material-design: true
  assets:
    - assets/icons/
    - assets/logo/
  fonts:
    - family: IBMPlexSansArabic
      fonts:
        - asset: assets/fonts/IBMPlexSansArabic-Regular.ttf
          weight: 400
        - asset: assets/fonts/IBMPlexSansArabic-Medium.ttf
          weight: 500
        - asset: assets/fonts/IBMPlexSansArabic-SemiBold.ttf
          weight: 600
        - asset: assets/fonts/IBMPlexSansArabic-Bold.ttf
          weight: 700
    - family: IBMPlexMono
      fonts:
        - asset: assets/fonts/IBMPlexMono-Regular.ttf
          weight: 400
        - asset: assets/fonts/IBMPlexMono-Medium.ttf
          weight: 500
```

The `fonts/` folder in this package holds WOFF2 files for the web only; Flutter needs the TTFs.

## 2. App

```dart
MaterialApp(
  locale: locale,                                    // Locale('ar') first
  supportedLocales: const [Locale('ar'), Locale('en')],
  localizationsDelegates: GlobalMaterialLocalizations.delegates,
  theme: NasaqTheme.light(locale),
  darkTheme: NasaqTheme.dark(locale),
  themeMode: ThemeMode.dark,                         // Night is the default
);
```

Use `EdgeInsetsDirectional`, `AlignmentDirectional` and `PositionedDirectional` everywhere. Wrap code, diffs and terminal output in `Directionality(textDirection: TextDirection.ltr)` and style them with `NasaqFonts.code`.

## 3. Icons, mark and spinner

```dart
Widget nasaqIcon(BuildContext context, String name, {double size = 20, Color? color, bool directional = false}) {
  final icon = SvgPicture.asset(
    'assets/icons/$name.svg',
    width: size,
    height: size,
    colorFilter: ColorFilter.mode(color ?? IconTheme.of(context).color!, BlendMode.srcIn),
  );
  final rtl = Directionality.of(context) == TextDirection.rtl;
  return directional && rtl ? Transform.flip(flipX: true, child: icon) : icon;
}
```

Pass `directional: true` for `chevron-right`, `arrow-right`, `arrow-up-right` and `logout`.

The mark is two layers so the dot can take its own colour and move: `assets/logo/nasaq-mark-bowl.svg` tinted with `tokens.brandInk`, and a circle tinted with `tokens.dot`. In a 100-unit box the dot is centred at (50, 32.75) with radius 10. For the spinner, rotate the dot between +38° and −38° about a pivot 36 units above its centre, using `NasaqMotion.swing` over `NasaqMotion.spinnerSwing`, repeating in reverse.

## 4. Launcher icons (`flutter_launcher_icons`)

```yaml
dev_dependencies:
  flutter_launcher_icons: ^0.14.0

flutter_launcher_icons:
  image_path: assets/app-icons/ios/AppIcon-1024.png
  ios: true
  remove_alpha_ios: true
  android: true
  adaptive_icon_background: "#335145"
  adaptive_icon_foreground: assets/app-icons/android/ic_launcher_foreground.png
  adaptive_icon_monochrome: assets/app-icons/android/ic_launcher_monochrome.png
  windows:
    generate: true
    image_path: assets/app-icons/windows/icon_256.png
    icon_size: 256
  macos:
    generate: true
    image_path: assets/app-icons/macos/icon_1024.png
  web:
    generate: true
    image_path: assets/app-icons/web/icon-512.png
    background_color: "#0C0808"
    theme_color: "#335145"
```

Then run `dart run flutter_launcher_icons`. For the Windows desktop build you can also drop `assets/app-icons/windows/nasaq.ico` straight into `windows/runner/resources/app_icon.ico`.
