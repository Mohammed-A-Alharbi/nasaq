import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../context.dart';

/// Splits CSV (or TSV with [separator] `\t`) into rows of cells: quoted cells may hold the
/// separator, newlines and doubled quotes.
List<List<String>> parseCsv(String text, {String separator = ','}) {
  final rows = <List<String>>[];
  var row = <String>[];
  final cell = StringBuffer();
  var quoted = false;
  var i = 0;
  final s = text.replaceAll('\r\n', '\n');
  while (i < s.length) {
    final c = s[i];
    if (quoted) {
      if (c == '"') {
        if (i + 1 < s.length && s[i + 1] == '"') {
          cell.write('"');
          i++;
        } else {
          quoted = false;
        }
      } else {
        cell.write(c);
      }
    } else if (c == '"' && cell.isEmpty) {
      quoted = true;
    } else if (c == separator) {
      row.add(cell.toString());
      cell.clear();
    } else if (c == '\n') {
      row.add(cell.toString());
      cell.clear();
      rows.add(row);
      row = <String>[];
    } else {
      cell.write(c);
    }
    i++;
  }
  if (cell.isNotEmpty || row.isNotEmpty) {
    row.add(cell.toString());
    rows.add(row);
  }
  return rows;
}

/// CSV as a table: the first row as the header, row numbers, cells in Mono. Rows are built as
/// they scroll into view.
class CsvTable extends StatelessWidget {
  const CsvTable({super.key, required this.rows});
  final List<List<String>> rows;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final base = NasaqFonts.code.copyWith(color: t.text, fontSize: 12.5);
    if (rows.isEmpty) return const SizedBox.shrink();
    final cols = rows.fold<int>(0, (m, r) => math.max(m, r.length));
    final probe = TextPainter(
      text: TextSpan(text: 'M', style: base),
      textDirection: TextDirection.ltr,
    )..layout();
    final ch = probe.width;
    probe.dispose();
    // Each column as wide as its longest cell in the first 500 rows, within limits.
    final widths = List<double>.generate(cols, (c) {
      var n = 3;
      for (final r in rows.take(500)) {
        if (c < r.length) n = math.max(n, r[c].length);
      }
      return (math.min(n, 48) + 1) * ch + 2 * NasaqSpace.s3 + 1;
    });
    final numWidth = math.max(3, '${rows.length}'.length) * ch + 2 * NasaqSpace.s3;
    final total = numWidth + widths.fold<double>(0, (a, b) => a + b);
    const rowHeight = 32.0;

    Widget line(List<String> cells, int index, {bool head = false}) => Container(
      height: rowHeight,
      decoration: BoxDecoration(
        color: head ? t.surface : (index.isOdd ? t.surface.withValues(alpha: 0.5) : null),
        border: Border(bottom: BorderSide(color: t.border)),
      ),
      child: Row(
        children: [
          SizedBox(
            width: numWidth,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3),
              child: Text(
                head ? '' : '$index',
                textAlign: TextAlign.right,
                style: base.copyWith(color: t.textSubtle),
              ),
            ),
          ),
          for (var c = 0; c < cols; c++)
            Container(
              width: widths[c],
              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3),
              decoration: BoxDecoration(
                border: BorderDirectional(start: BorderSide(color: t.border)),
              ),
              alignment: Alignment.centerLeft,
              child: Text(
                c < cells.length ? cells[c] : '',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: head ? base.copyWith(fontWeight: FontWeight.w500) : base,
              ),
            ),
        ],
      ),
    );

    return Directionality(
      textDirection: TextDirection.ltr,
      child: SelectionArea(
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.all(NasaqSpace.s4),
          child: Align(
            alignment: Alignment.topLeft,
            child: Container(
              width: total + 2, // and its border
              // As tall as its rows, up to the space there is.
              constraints: BoxConstraints(maxHeight: rows.length * rowHeight + 2),
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(NasaqRadius.md),
                border: Border.all(color: t.border),
              ),
              clipBehavior: Clip.antiAlias,
              child: Column(
                children: [
                  line(rows.first, 0, head: true),
                  Expanded(
                    child: ListView.builder(
                      itemExtent: rowHeight,
                      itemCount: rows.length - 1,
                      itemBuilder: (context, i) => line(rows[i + 1], i + 1),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
