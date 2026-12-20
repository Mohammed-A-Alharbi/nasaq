import 'package:flutter/material.dart';
import 'package:flutter_svg/flutter_svg.dart';

/// Icons that point somewhere and mirror in right-to-left layouts (DESIGN-GUIDE §7).
const _directional = {'chevron-right', 'arrow-right', 'arrow-up-right', 'logout'};

/// A brand icon from `assets/icons/`, tinted with the text colour beside it.
class NasaqIcon extends StatelessWidget {
  const NasaqIcon(this.name, {super.key, this.size = 20, this.color});
  final String name;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final c = color ?? IconTheme.of(context).color ?? DefaultTextStyle.of(context).style.color!;
    final icon = SvgPicture.asset(
      'assets/icons/$name.svg',
      width: size,
      height: size,
      colorFilter: ColorFilter.mode(c, BlendMode.srcIn),
    );
    final rtl = Directionality.of(context) == TextDirection.rtl;
    return _directional.contains(name) && rtl ? Transform.flip(flipX: true, child: icon) : icon;
  }
}
