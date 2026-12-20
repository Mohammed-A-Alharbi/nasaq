import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_svg/flutter_svg.dart';

import '../../brand/nasaq_theme.dart';
import '../context.dart';

/// The NASAQ mark: the bowl in brand ink and the dot in the dot colour.
/// With [loading], the dot swings from lip to lip once a second (the brand's only spinner).
class NasaqMark extends StatefulWidget {
  const NasaqMark({super.key, this.size = 28, this.loading = false});
  final double size;
  final bool loading;

  @override
  State<NasaqMark> createState() => _NasaqMarkState();
}

class _NasaqMarkState extends State<NasaqMark> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: NasaqMotion.spinnerSwing);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(NasaqMark old) {
    super.didUpdateWidget(old);
    _sync();
  }

  void _sync() {
    if (widget.loading && !_c.isAnimating) {
      _c.repeat(reverse: true);
    } else if (!widget.loading && _c.isAnimating) {
      _c.stop();
      _c.value = 0.5;
    }
    if (!widget.loading) _c.value = 0.5;
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final u = widget.size / 100; // one unit of the 100-unit mark box
    final reduced = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    final curve = CurvedAnimation(parent: _c, curve: NasaqMotion.swing);
    return ExcludeSemantics(
      child: SizedBox.square(
        dimension: widget.size,
        child: Stack(
          children: [
            SvgPicture.asset(
              'assets/logo/nasaq-mark-bowl.svg',
              width: widget.size,
              height: widget.size,
              colorFilter: ColorFilter.mode(t.brandInk, BlendMode.srcIn),
            ),
            AnimatedBuilder(
              animation: curve,
              builder: (context, _) {
                final v = curve.value; // 0..1
                final dot = Container(
                  width: 20 * u,
                  height: 20 * u,
                  decoration: BoxDecoration(color: t.dot, shape: BoxShape.circle),
                );
                if (!widget.loading) return Positioned(left: 40 * u, top: 22.75 * u, child: dot);
                if (reduced) {
                  return Positioned(
                    left: 40 * u,
                    top: 22.75 * u,
                    child: Opacity(opacity: 0.4 + 0.6 * v, child: dot),
                  );
                }
                // Rotate ±38° about a pivot 36 units above the dot's centre.
                final a = (v * 2 - 1) * 38 * math.pi / 180;
                const r = 36.0;
                final cx = 50 + r * math.sin(a);
                final cy = -3.25 + r * math.cos(a);
                return Positioned(left: (cx - 10) * u, top: (cy - 10) * u, child: dot);
              },
            ),
          ],
        ),
      ),
    );
  }
}

/// The brand's live dot: a dot-coloured circle that beats every 1.4 s while [live].
class LiveDot extends StatefulWidget {
  const LiveDot({super.key, this.size = 8, this.color, this.live = true});
  final double size;
  final Color? color;
  final bool live;

  @override
  State<LiveDot> createState() => _LiveDotState();
}

class _LiveDotState extends State<LiveDot> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1400));

  @override
  void initState() {
    super.initState();
    if (widget.live) _c.repeat();
  }

  @override
  void didUpdateWidget(LiveDot old) {
    super.didUpdateWidget(old);
    if (widget.live && !_c.isAnimating) _c.repeat();
    if (!widget.live) _c.stop();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final color = widget.color ?? context.tokens.dot;
    return SizedBox.square(
      dimension: widget.size * 2,
      child: AnimatedBuilder(
        animation: _c,
        builder: (context, _) {
          final v = widget.live ? _c.value : 1.0;
          final ring = widget.live ? Curves.easeOut.transform(v) : 0.0;
          return Stack(
            alignment: Alignment.center,
            children: [
              if (widget.live)
                Container(
                  width: widget.size * (1 + ring),
                  height: widget.size * (1 + ring),
                  decoration: BoxDecoration(
                    color: color.withValues(alpha: 0.35 * (1 - ring)),
                    shape: BoxShape.circle,
                  ),
                ),
              Container(
                width: widget.size,
                height: widget.size,
                decoration: BoxDecoration(color: color, shape: BoxShape.circle),
              ),
            ],
          );
        },
      ),
    );
  }
}

/// Mark plus the "nasaq" / «نسق» wordmark. In Arabic the mark sits to the right of the word.
class NasaqLockup extends StatelessWidget {
  const NasaqLockup({super.key, this.size = 24});
  final double size;

  @override
  Widget build(BuildContext context) {
    final ar = context.s.isArabic;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        NasaqMark(size: size),
        SizedBox(width: size * 0.3),
        Text(
          ar ? 'نسق' : 'nasaq',
          style: context.text.titleLarge?.copyWith(fontSize: size * 0.78, height: 1, color: context.tokens.brandInk),
        ),
      ],
    );
  }
}
