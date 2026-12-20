// Nasaq theme for Flutter. Mirrors css/nasaq.tokens.css and tokens.json. Night (dark) is the default theme.
// Written for Flutter 3.27+ (CardThemeData, DialogThemeData, WidgetStateProperty).
//
// Usage:
//   MaterialApp(
//     locale: locale,                                   // Locale('ar') or Locale('en')
//     theme: NasaqTheme.light(locale),
//     darkTheme: NasaqTheme.dark(locale),
//     themeMode: ThemeMode.dark,
//   )
//   final m = Theme.of(context).extension<NasaqTokens>()!;   // sunken, borderStrong, success, ...

import 'package:flutter/material.dart';

abstract final class NasaqColors {
  // Brand
  static const pine = Color(0xFF335145); // Pine Teal
  static const tea = Color(0xFFCDDFA0); // Tea Green
  static const black = Color(0xFF0C0808); // Pitch Black
  static const white = Color(0xFFFFFFFF);
  // Pine ramp
  static const pine950 = Color(0xFF0F1915);
  static const pine900 = Color(0xFF1A2A23);
  static const pine800 = Color(0xFF263D34);
  static const pine700 = Color(0xFF335145);
  static const pine600 = Color(0xFF43695A);
  static const pine500 = Color(0xFF5A8372);
  static const pine400 = Color(0xFF7FA393);
  static const pine300 = Color(0xFFA9C2B6);
  static const pine200 = Color(0xFFCDDDD4);
  static const pine100 = Color(0xFFE4EDE8);
  static const pine50 = Color(0xFFF2F6F4);
  // Tea ramp
  static const tea900 = Color(0xFF2F381B);
  static const tea800 = Color(0xFF4A5829);
  static const tea700 = Color(0xFF677A38);
  static const tea600 = Color(0xFF859C4B);
  static const tea500 = Color(0xFF9DB65C);
  static const tea400 = Color(0xFFBBD084);
  static const tea300 = Color(0xFFCDDFA0);
  static const tea200 = Color(0xFFDDE9BE);
  static const tea100 = Color(0xFFEBF2D8);
  static const tea50 = Color(0xFFF6F9EC);
}

abstract final class NasaqRadius {
  static const double xs = 8, sm = 12, md = 16, lg = 24, xl = 32, pill = 999;
}

abstract final class NasaqSpace {
  static const double s1 = 4, s2 = 8, s3 = 12, s4 = 16, s5 = 20, s6 = 24, s8 = 32, s10 = 40, s12 = 48, s16 = 64;
}

abstract final class NasaqMotion {
  static const settle = Cubic(0.2, 0.9, 0.25, 1.12); // arrivals: small overshoot, then rest
  static const swing = Cubic(0.45, 0, 0.55, 1); // the loading dot
  static const exit = Cubic(0.4, 0, 1, 1);
  static const d1 = Duration(milliseconds: 120);
  static const d2 = Duration(milliseconds: 200);
  static const d3 = Duration(milliseconds: 340);
  static const d4 = Duration(milliseconds: 600);
  static const spinnerSwing = Duration(milliseconds: 1000);
}

abstract final class NasaqFonts {
  static const sans = 'IBMPlexSansArabic';
  static const mono = 'IBMPlexMono';

  /// Commands, paths, hashes, route names. Always left to right.
  static const code = TextStyle(fontFamily: mono, fontSize: 13, height: 1.65);
}

/// Semantic colours that Material's ColorScheme has no slot for.
@immutable
class NasaqTokens extends ThemeExtension<NasaqTokens> {
  const NasaqTokens({
    required this.bg,
    required this.surface,
    required this.raised,
    required this.sunken,
    required this.border,
    required this.borderStrong,
    required this.text,
    required this.textMuted,
    required this.textSubtle,
    required this.primarySoft,
    required this.onPrimarySoft,
    required this.brandInk,
    required this.dot,
    required this.focus,
    required this.success,
    required this.successSoft,
    required this.warning,
    required this.warningSoft,
    required this.danger,
    required this.dangerSoft,
    required this.info,
    required this.infoSoft,
  });

  final Color bg, surface, raised, sunken, border, borderStrong;
  final Color text, textMuted, textSubtle;
  final Color primarySoft, onPrimarySoft, brandInk, dot, focus;
  final Color success, successSoft, warning, warningSoft, danger, dangerSoft, info, infoSoft;

