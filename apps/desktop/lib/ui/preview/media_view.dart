import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:pdfrx/pdfrx.dart';

import '../../brand/nasaq_theme.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';

/// A small floating bar of view controls (zoom, page) over a preview.
class PreviewControls extends StatelessWidget {
  const PreviewControls({super.key, required this.children});
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s1, vertical: 2),
      decoration: BoxDecoration(
        color: t.raised,
        borderRadius: BorderRadius.circular(NasaqRadius.pill),
        border: Border.all(color: t.border),
      ),
      child: Row(mainAxisSize: MainAxisSize.min, children: children),
    );
  }
}

/// An icon button for [PreviewControls].
class ControlButton extends StatelessWidget {
  const ControlButton({super.key, required this.icon, required this.tooltip, this.onPressed, this.flip = false});
  final String icon, tooltip;
  final VoidCallback? onPressed;

  /// Draws the icon upside down (a chevron pointing up).
  final bool flip;

  @override
  Widget build(BuildContext context) => IconButton(
    tooltip: tooltip,
    visualDensity: VisualDensity.compact,
    onPressed: onPressed,
    icon: Transform.flip(
      flipY: flip,
      child: NasaqIcon(icon, size: 16, color: onPressed == null ? context.tokens.textSubtle : context.tokens.text),
    ),
  );
}

/// An image, fitted to the view; scroll or the buttons zoom, drag pans. SVG is drawn as vectors.
class ImagePreview extends StatefulWidget {
  const ImagePreview({super.key, required this.bytes, this.svg = false, this.onSvgFailed});
  final Uint8List bytes;
  final bool svg;

  /// Builds what shows when an SVG can't be drawn (its text).
  final WidgetBuilder? onSvgFailed;

  @override
  State<ImagePreview> createState() => _ImagePreviewState();
}

class _ImagePreviewState extends State<ImagePreview> {
  final _tc = TransformationController();
  double _zoom = 1;

  @override
  void initState() {
    super.initState();
    _tc.addListener(() {
      final z = _tc.value.getMaxScaleOnAxis();
      if (z != _zoom) setState(() => _zoom = z);
    });
  }

  @override
  void dispose() {
    _tc.dispose();
    super.dispose();
  }

  void _zoomBy(double f, Size view) {
    final z = (_zoom * f).clamp(0.1, 16.0);
    final c = view.center(Offset.zero);
    final s = z / _zoom;
    _tc.value = Matrix4.identity()
      ..translateByDouble(c.dx, c.dy, 0, 1)
      ..scaleByDouble(s, s, 1, 1)
      ..translateByDouble(-c.dx, -c.dy, 0, 1)
      ..multiply(_tc.value);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final image = widget.svg
        ? SvgPicture.memory(
            widget.bytes,
            fit: BoxFit.contain,
            errorBuilder: (context, _, _) => widget.onSvgFailed?.call(context) ?? const SizedBox.shrink(),
          )
        : Image.memory(
            widget.bytes,
            fit: BoxFit.contain,
            filterQuality: FilterQuality.medium,
            errorBuilder: (context, _, _) => Center(
              child: Text(s.imageUnreadable, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
            ),
          );
    return LayoutBuilder(
      builder: (context, box) => Stack(
        children: [
          Positioned.fill(
            child: ColoredBox(
              color: t.sunken,
              child: InteractiveViewer(
                transformationController: _tc,
                minScale: 0.1,
                maxScale: 16,
                boundaryMargin: const EdgeInsets.all(double.infinity),
                child: Padding(
                  padding: const EdgeInsets.all(NasaqSpace.s6),
                  child: Center(child: image),
                ),
              ),
            ),
          ),
          PositionedDirectional(
            end: NasaqSpace.s4,
            bottom: NasaqSpace.s4,
            child: PreviewControls(
              children: [
                ControlButton(icon: 'minus', tooltip: s.zoomOut, onPressed: () => _zoomBy(1 / 1.25, box.biggest)),
                SizedBox(
                  width: 52,
                  child: Text(
                    '${(_zoom * 100).round()}%',
                    textAlign: TextAlign.center,
                    style: context.mono(color: t.textMuted, size: 12),
                  ),
                ),
                ControlButton(icon: 'plus', tooltip: s.zoomIn, onPressed: () => _zoomBy(1.25, box.biggest)),
                ControlButton(icon: 'eye', tooltip: s.fitToView, onPressed: () => _tc.value = Matrix4.identity()),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// Builds the PDF viewer for some bytes; tests replace it, since PDFium is native.
typedef PdfViewerBuilder = Widget Function(BuildContext context, Uint8List bytes, String name);

/// A PDF's pages rendered by PDFium (pdfrx): scroll through them, zoom, and see the page number.
class PdfPreview extends StatefulWidget {
  const PdfPreview({super.key, required this.bytes, required this.name});
  final Uint8List bytes;
  final String name;

  @override
  State<PdfPreview> createState() => _PdfPreviewState();
}

class _PdfPreviewState extends State<PdfPreview> {
  final _c = PdfViewerController();
  int? _page;
  int _pages = 0;
  double _zoom = 1;
  bool _listening = false;

  @override
  void dispose() {
    if (_listening) _c.removeListener(_sync);
    super.dispose();
  }

  void _sync() {
    if (!mounted || !_c.isReady) return;
    setState(() {
      _pages = _c.pageCount;
      _page = _c.pageNumber;
      _zoom = _c.currentZoom;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final ready = _pages > 0;
    return Stack(
      children: [
        Positioned.fill(
          child: PdfViewer.data(
            widget.bytes,
            sourceName: widget.name,
            controller: _c,
            params: PdfViewerParams(
              backgroundColor: t.sunken,
              onViewerReady: (_, _) {
                if (!_listening) _c.addListener(_sync);
                _listening = true;
                _sync();
              },
              onPageChanged: (_) => _sync(),
              errorBannerBuilder: (context, error, _, _) => Center(
                child: Padding(
                  padding: const EdgeInsets.all(NasaqSpace.s6),
                  child: Text(
                    s.pdfUnreadable('$error'),
                    textAlign: TextAlign.center,
                    style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                  ),
                ),
              ),
            ),
          ),
        ),
        if (ready)
          PositionedDirectional(
            end: NasaqSpace.s4,
            bottom: NasaqSpace.s4,
            child: PreviewControls(
              children: [
                ControlButton(
                  icon: 'chevron-down',
                  flip: true,
                  tooltip: s.previousPage,
                  onPressed: (_page ?? 1) > 1 ? () => _c.goToPage(pageNumber: (_page ?? 1) - 1) : null,
                ),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s1),
                  child: Text(s.pageOf(_page ?? 1, _pages), style: context.text.labelMedium),
                ),
                ControlButton(
                  icon: 'chevron-down',
                  tooltip: s.nextPage,
                  onPressed: (_page ?? 1) < _pages ? () => _c.goToPage(pageNumber: (_page ?? 1) + 1) : null,
                ),
                const SizedBox(width: NasaqSpace.s2),
                ControlButton(icon: 'minus', tooltip: s.zoomOut, onPressed: () => _c.zoomDown()),
                SizedBox(
                  width: 52,
                  child: Text(
                    '${(_zoom * 100).round()}%',
                    textAlign: TextAlign.center,
                    style: context.mono(color: t.textMuted, size: 12),
                  ),
                ),
                ControlButton(icon: 'plus', tooltip: s.zoomIn, onPressed: () => _c.zoomUp()),
              ],
            ),
          ),
      ],
    );
  }
}
