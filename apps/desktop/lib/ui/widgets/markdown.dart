import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../context.dart';
import '../preview/code_view.dart';
import '../preview/highlight.dart';

/// A block of the small Markdown subset answers use.
sealed class MdBlock {}

final class MdParagraph extends MdBlock {
  MdParagraph(this.text);
  final String text;
}

final class MdHeading extends MdBlock {
  MdHeading(this.level, this.text);
  final int level;
  final String text;
}

final class MdCode extends MdBlock {
  MdCode(this.code, {this.lang = ''});
  final String code, lang;
}

final class MdList extends MdBlock {
  MdList(this.items, {required this.ordered});
  final List<String> items;
  final bool ordered;
}

final _bullet = RegExp(r'^\s*[-*+]\s+(.*)$');
final _number = RegExp(r'^\s*\d+[.)]\s+(.*)$');
final _heading = RegExp(r'^(#{1,6})\s+(.*)$');

/// Splits Markdown into blocks: paragraphs, headings, fenced code and lists.
/// An unclosed fence (still streaming) runs to the end.
List<MdBlock> parseMarkdown(String src) {
  final out = <MdBlock>[];
  final para = <String>[];
  List<String>? list;
  var ordered = false;

  void flush() {
    if (para.isNotEmpty) out.add(MdParagraph(para.join('\n')));
    para.clear();
    if (list != null) out.add(MdList(list!, ordered: ordered));
    list = null;
  }

  final lines = src.replaceAll('\r\n', '\n').split('\n');
  for (var i = 0; i < lines.length; i++) {
    final line = lines[i];
    final trimmed = line.trimLeft();
    if (trimmed.startsWith('```')) {
      flush();
      final lang = trimmed.substring(3).trim();
      final code = <String>[];
      i++;
      while (i < lines.length && !lines[i].trimLeft().startsWith('```')) {
        code.add(lines[i]);
        i++;
      }
      out.add(MdCode(code.join('\n'), lang: lang));
      continue;
    }
    if (trimmed.isEmpty) {
      flush();
      continue;
    }
    final h = _heading.firstMatch(trimmed);
    if (h != null) {
      flush();
      out.add(MdHeading(h.group(1)!.length, h.group(2)!));
      continue;
    }
    final b = _bullet.firstMatch(line);
    final n = b == null ? _number.firstMatch(line) : null;
    if (b != null || n != null) {
      final isOrdered = n != null;
      if (para.isNotEmpty || (list != null && ordered != isOrdered)) flush();
      list ??= [];
      ordered = isOrdered;
      list!.add((b ?? n)!.group(1)!);
      continue;
    }
    if (list != null && line.startsWith('  ')) {
      list![list!.length - 1] = '${list!.last} ${line.trim()}';
      continue;
    }
    if (list != null) flush();
    para.add(line);
  }
  flush();
  return out;
}

final _inline = RegExp(r'(\*\*(.+?)\*\*)|(`([^`]+)`)|(\*([^*\s][^*]*?)\*)');

/// Turns `**bold**`, `*italic*` and `` `code` `` into spans.
List<InlineSpan> inlineSpans(String text, TextStyle base, TextStyle code) {
  final spans = <InlineSpan>[];
  var at = 0;
  for (final m in _inline.allMatches(text)) {
    if (m.start > at) spans.add(TextSpan(text: text.substring(at, m.start)));
    if (m.group(2) != null) {
      spans.add(
        TextSpan(
          text: m.group(2),
          style: const TextStyle(fontWeight: FontWeight.w600),
        ),
      );
    } else if (m.group(4) != null) {
      spans.add(TextSpan(text: m.group(4), style: code));
    } else {
      spans.add(
        TextSpan(
          text: m.group(6),
          style: const TextStyle(fontStyle: FontStyle.italic),
        ),
      );
    }
    at = m.end;
  }
  if (at < text.length) spans.add(TextSpan(text: text.substring(at)));
  return spans;
}

final _strongRtl = RegExp(r'[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]');
final _strongLtr = RegExp(r'[A-Za-z\u00C0-\u024F]');

/// The direction of a block: from its first strong letter.
TextDirection directionOf(String text, TextDirection fallback) {
  final r = _strongRtl.firstMatch(text)?.start;
  final l = _strongLtr.firstMatch(text)?.start;
  if (r == null && l == null) return fallback;
  if (r == null) return TextDirection.ltr;
  if (l == null) return TextDirection.rtl;
  return r < l ? TextDirection.rtl : TextDirection.ltr;
}

/// Renders answer text: paragraphs, headings, lists, bold, inline code and code blocks in Mono.
class MarkdownText extends StatelessWidget {
  const MarkdownText(this.source, {super.key});
  final String source;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final base = context.text.bodyMedium!;
    final code = NasaqFonts.code.copyWith(color: t.onPrimarySoft, backgroundColor: t.sunken, fontSize: 13);
    final ambient = Directionality.of(context);

    Widget rich(String s, TextStyle style) => Directionality(
      textDirection: directionOf(s, ambient),
      child: SelectableText.rich(TextSpan(style: style, children: inlineSpans(s, style, code))),
    );

    final children = <Widget>[];
    for (final b in parseMarkdown(source)) {
      children.add(switch (b) {
        MdParagraph(:final text) => rich(text, base),
        MdHeading(:final level, :final text) => rich(
          text,
          (level <= 2 ? context.text.titleMedium : context.text.titleSmall)!,
        ),
        MdList(:final items, :final ordered) => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            for (var i = 0; i < items.length; i++)
              Directionality(
                textDirection: directionOf(items[i], ambient),
                child: Padding(
                  padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, bottom: NasaqSpace.s1),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      SizedBox(
                        width: 22,
                        child: Text(ordered ? '${i + 1}.' : '•', style: base.copyWith(color: t.textMuted)),
                      ),
                      Expanded(child: rich(items[i], base)),
                    ],
                  ),
                ),
              ),
          ],
        ),
        MdCode(:final code, :final lang) => CodeBlock(code, lang: lang),
      });
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (var i = 0; i < children.length; i++)
          Padding(
            padding: EdgeInsets.only(top: i == 0 ? 0 : NasaqSpace.s3),
            child: children[i],
          ),
      ],
    );
  }
}

/// A code block: sunken, Mono, highlighted when its language is known, always left to right.
class CodeBlock extends StatelessWidget {
  const CodeBlock(this.code, {super.key, this.lang = '', this.maxHeight});
  final String code, lang;
  final double? maxHeight;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final body = grammarFor(lang) != null
        ? CodeSnippet(code, language: lang)
        : SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: SelectableText(code, style: context.mono(color: t.text)),
          );
    return Directionality(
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
            maxHeight == null
                ? body
                : ConstrainedBox(
                    constraints: BoxConstraints(maxHeight: maxHeight!),
                    child: SingleChildScrollView(child: body),
                  ),
          ],
        ),
      ),
    );
  }
}

/// Plain UI text where `backticked` parts are set in Mono.
class InlineCodeText extends StatelessWidget {
  const InlineCodeText(this.text, {super.key, this.style});
  final String text;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) {
    final base = style ?? DefaultTextStyle.of(context).style;
    final code = NasaqFonts.code.copyWith(color: base.color, fontSize: (base.fontSize ?? 13) * 0.93);
    return Text.rich(TextSpan(style: base, children: inlineSpans(text, base, code)));
  }
}