  static const dark = NasaqTokens(
    bg: Color(0xFF0C0808),
    surface: Color(0xFF151211),
    raised: Color(0xFF1E1B1A),
    sunken: Color(0xFF070505),
    border: Color(0xFF2B2726),
    borderStrong: Color(0xFF3E3A38),
    text: Color(0xFFFFFFFF),
    textMuted: Color(0xFFA8A5A1),
    textSubtle: Color(0xFF7B7774),
    primarySoft: Color(0xFF1F2F28),
    onPrimarySoft: Color(0xFFCDDFA0),
    brandInk: Color(0xFFFFFFFF),
    dot: Color(0xFFCDDFA0),
    focus: Color(0xFFCDDFA0),
    success: Color(0xFF8FD3A0),
    successSoft: Color(0xFF16291D),
    warning: Color(0xFFE8B95A),
    warningSoft: Color(0xFF33280F),
    danger: Color(0xFFF28E7C),
    dangerSoft: Color(0xFF3A1B16),
    info: Color(0xFF94B4F5),
    infoSoft: Color(0xFF172442),
  );

  static const light = NasaqTokens(
    bg: Color(0xFFFFFFFF),
    surface: Color(0xFFF6F7F2),
    raised: Color(0xFFFFFFFF),
    sunken: Color(0xFFECEEE6),
    border: Color(0xFFDFE2D6),
    borderStrong: Color(0xFFC2C7B5),
    text: Color(0xFF0C0808),
    textMuted: Color(0xFF55584F),
    textSubtle: Color(0xFF80857A),
    primarySoft: Color(0xFFE6EFCF),
    onPrimarySoft: Color(0xFF263D34),
    brandInk: Color(0xFF335145),
    dot: Color(0xFF9DB65C),
    focus: Color(0xFF5A8372),
    success: Color(0xFF2E7D4F),
    successSoft: Color(0xFFDFF0E3),
    warning: Color(0xFF96600A),
    warningSoft: Color(0xFFF6E8C8),
    danger: Color(0xFFB8402D),
    dangerSoft: Color(0xFFF8E0DA),
    info: Color(0xFF2D5FB8),
    infoSoft: Color(0xFFDFE8F8),
  );

  @override
  NasaqTokens copyWith() => this;

  @override
  NasaqTokens lerp(ThemeExtension<NasaqTokens>? other, double t) {
    if (other is! NasaqTokens) return this;
    return t < 0.5 ? this : other;
  }
}

abstract final class NasaqTheme {
  static ThemeData light([Locale? locale]) => _build(Brightness.light, NasaqTokens.light, locale);
  static ThemeData dark([Locale? locale]) => _build(Brightness.dark, NasaqTokens.dark, locale);

