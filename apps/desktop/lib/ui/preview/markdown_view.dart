import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:markdown/markdown.dart' as md;

import '../../brand/nasaq_theme.dart';
import '../context.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'code_view.dart';

/// Parses GitHub-flavoured Markdown (tables, task lists, strikethrough, autolinks) into nodes.
List<md.Node> parseDocument(String source) {
  final doc = md.Document(extensionSet: md.ExtensionSet.gitHubFlavored, encodeHtml: false);
  return doc.parseLines(source.replaceAll('\r\n', '\n').split('\n'));
}

/// Builds an image for a Markdown `![alt](src)`, or null to show its alt text.
typedef MarkdownImageBuilder = Widget? Function(String src, String alt);

/// A Markdown document rendered with the brand type: headings, paragraphs, lists and task lists,
/// quotes, tables, rules, links, and code blocks highlighted in Mono. Each block follows the
/// direction of its own text, so Arabic documents read right to left; code stays left to right.
class MarkdownView extends StatefulWidget {
  const MarkdownView({super.key, required this.source, this.onLink, this.image});
  final String source;

  /// Called with a link's target when it is clicked.
  final ValueChanged<String>? onLink;
  final MarkdownImageBuilder? image;

  @override
  State<MarkdownView> createState() => _MarkdownViewState();
}

class _MarkdownViewState extends State<MarkdownView> {
  late List<md.Node> _nodes = parseDocument(widget.source);
  final _recognizers = <TapGestureRecognizer>[];

  @override
  void didUpdateWidget(MarkdownView old) {
    super.didUpdateWidget(old);
    if (old.source != widget.source) _nodes = parseDocument(widget.source);
  }

  @override
  void dispose() {
    _clear();
    super.dispose();
  }

  void _clear() {
    for (final r in _recognizers) {
      r.dispose();
    }
    _recognizers.clear();
  }

  @override
  Widget build(BuildContext context) {
    _clear();
    final r = _Renderer(context, widget.onLink, widget.image, _recognizers);
    return SelectionArea(
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: r.blocks(_nodes)),
    );
  }
}

class _Renderer {
  _Renderer(this.context, this.onLink, this.image, this.recognizers);
  final BuildContext context;
  final ValueChanged<String>? onLink;
  final MarkdownImageBuilder? image;
  final List<TapGestureRecognizer> recognizers;

  NasaqTokens get t => context.tokens;
  TextStyle get body => context.text.bodyLarge!.copyWith(color: t.text, height: 1.7);

  List<Widget> blocks(List<md.Node> nodes) {
    final out = <Widget>[];
    for (final n in nodes) {
      final w = block(n);
      if (w == null) continue;
      if (out.isNotEmpty) out.add(SizedBox(height: _gapBefore(n)));
      out.add(w);
    }
    return out;
  }

  double _gapBefore(md.Node n) =>
      n is md.Element && RegExp(r'^h[1-3]$').hasMatch(n.tag) ? NasaqSpace.s6 : NasaqSpace.s3;

