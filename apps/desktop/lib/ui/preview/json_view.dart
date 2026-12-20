import 'dart:convert';

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';

/// [text] as JSON, or null when it isn't valid JSON.
({Object? value})? tryParseJson(String text) {
  try {
    return (value: jsonDecode(text));
  } on FormatException {
    return null;
  }
}

/// [value] pretty-printed with two-space indents.
String prettyJson(Object? value) => const JsonEncoder.withIndent('  ').convert(value);

/// One row of the tree: a key (or index) and its value, at a depth, with the path that names it.
typedef _Row = ({String path, String? key, Object? value, int depth, bool inList});

/// A JSON value as a collapsible tree: objects and arrays open and close, leaves are coloured by
/// type. Mono, left to right.
class JsonTree extends StatefulWidget {
  const JsonTree({super.key, required this.value});
  final Object? value;

  @override
  State<JsonTree> createState() => _JsonTreeState();
}

class _JsonTreeState extends State<JsonTree> {
  /// Closed containers by path; everything starts open down to [_openDepth].
  final _closed = <String>{};
  final _opened = <String>{};
  static const _openDepth = 2;

  bool _isOpen(String path, int depth) => depth < _openDepth ? !_closed.contains(path) : _opened.contains(path);

  void _toggle(String path, int depth) => setState(() {
    if (_isOpen(path, depth)) {
      _opened.remove(path);
      _closed.add(path);
    } else {
      _closed.remove(path);
      _opened.add(path);
    }
  });

  List<_Row> _rows() {
    final out = <_Row>[];
    void walk(String path, String? key, Object? v, int depth, bool inList) {
      out.add((path: path, key: key, value: v, depth: depth, inList: inList));
      if (!_isOpen(path, depth)) return;
      if (v is Map) {
        final entries = v.entries.toList();
        for (var i = 0; i < entries.length; i++) {
          walk('$path/${entries[i].key}', '${entries[i].key}', entries[i].value, depth + 1, false);
        }
      } else if (v is List) {
        for (var i = 0; i < v.length; i++) {
          walk('$path/$i', '$i', v[i], depth + 1, true);
        }
      }
    }

    walk('', null, widget.value, 0, false);
    return out;
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final base = NasaqFonts.code.copyWith(color: t.text);
    final rows = _rows();
    return Directionality(
      textDirection: TextDirection.ltr,
      child: SelectionArea(
        child: ListView.builder(
          padding: const EdgeInsets.all(NasaqSpace.s4),
          itemCount: rows.length,
          itemExtent: (base.fontSize ?? 13) * (base.height ?? 1.65) + 4,
          itemBuilder: (context, i) {
            final r = rows[i];
            final v = r.value;
            final container = v is Map || v is List;
            final open = container && _isOpen(r.path, r.depth);
            final size = v is Map ? v.length : (v is List ? v.length : 0);
            final summary = v is Map ? '{ $size }' : '[ $size ]';
            return InkWell(
              key: ValueKey('json-row-${r.path}'),
              borderRadius: BorderRadius.circular(NasaqRadius.xs),
              onTap: container ? () => _toggle(r.path, r.depth) : null,
              child: Padding(
                padding: EdgeInsets.only(left: r.depth * 18.0),
                child: Row(
                  children: [
                    SizedBox(
                      width: 18,
                      child: container
                          ? NasaqIcon(open ? 'chevron-down' : 'chevron-right', size: 14, color: t.textMuted)
                          : null,
                    ),
                    Flexible(
                      child: Text.rich(
                        TextSpan(
                          style: base,
                          children: [
                            if (r.key != null) ...[
                              TextSpan(
                                text: r.inList ? r.key : '"${r.key}"',
                                style: TextStyle(color: r.inList ? t.textSubtle : t.info),
                              ),
                              TextSpan(
                                text: ': ',
                                style: TextStyle(color: t.textMuted),
                              ),
                            ],
                            if (container)
                              TextSpan(
                                text: summary,
                                style: TextStyle(color: t.textMuted),
                              )
                            else
                              _leaf(v, t),
                          ],
                        ),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ],
                ),
              ),
            );
          },
        ),
      ),
    );
  }

  TextSpan _leaf(Object? v, NasaqTokens t) => switch (v) {
    String s => TextSpan(
      text: jsonEncode(s),
      style: TextStyle(color: t.success),
    ),
    num n => TextSpan(
      text: '$n',
      style: TextStyle(color: t.warning),
    ),
    bool b => TextSpan(
      text: '$b',
      style: TextStyle(color: t.onPrimarySoft),
    ),
    null => TextSpan(
      text: 'null',
      style: TextStyle(color: t.onPrimarySoft),
    ),
    _ => TextSpan(text: '$v'),
  };
}