  static ThemeData _build(Brightness brightness, NasaqTokens m, Locale? locale) {
    final isLight = brightness == Brightness.light;
    final isArabic = locale?.languageCode == 'ar';
    // Arabic: 4% larger and more leading. Never letter-spaced.
    final k = isArabic ? 1.04 : 1.0;
    final lead = isArabic ? 0.2 : 0.0;

    final primary = isLight ? NasaqColors.pine : NasaqColors.tea;
    final onPrimary = isLight ? NasaqColors.white : NasaqColors.black;

    final scheme = ColorScheme(
      brightness: brightness,
      primary: primary,
      onPrimary: onPrimary,
      primaryContainer: m.primarySoft,
      onPrimaryContainer: m.onPrimarySoft,
      secondary: m.dot,
      onSecondary: NasaqColors.black,
      secondaryContainer: m.primarySoft,
      onSecondaryContainer: m.onPrimarySoft,
      error: m.danger,
      onError: isLight ? Colors.white : const Color(0xFF2A0F0A),
      errorContainer: m.dangerSoft,
      onErrorContainer: m.danger,
      surface: m.surface,
      onSurface: m.text,
      onSurfaceVariant: m.textMuted,
      outline: m.borderStrong,
      outlineVariant: m.border,
      surfaceContainerLowest: m.raised,
      surfaceContainerLow: m.surface,
      surfaceContainer: m.surface,
      surfaceContainerHigh: m.raised,
      surfaceContainerHighest: m.sunken,
      surfaceTint: Colors.transparent,
      shadow: Colors.black,
      scrim: isLight ? const Color(0x730C0808) : const Color(0xA8000000),
    );

    TextStyle title(double size, double height) => TextStyle(
          fontFamily: NasaqFonts.sans,
          fontWeight: FontWeight.w600,
          fontSize: size * k,
          height: height + lead,
          letterSpacing: isArabic ? 0 : -0.02 * size,
          color: m.text,
        );
    TextStyle sans(double size, FontWeight weight, double height, [Color? color]) => TextStyle(
          fontFamily: NasaqFonts.sans,
          fontWeight: weight,
          fontSize: size * k,
          height: height + lead,
          letterSpacing: 0,
          color: color ?? m.text,
        );

    final textTheme = TextTheme(
      displayLarge: title(52, 1.08), // Display
      displayMedium: title(38, 1.15), // Title 1
      displaySmall: title(28, 1.2), // Title 2
      headlineLarge: title(38, 1.15),
      headlineMedium: title(28, 1.2),
      headlineSmall: title(22, 1.25), // Title 3
      titleLarge: title(22, 1.25), // AppBar and dialog titles
      titleMedium: sans(17, FontWeight.w700, 1.3), // Heading
      titleSmall: sans(15, FontWeight.w500, 1.4),
      bodyLarge: sans(17, FontWeight.w400, 1.6),
      bodyMedium: sans(15, FontWeight.w400, 1.6), // Body
      bodySmall: sans(12, FontWeight.w400, 1.4, m.textMuted), // Caption
      labelLarge: sans(15, FontWeight.w500, 1.2), // Buttons
      labelMedium: sans(13, FontWeight.w500, 1.4), // Label
      labelSmall: sans(11, FontWeight.w500, 1.2), // Bottom-bar labels
    );

    const pill = StadiumBorder();
    OutlinedBorder rounded(double r, [BorderSide side = BorderSide.none]) =>
        RoundedRectangleBorder(borderRadius: BorderRadius.circular(r), side: side);
    final hairline = BorderSide(color: m.border, width: 1);

    const buttonPadding = EdgeInsetsDirectional.symmetric(horizontal: NasaqSpace.s5);
    const buttonSize = Size(0, 40);

    OutlineInputBorder inputBorder(Color c, [double w = 1]) => OutlineInputBorder(
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          borderSide: BorderSide(color: c, width: w),
        );

    return ThemeData(
      useMaterial3: true,
      brightness: brightness,
      colorScheme: scheme,
      scaffoldBackgroundColor: m.bg,
      canvasColor: m.bg,
      fontFamily: NasaqFonts.sans,
      textTheme: textTheme,
      splashFactory: InkSparkle.splashFactory,
      extensions: <ThemeExtension<dynamic>>[m],
      dividerTheme: DividerThemeData(color: m.border, thickness: 1, space: 1),
      iconTheme: IconThemeData(color: m.text, size: 20),
      appBarTheme: AppBarTheme(
        backgroundColor: m.bg,
        foregroundColor: m.text,
        elevation: 0,
        scrolledUnderElevation: 0,
        centerTitle: false,
        titleTextStyle: textTheme.titleLarge,
        shape: Border(bottom: hairline),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          minimumSize: buttonSize,
          padding: buttonPadding,
          shape: pill,
          textStyle: textTheme.labelLarge,
        ),
      ),
      outlinedButtonTheme: OutlinedButtonThemeData(
        style: OutlinedButton.styleFrom(
          minimumSize: buttonSize,
          padding: buttonPadding,
          shape: pill,
          backgroundColor: m.raised,
          foregroundColor: m.text,
          side: BorderSide(color: m.borderStrong),
          textStyle: textTheme.labelLarge,
        ),
      ),
      textButtonTheme: TextButtonThemeData(
        style: TextButton.styleFrom(
          minimumSize: buttonSize,
          padding: buttonPadding,
          shape: pill,
          foregroundColor: m.text,
          textStyle: textTheme.labelLarge,
        ),
      ),
      iconButtonTheme: IconButtonThemeData(
        style: IconButton.styleFrom(foregroundColor: m.text, minimumSize: const Size(40, 40)),
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: m.raised,
        isDense: true,
        contentPadding: const EdgeInsetsDirectional.symmetric(horizontal: 14, vertical: 12),
        hintStyle: textTheme.bodyMedium?.copyWith(color: m.textSubtle),
        labelStyle: textTheme.labelMedium,
        helperStyle: textTheme.bodySmall,
        errorStyle: textTheme.bodySmall?.copyWith(color: m.danger),
        border: inputBorder(m.borderStrong),
        enabledBorder: inputBorder(m.borderStrong),
        focusedBorder: inputBorder(m.focus, 2),
        errorBorder: inputBorder(m.danger),
        focusedErrorBorder: inputBorder(m.danger, 2),
      ),
      cardTheme: CardThemeData(
        color: m.surface,
        elevation: 0,
        margin: EdgeInsets.zero,
        shape: rounded(NasaqRadius.lg, hairline),
      ),
      chipTheme: ChipThemeData(
        backgroundColor: m.surface,
        selectedColor: m.primarySoft,
        side: hairline,
        shape: pill,
        labelStyle: textTheme.labelMedium,
        showCheckmark: false,
      ),
      listTileTheme: ListTileThemeData(
        iconColor: m.textMuted,
        titleTextStyle: textTheme.titleSmall,
        subtitleTextStyle: textTheme.bodySmall,
        shape: rounded(NasaqRadius.sm),
        selectedTileColor: m.primarySoft,
        selectedColor: m.onPrimarySoft,
      ),
      navigationBarTheme: NavigationBarThemeData(
        height: 72,
        elevation: 0,
        backgroundColor: m.surface,
        indicatorColor: m.primarySoft,
        indicatorShape: pill,
        labelBehavior: NavigationDestinationLabelBehavior.alwaysShow,
        iconTheme: WidgetStateProperty.resolveWith(
          (s) => IconThemeData(size: 20, color: s.contains(WidgetState.selected) ? m.onPrimarySoft : m.textMuted),
        ),
        labelTextStyle: WidgetStateProperty.resolveWith(
          (s) => textTheme.labelSmall?.copyWith(color: s.contains(WidgetState.selected) ? m.text : m.textMuted),
        ),
      ),
      navigationRailTheme: NavigationRailThemeData(
        backgroundColor: m.surface,
        elevation: 0,
        minWidth: 72,
        indicatorColor: m.primarySoft,
        indicatorShape: pill,
        labelType: NavigationRailLabelType.all,
        selectedIconTheme: IconThemeData(size: 20, color: m.onPrimarySoft),
        unselectedIconTheme: IconThemeData(size: 20, color: m.textMuted),
        selectedLabelTextStyle: textTheme.labelSmall,
        unselectedLabelTextStyle: textTheme.labelSmall?.copyWith(color: m.textMuted),
      ),
      navigationDrawerTheme: NavigationDrawerThemeData(
        backgroundColor: m.surface,
        elevation: 0,
        indicatorColor: m.primarySoft,
        indicatorShape: rounded(NasaqRadius.sm),
      ),
      dialogTheme: DialogThemeData(
        backgroundColor: m.raised,
        elevation: 0,
        shape: rounded(NasaqRadius.xl, hairline),
        titleTextStyle: textTheme.displaySmall,
        contentTextStyle: textTheme.bodyMedium?.copyWith(color: m.textMuted),
      ),
      bottomSheetTheme: BottomSheetThemeData(
        backgroundColor: m.raised,
        elevation: 0,
        shape: const RoundedRectangleBorder(
          borderRadius: BorderRadius.vertical(top: Radius.circular(NasaqRadius.xl)),
        ),
      ),
      popupMenuTheme: PopupMenuThemeData(
        color: m.raised,
        elevation: 6,
        shape: rounded(NasaqRadius.md, hairline),
        textStyle: textTheme.bodyMedium,
      ),
      snackBarTheme: SnackBarThemeData(
        behavior: SnackBarBehavior.floating,
        backgroundColor: m.raised,
        contentTextStyle: textTheme.bodyMedium,
        actionTextColor: primary,
        elevation: 8,
        shape: rounded(NasaqRadius.lg, hairline),
      ),
      tooltipTheme: TooltipThemeData(
        decoration: BoxDecoration(color: m.text, borderRadius: BorderRadius.circular(NasaqRadius.xs)),
        textStyle: textTheme.bodySmall?.copyWith(color: m.bg, fontWeight: FontWeight.w500),
      ),
      progressIndicatorTheme: ProgressIndicatorThemeData(
        color: primary,
        linearTrackColor: m.sunken,
      ),
      switchTheme: SwitchThemeData(
        trackOutlineColor: const WidgetStatePropertyAll(Colors.transparent),
        trackColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? primary : m.borderStrong,
        ),
        thumbColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? onPrimary : m.raised,
        ),
      ),
      checkboxTheme: CheckboxThemeData(
        shape: rounded(NasaqRadius.xs),
        side: BorderSide(color: m.borderStrong, width: 1.5),
      ),
      segmentedButtonTheme: SegmentedButtonThemeData(
        style: SegmentedButton.styleFrom(
          backgroundColor: m.sunken,
          selectedBackgroundColor: m.raised,
          foregroundColor: m.textMuted,
          selectedForegroundColor: m.text,
          side: BorderSide.none,
          shape: pill,
          textStyle: textTheme.labelMedium,
        ),
      ),
    );
  }
}
