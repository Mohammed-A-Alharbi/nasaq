import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../context.dart';
import 'highlight.dart';

/// Text longer than this is highlighted off the UI thread; it shows plain until then.
const _syncLimit = 96 * 1024;

/// The most characters of one line drawn; minified files can have lines of megabytes.
const _lineLimit = 4000;

List<List<CodeSegment>> _highlightJob((String, String) job) => highlightLines(job.$1, job.$2);

/// Code with line numbers and syntax highlighting: IBM Plex Mono, always left to right, selectable.
class CodeView extends StatefulWidget {
  const CodeView({super.key, required this.code, required this.language, this.padding = NasaqSpace.s4});
  final String code, language;
  final double padding;

  @override
  State<CodeView> createState() => _CodeViewState();
}

class _CodeViewState extends State<CodeView> {
  late List<List<CodeSegment>> _lines;
  final _v = ScrollController(), _h = ScrollController();
  int _job = 0;

  @override
  void initState() {
    super.initState();
    _highlight();
  }

  @override
  void didUpdateWidget(CodeView old) {
    super.didUpdateWidget(old);
    if (old.code != widget.code || old.language != widget.language) _highlight();
  }

  @override
  void dispose() {
    _v.dispose();
    _h.dispose();
    super.dispose();
  }

  void _highlight() {
    final code = widget.code.endsWith('\n') ? widget.code.substring(0, widget.code.length - 1) : widget.code;
    if (code.length <= _syncLimit) {
      _lines = highlightLines(code, widget.language);
      return;
    }
    _lines = highlightLines(code, 'text');
    final job = ++_job;
    compute(_highlightJob, (code, widget.language)).then((lines) {
      if (mounted && job == _job) setState(() => _lines = lines);
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final palette = CodePalette(t);
    final base = NasaqFonts.code.copyWith(color: t.text);
    final lineHeight = (base.fontSize ?? 13) * (base.height ?? 1.65);
    final probe = TextPainter(
      text: TextSpan(text: 'M', style: base),
      textDirection: TextDirection.ltr,
    )..layout();
    final charWidth = probe.width;
    probe.dispose();
    final longest = _lines.fold<int>(
      0,
      (m, l) => math.max(m, math.min(_lineLimit, l.fold<int>(0, (n, s) => n + s.text.length))),
    );
    final digits = '${_lines.length}'.length;
    final gutter = math.max(3, digits) * charWidth + NasaqSpace.s6;
    final p = widget.padding;
    return Directionality(
      textDirection: TextDirection.ltr,
      child: LayoutBuilder(
        builder: (context, box) {
          final width = math.max(box.maxWidth, gutter + longest * charWidth + 2 * p + NasaqSpace.s6);
          return Scrollbar(
            controller: _h,
            notificationPredicate: (n) => n.depth == 0 && n.metrics.axis == Axis.horizontal,
            child: SingleChildScrollView(
              controller: _h,
              scrollDirection: Axis.horizontal,
              child: SizedBox(
                width: width,
                child: Scrollbar(
                  controller: _v,
                  child: SelectionArea(
                    child: ListView.builder(
                      controller: _v,
                      padding: EdgeInsets.symmetric(vertical: p),
                      itemExtent: lineHeight,
                      itemCount: _lines.length,
                      itemBuilder: (context, i) {
                        var segs = _lines[i];
                        final len = segs.fold<int>(0, (n, s) => n + s.text.length);
                        if (len > _lineLimit) segs = _cut(segs);
                        return Row(
                          children: [
                            SelectionContainer.disabled(
                              child: SizedBox(
                                width: gutter + p,
                                child: Padding(
                                  padding: const EdgeInsetsDirectional.only(end: NasaqSpace.s4),
                                  child: Text(
                                    '${i + 1}',
                                    textAlign: TextAlign.right,
                                    style: base.copyWith(color: t.textSubtle),
                                  ),
                                ),
                              ),
                            ),
                            Expanded(
                              child: Text.rich(
                                palette.line(segs, base),
                                maxLines: 1,
                                softWrap: false,
                                overflow: TextOverflow.clip,
                              ),
                            ),
                          ],
                        );
                      },
                    ),
                  ),
                ),
              ),
            ),
          );
        },
      ),
    );
  }

  static List<CodeSegment> _cut(List<CodeSegment> segs) {
    final out = <CodeSegment>[];
    var left = _lineLimit;
    for (final s in segs) {
      if (left <= 0) break;
      out.add(s.text.length <= left ? s : (text: s.text.substring(0, left), scope: s.scope));
      left -= s.text.length;
    }
    out.add((text: ' …', scope: 'comment'));
    return out;
  }
}

/// A short highlighted snippet (a Markdown code block): no line numbers, as tall as its lines.
class CodeSnippet extends StatelessWidget {
  const CodeSnippet(this.code, {super.key, required this.language});
  final String code, language;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final palette = CodePalette(t);
    final base = NasaqFonts.code.copyWith(color: t.text);
    final lines = highlightLines(code.endsWith('\n') ? code.substring(0, code.length - 1) : code, language);
    return Directionality(
      textDirection: TextDirection.ltr,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: SelectableText.rich(
          TextSpan(
            style: base,
            children: [
              for (var i = 0; i < lines.length; i++) ...[
                if (i > 0) const TextSpan(text: '\n'),
                palette.line(lines[i], base),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
