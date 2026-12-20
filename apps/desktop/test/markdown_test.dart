import 'package:flutter/painting.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/ui/widgets/markdown.dart';

void main() {
  test('paragraphs, headings, lists and code', () {
    final b = parseMarkdown(
      '# Title\n\nFirst line\nsecond line\n\n- one\n- two\n\n1. a\n2. b\n\n```bash\ncargo test\n```\nafter',
    );
    expect(b.map((e) => e.runtimeType.toString()), [
      'MdHeading',
      'MdParagraph',
      'MdList',
      'MdList',
      'MdCode',
      'MdParagraph',
    ]);
    expect((b[1] as MdParagraph).text, 'First line\nsecond line');
    expect((b[2] as MdList).items, ['one', 'two']);
    expect((b[3] as MdList).ordered, isTrue);
    expect((b[4] as MdCode).code, 'cargo test');
    expect((b[4] as MdCode).lang, 'bash');
  });

  test('an unclosed fence while streaming runs to the end', () {
    final b = parseMarkdown('Look:\n\n```\nfn main() {\n');
    expect(b.last, isA<MdCode>());
    expect((b.last as MdCode).code, 'fn main() {\n');
  });

  test('inline bold and code', () {
    final spans = inlineSpans(
      'Edited **6 files** in `src/auth/`.',
      const TextStyle(),
      const TextStyle(fontFamily: 'mono'),
    );
    final texts = spans.map((s) => (s as TextSpan).text).toList();
    expect(texts, ['Edited ', '6 files', ' in ', 'src/auth/', '.']);
    expect((spans[3] as TextSpan).style?.fontFamily, 'mono');
  });

  test('direction from the first strong letter', () {
    expect(directionOf('أضف ملف README', TextDirection.ltr), TextDirection.rtl);
    expect(directionOf('add a README للمشروع', TextDirection.rtl), TextDirection.ltr);
    expect(directionOf('123', TextDirection.rtl), TextDirection.rtl);
  });
}
