import 'package:flutter/material.dart';

import '../brand/nasaq_theme.dart';
import '../l10n/strings.dart';

/// Short access to the brand tokens, text styles and strings.
extension NasaqContext on BuildContext {
  NasaqTokens get tokens => Theme.of(this).extension<NasaqTokens>()!;
  ColorScheme get colors => Theme.of(this).colorScheme;
  TextTheme get text => Theme.of(this).textTheme;
  S get s => S.of(this);
  bool get rtl => Directionality.of(this) == TextDirection.rtl;

  /// Mono text for anything pasteable, in the given colour (default: text).
  TextStyle mono({Color? color, double? size, FontWeight? weight}) =>
      NasaqFonts.code.copyWith(color: color ?? tokens.text, fontSize: size, fontWeight: weight);
}

/// Mono text that stays left to right inside Arabic.
class MonoText extends StatelessWidget {
  const MonoText(this.data, {super.key, this.color, this.size, this.maxLines, this.weight});
  final String data;
  final Color? color;
  final double? size;
  final int? maxLines;
  final FontWeight? weight;

  @override
  Widget build(BuildContext context) => Directionality(
    textDirection: TextDirection.ltr,
    child: Text(
      data,
      style: context.mono(color: color, size: size, weight: weight),
      maxLines: maxLines,
      overflow: maxLines == null ? null : TextOverflow.ellipsis,
      softWrap: maxLines != 1,
    ),
  );
}

/// "2.4k" for 2400 tokens.
String compactCount(int n) {
  if (n < 1000) return '$n';
  if (n < 10000) return '${(n / 1000).toStringAsFixed(1)}k';
  if (n < 1000000) return '${(n / 1000).round()}k';
  return '${(n / 1000000).toStringAsFixed(1)}M';
}