  Widget? block(md.Node n) {
    if (n is md.Text) return n.text.trim().isEmpty ? null : paragraph([n], body);
    if (n is! md.Element) return null;
    final kids = n.children ?? const <md.Node>[];
    switch (n.tag) {
      case 'h1' || 'h2' || 'h3' || 'h4' || 'h5' || 'h6':
        final level = int.parse(n.tag.substring(1));
        final style = switch (level) {
          1 => context.text.displaySmall,
          2 => context.text.headlineSmall,
          3 => context.text.titleLarge,
          _ => context.text.titleMedium,
        }!.copyWith(color: t.text);
        final heading = paragraph(kids, style);
        if (level > 2) return heading;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            heading,
            const SizedBox(height: NasaqSpace.s2),
            Divider(height: 1, color: t.border),
          ],
        );
      case 'p':
        final img = kids.length == 1 && kids.first is md.Element && (kids.first as md.Element).tag == 'img';
        if (img) return _image(kids.first as md.Element);
        return paragraph(kids, body);
      case 'pre':
        final code = kids.whereType<md.Element>().where((e) => e.tag == 'code').firstOrNull;
        final lang = (code?.attributes['class'] ?? '').replaceFirst('language-', '');
        return _codeBlock(code?.textContent ?? n.textContent, lang);
      case 'blockquote':
        return Container(
          padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s4, top: NasaqSpace.s1, bottom: NasaqSpace.s1),
          decoration: BoxDecoration(
            border: BorderDirectional(start: BorderSide(color: t.borderStrong, width: 3)),
          ),
          child: DefaultTextStyle.merge(
            style: TextStyle(color: t.textMuted),
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: blocks(kids)),
          ),
        );
      case 'ul' || 'ol':
        return _list(n);
      case 'hr':
        return Divider(height: NasaqSpace.s4, color: t.border);
      case 'table':
        return _table(n);
      default:
        return paragraph(kids.isEmpty ? [md.Text(n.textContent)] : kids, body);
    }
  }

  Widget paragraph(List<md.Node> nodes, TextStyle style) {
    final text = nodes.map((e) => e.textContent).join();
    return Directionality(
      textDirection: directionOf(text, Directionality.of(context)),
      child: Text.rich(TextSpan(style: style, children: inline(nodes, style))),
    );
  }

  List<InlineSpan> inline(List<md.Node> nodes, TextStyle style) {
    final out = <InlineSpan>[];
    for (final n in nodes) {
      if (n is md.Text) {
        out.add(TextSpan(text: n.text));
        continue;
      }
      if (n is! md.Element) continue;
      final kids = n.children ?? const <md.Node>[];
      switch (n.tag) {
        case 'strong':
          out.add(
            TextSpan(
              style: const TextStyle(fontWeight: FontWeight.w600),
              children: inline(kids, style),
            ),
          );
        case 'em':
          out.add(
            TextSpan(
              style: const TextStyle(fontStyle: FontStyle.italic),
              children: inline(kids, style),
            ),
          );
        case 'del':
          out.add(
            TextSpan(
              style: TextStyle(decoration: TextDecoration.lineThrough, color: t.textMuted),
              children: inline(kids, style),
            ),
          );
        case 'code':
          out.add(
            TextSpan(
              text: n.textContent,
              style: NasaqFonts.code.copyWith(
                color: t.onPrimarySoft,
                backgroundColor: t.sunken,
                fontSize: (style.fontSize ?? 15) * 0.88,
              ),
            ),
          );
        case 'a':
          final href = n.attributes['href'] ?? '';
          final r = TapGestureRecognizer()..onTap = () => onLink?.call(href);
          recognizers.add(r);
          out.add(
            TextSpan(
              style: TextStyle(color: t.info, decoration: TextDecoration.underline, decorationColor: t.info),
              recognizer: r,
              mouseCursor: SystemMouseCursors.click,
              children: inline(kids, style),
            ),
          );
        case 'br':
          out.add(const TextSpan(text: '\n'));
        case 'img':
          out.add(WidgetSpan(alignment: PlaceholderAlignment.middle, child: _image(n)));
        case 'input':
          // A task list's checkbox: drawn by the list item.
          break;
        default:
          out.addAll(inline(kids, style));
      }
    }
    return out;
  }

  Widget _image(md.Element n) {
    final src = n.attributes['src'] ?? '';
    final alt = n.attributes['alt'] ?? '';
    final built = image?.call(src, alt);
    if (built != null) return built;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        NasaqIcon('file', size: 14, color: t.textMuted),
        const SizedBox(width: NasaqSpace.s1),
        Flexible(
          child: Text(alt.isEmpty ? src : alt, style: body.copyWith(color: t.textMuted)),
        ),
      ],
    );
  }

  Widget _codeBlock(String code, String lang) => Directionality(
    textDirection: TextDirection.ltr,
    child: Container(
      padding: const EdgeInsets.all(NasaqSpace.s4),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (lang.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
              child: Text(lang, style: context.mono(color: t.textSubtle, size: 12)),
            ),
          CodeSnippet(code, language: lang),
        ],
      ),
    ),
  );

  Widget _list(md.Element n, {int depth = 0}) {
    final ordered = n.tag == 'ol';
    final start = int.tryParse(n.attributes['start'] ?? '') ?? 1;
    final items = (n.children ?? const <md.Node>[]).whereType<md.Element>().where((e) => e.tag == 'li').toList();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [for (var i = 0; i < items.length; i++) _item(items[i], ordered ? '${start + i}.' : '•', depth)],
    );
  }

  Widget _item(md.Element li, String marker, int depth) {
    final kids = li.children ?? const <md.Node>[];
    final box = kids.whereType<md.Element>().where((e) => e.tag == 'input').firstOrNull;
    // Inline content and nested blocks: a "tight" item holds inline nodes directly.
    final inlineNodes = <md.Node>[];
    final rest = <Widget>[];
    for (final k in kids) {
      if (k is md.Element && (k.tag == 'ul' || k.tag == 'ol')) {
        rest.add(_list(k, depth: depth + 1));
      } else if (k is md.Element && (k.tag == 'p' || k.tag == 'pre' || k.tag == 'blockquote' || k.tag == 'table')) {
        final w = block(k);
        if (w != null) rest.add(w);
      } else {
        inlineNodes.add(k);
      }
    }
    final lead = box != null
        ? Padding(
            padding: const EdgeInsets.only(top: 5),
            child: NasaqIcon(
              box.attributes['checked'] != null ? 'success' : 'check',
              size: 16,
              color: box.attributes['checked'] != null ? t.success : t.textSubtle,
            ),
          )
        : Text(marker, style: body.copyWith(color: t.textMuted));
    final text = li.textContent;
    return Directionality(
      textDirection: directionOf(text, Directionality.of(context)),
      child: Padding(
        padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, bottom: NasaqSpace.s1),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(width: 26, child: lead),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (inlineNodes.any((n) => n.textContent.trim().isNotEmpty || n is md.Element))
                    Text.rich(TextSpan(style: body, children: inline(inlineNodes, body))),
                  for (final w in rest) ...[const SizedBox(height: NasaqSpace.s1), w],
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _table(md.Element n) {
    final rows = <(md.Element, bool)>[];
    for (final part in (n.children ?? const <md.Node>[]).whereType<md.Element>()) {
      for (final tr in (part.children ?? const <md.Node>[]).whereType<md.Element>()) {
        rows.add((tr, part.tag == 'thead'));
      }
    }
    if (rows.isEmpty) return const SizedBox.shrink();
    final cols = rows
        .map((r) => (r.$1.children ?? const []).whereType<md.Element>().length)
        .fold(0, (a, b) => a > b ? a : b);
    TextAlign align(md.Element cell) => switch (cell.attributes['align']) {
      'center' => TextAlign.center,
      'right' => TextAlign.end,
      _ => TextAlign.start,
    };
    return SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: Container(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          border: Border.all(color: t.border),
        ),
        clipBehavior: Clip.antiAlias,
        child: Table(
          defaultColumnWidth: const IntrinsicColumnWidth(),
          border: TableBorder(
            horizontalInside: BorderSide(color: t.border),
            verticalInside: BorderSide(color: t.border),
          ),
          children: [
            for (final (tr, head) in rows)
              TableRow(
                decoration: BoxDecoration(color: head ? t.surface : null),
                children: [
                  for (var c = 0; c < cols; c++)
                    Builder(
                      builder: (context) {
                        final cells = (tr.children ?? const []).whereType<md.Element>().toList();
                        if (c >= cells.length) return const SizedBox.shrink();
                        final style = head ? body.copyWith(fontWeight: FontWeight.w600) : body;
                        return ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 420),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
                            child: Text.rich(
                              TextSpan(style: style, children: inline(cells[c].children ?? const [], style)),
                              textAlign: align(cells[c]),
                            ),
                          ),
                        );
                      },
                    ),
                ],
              ),
          ],
        ),
      ),
    );
  }
}
