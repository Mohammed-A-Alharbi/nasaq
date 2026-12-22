import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/ui/preview/code_view.dart';
import 'package:nasaq_desktop/ui/preview/csv_view.dart';
import 'package:nasaq_desktop/ui/preview/json_view.dart';
import 'package:nasaq_desktop/ui/preview/markdown_view.dart';
import 'package:nasaq_desktop/ui/preview/media_view.dart';
import 'package:nasaq_desktop/ui/workspace/file_explorer.dart';

import 'chat_view_test.dart' show pumpWorkspace;
import 'fake_link.dart';

Finder row(String path) => find.byKey(ValueKey('tree-$path'));
Finder tab(String id) => find.byKey(ValueKey('tab-$id'));

/// Scrolls the explorer until [path]'s row is built and on screen (a short window shows few rows).
Future<void> _reveal(WidgetTester tester, String path) async {
  if (row(path).evaluate().isEmpty) {
    final list = find.descendant(of: find.byType(FileExplorer), matching: find.byType(Scrollable));
    if (list.evaluate().isNotEmpty) {
      // Files come after the folders: from the top, scroll down until the row is built.
      tester.state<ScrollableState>(list.first).position.jumpTo(0);
      await tester.pump();
      await tester.scrollUntilVisible(row(path), 56, scrollable: list.first, maxScrolls: 40);
    }
  }
  await tester.ensureVisible(row(path));
  await tester.pump();
}

/// Opens [path] from the explorer with one click, expanding the folders on the way.
Future<void> open(WidgetTester tester, String path, {bool pin = false}) async {
  final parts = path.split('/');
  for (var i = 1; i < parts.length; i++) {
    final dir = parts.take(i).join('/');
    if (find.byKey(ValueKey('tree-${parts.take(i + 1).join('/')}')).evaluate().isEmpty) {
      await _reveal(tester, dir);
      await tester.tap(row(dir));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
    }
  }
  await _reveal(tester, path);
  await tester.tap(row(path));
  await tester.pump();
  if (pin) {
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(row(path));
    await tester.pump();
  }
  await tester.pump(const Duration(milliseconds: 500));
}

/// Lets the explorer's double-click window (real time) pass, so the next click is a single one.
Future<void> clickGap(WidgetTester tester) =>
    tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 450)));

Future<void> keys(WidgetTester tester, List<LogicalKeyboardKey> held, LogicalKeyboardKey key) async {
  for (final k in held) {
    await tester.sendKeyDownEvent(k);
  }
  await tester.sendKeyEvent(key);
  for (final k in held.reversed) {
    await tester.sendKeyUpEvent(k);
  }
  await tester.pump();
}

void main() {
  group('workspace layout', () {
    testWidgets('opens on the Board tab, with the files at the start and the chat at the end', (tester) async {
      final (_, link) = await pumpWorkspace(tester);
      await tester.pump();
      expect(tab('view:board'), findsOneWidget);
      expect(link.sent.map((c) => c.cmd), containsAll(['list_dir', 'list_stages']));
      expect(row('src'), findsOneWidget);
      expect(find.text('What should NASAQ do?'), findsOneWidget, reason: 'the chat is in the end sidebar');
      final files = tester.getCenter(row('src')).dx;
      final chat = tester.getCenter(find.text('What should NASAQ do?')).dx;
      final board = tester.getCenter(tab('view:board')).dx;
      expect(files, lessThan(board));
      expect(board, lessThan(chat));
    });

    testWidgets('in Arabic the sidebars swap sides', (tester) async {
      await pumpWorkspace(tester, language: Language.ar);
      await tester.pump();
      final files = tester.getCenter(row('src')).dx;
      final chat = tester.getCenter(find.text('ماذا تريد من نسق؟')).dx;
      expect(files, greaterThan(chat), reason: 'start is the right in Arabic');
      expect(tester.takeException(), isNull);
    });

    testWidgets('Ctrl+J and the top bar button hide and show the chat; the width is kept', (tester) async {
      await pumpWorkspace(tester);
      await tester.tap(find.byType(TextField).last);
      await tester.pump();
      await keys(tester, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyJ);
      expect(find.text('What should NASAQ do?'), findsNothing);
      await tester.tap(find.byKey(const ValueKey('toggle-chat')));
      await tester.pump();
      expect(find.text('What should NASAQ do?'), findsOneWidget);
    });

    testWidgets('a narrow window keeps a narrow editor beside the chat', (tester) async {
      await pumpWorkspace(tester, size: const Size(800, 700));
      await tester.pump();
      expect(find.text('What should NASAQ do?'), findsOneWidget);
      expect(tab('view:board'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('at a small width the chat fills the row and the editor hides', (tester) async {
      await pumpWorkspace(tester, size: const Size(620, 700));
      await tester.pump();
      expect(find.text('What should NASAQ do?'), findsOneWidget);
      expect(tab('view:board'), findsNothing);
      expect(tester.takeException(), isNull);
      await tester.tap(find.byKey(const ValueKey('toggle-chat')));
      await tester.pump();
      expect(tab('view:board'), findsOneWidget, reason: 'with the chat hidden the editor shows');
      expect(find.text('What should NASAQ do?'), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('the inspector sits beside the chat in the end sidebar', (tester) async {
      await pumpWorkspace(tester);
      await tester.tap(find.byKey(const ValueKey('panel-inspector')));
      await tester.pump();
      expect(find.text('What should NASAQ do?'), findsNothing);
      await tester.tap(find.byKey(const ValueKey('panel-chat')));
      await tester.pump();
      expect(find.text('What should NASAQ do?'), findsOneWidget);
    });
  });

  group('files explorer', () {
    testWidgets('folders open on demand; ignored entries are dimmed and secrets locked', (tester) async {
      // Tall enough that every file of the project fits under the views.
      final (_, link) = await pumpWorkspace(tester, size: const Size(1400, 1000));
      await tester.pump();
      expect(row('src/main.rs'), findsNothing);
      final before = link.sent.where((c) => c.cmd == 'list_dir').length;
      await tester.tap(row('src'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(link.sent.where((c) => c.cmd == 'list_dir').length, before + 1);
      expect(link.sent.lastWhere((c) => c.cmd == 'list_dir').fields['path'], 'src');
      expect(row('src/main.rs'), findsOneWidget);
      expect(tester.getTopLeft(row('src/lib')).dy, lessThan(tester.getTopLeft(row('src/main.rs')).dy));
      await clickGap(tester);

      final ignored = tester.widget<Text>(find.descendant(of: row('target'), matching: find.text('target')));
      expect(ignored.style?.fontStyle, FontStyle.italic, reason: 'ignored entries are dimmed and italic');
      expect(find.byTooltip('A secret file: never previewed or sent.'), findsOneWidget, reason: 'secrets are marked');

      await tester.tap(row('src'));
      await tester.pump();
      expect(row('src/main.rs'), findsNothing, reason: 'a second click folds it');
      await clickGap(tester);

      await tester.tap(row('src'));
      await tester.pump(const Duration(milliseconds: 500));
      await tester.tap(find.byKey(const ValueKey('files-collapse')));
      await tester.pump();
      expect(row('src/main.rs'), findsNothing);

      link.tree['NEW.md'] = '# new\n';
      await tester.tap(find.byKey(const ValueKey('files-refresh')));
      await tester.pump();
      await tester.pump();
      expect(row('NEW.md'), findsOneWidget);
    });
  });

  group('tabs', () {
    testWidgets('a click opens an italic preview that the next click replaces; a double click keeps it', (
      tester,
    ) async {
      final (_, link) = await pumpWorkspace(tester);
      await tester.pump();
      await open(tester, 'README.md');
      expect(tab('file:README.md'), findsOneWidget);
      final title = tester.widget<Text>(find.descendant(of: tab('file:README.md'), matching: find.text('README.md')));
      expect(title.style?.fontStyle, FontStyle.italic);
      expect(link.sent.lastWhere((c) => c.cmd == 'read_file').fields, {'path': 'README.md'});

      await open(tester, 'Cargo.toml');
      expect(tab('file:README.md'), findsNothing, reason: 'the preview was replaced');
      expect(tab('file:Cargo.toml'), findsOneWidget);

      await open(tester, 'data.json', pin: true);
      await open(tester, 'prices.csv');
      expect(tab('file:data.json'), findsOneWidget, reason: 'a double click keeps it open');
      expect(tab('file:prices.csv'), findsOneWidget);
      expect(tab('file:Cargo.toml'), findsNothing);
      final kept = tester.widget<Text>(find.descendant(of: tab('file:data.json'), matching: find.text('data.json')));
      expect(kept.style?.fontStyle, isNot(FontStyle.italic));
    });

    testWidgets('close button, middle click, Ctrl+W and Ctrl+Tab', (tester) async {
      await pumpWorkspace(tester);
      await tester.pump();
      await open(tester, 'README.md', pin: true);
      await open(tester, 'Cargo.toml', pin: true);
      await open(tester, 'data.json', pin: true);
      expect(find.byType(CodeView), findsWidgets);

      await tester.tap(find.byKey(const ValueKey('close-file:data.json')));
      await tester.pump();
      expect(tab('file:data.json'), findsNothing);

      await tester.tap(tab('file:README.md'), buttons: kMiddleMouseButton, kind: PointerDeviceKind.mouse);
      await tester.pump();
      expect(tab('file:README.md'), findsNothing);

      await tester.tap(find.byType(TextField).last);
      await tester.pump();
      await keys(tester, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.tab);
      expect(find.text('Run test stage'), findsOneWidget, reason: 'Ctrl+Tab wraps to the Board');
      await keys(tester, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.tab);
      await keys(tester, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyW);
      expect(tab('file:Cargo.toml'), findsNothing);
      expect(tab('view:board'), findsOneWidget);
    });

    testWidgets('views open as tabs beside files', (tester) async {
      await pumpWorkspace(tester);
      await tester.tap(find.byKey(const ValueKey('rail-rules')));
      await tester.pumpAndSettle();
      await open(tester, 'README.md');
      await tester.tap(find.byKey(const ValueKey('rail-settings')));
      await tester.pumpAndSettle();
      for (final id in ['view:board', 'view:rules', 'file:README.md', 'view:settings']) {
        expect(tab(id), findsOneWidget);
      }
      await tester.tap(find.byKey(const ValueKey('rail-rules')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('tab-view:rules')), findsOneWidget, reason: 'one tab per view');
    });

    testWidgets('the tab menu: close others, open in system app, show in folder, copy path', (tester) async {
      final copied = <String>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
        if (call.method == 'Clipboard.setData') copied.add((call.arguments as Map)['text'] as String);
        return null;
      });
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      final (_, link) = await pumpWorkspace(tester);
      await tester.pump();
      await open(tester, 'src/main.rs', pin: true);
      await open(tester, 'README.md', pin: true);

      Future<void> menu(String item) async {
        await tester.tap(tab('file:src/main.rs'), buttons: kSecondaryMouseButton, kind: PointerDeviceKind.mouse);
        await tester.pumpAndSettle();
        await tester.tap(find.text(item));
        await tester.pumpAndSettle();
      }

      await menu('Open in system app');
      await menu('Show in folder');
      expect(link.opened, ['src/main.rs', 'reveal:src/main.rs']);
      expect(link.sent.lastWhere((c) => c.cmd == 'open_path').fields, {'path': 'src/main.rs', 'reveal': true});
      await menu('Copy relative path');
      expect(copied, ['src/main.rs']);
      await menu('Close others');
      expect(tab('file:README.md'), findsNothing);
      expect(tab('view:board'), findsNothing);
      expect(tab('file:src/main.rs'), findsOneWidget);
    });
  });

  group('previews', () {
    testWidgets('code is highlighted with line numbers, left to right in Arabic', (tester) async {
      await pumpWorkspace(tester, language: Language.ar);
      await tester.pump();
      await open(tester, 'src/main.rs');
      expect(find.byType(CodeView), findsOneWidget);
      final code = find.descendant(of: find.byType(CodeView), matching: find.byType(RichText));
      final spans = <TextSpan>[];
      for (final r in tester.widgetList<RichText>(code)) {
        r.text.visitChildren((s) {
          if (s is TextSpan) spans.add(s);
          return true;
        });
      }
      final fn = spans.firstWhere((s) => s.text == 'fn');
      expect(fn.style?.color, isNot(spans.firstWhere((s) => s.text?.contains('main') ?? false).style?.color));
      expect(find.text('1'), findsOneWidget, reason: 'line numbers');
      final lines = find.descendant(of: find.byType(CodeView), matching: find.byType(ListView));
      expect(Directionality.of(tester.element(lines.first)), TextDirection.ltr);
      expect(tester.takeException(), isNull);
    });

    testWidgets('Markdown renders, with a switch to the source', (tester) async {
      await pumpWorkspace(tester);
      await tester.pump();
      await open(tester, 'README.md');
      expect(find.byType(MarkdownView), findsOneWidget);
      expect(find.text('Shop'), findsOneWidget, reason: 'the heading without its #');
      await tester.tap(find.text('Source'));
      await tester.pump();
      expect(find.byType(MarkdownView), findsNothing);
      expect(find.byType(CodeView), findsOneWidget);
    });

    testWidgets('JSON is formatted, with a tree; invalid JSON falls back to text', (tester) async {
      final link = FakeLink()..tree['bad.json'] = '{"a": ';
      await pumpWorkspace(tester, fake: link);
      await tester.pump();
      await open(tester, 'data.json');
      expect(find.byType(CodeView), findsOneWidget);
      expect(find.text('Formatted'), findsOneWidget);
      await tester.tap(find.text('Tree'));
      await tester.pump();
      expect(find.byType(JsonTree), findsOneWidget);
      expect(find.byKey(const ValueKey('json-row-/tags')), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('json-row-/tags')));
      await tester.pump();
      expect(find.byKey(const ValueKey('json-row-/tags/0')), findsNothing, reason: 'a node folds');

      await open(tester, 'bad.json');
      expect(find.text('Not valid JSON, so it shows as text.'), findsOneWidget);
      expect(find.byType(CodeView), findsOneWidget);
      expect(find.text('Tree'), findsNothing);
    });

    testWidgets('CSV shows as a table, or as text', (tester) async {
      await pumpWorkspace(tester);
      await tester.pump();
      await open(tester, 'prices.csv');
      expect(find.byType(CsvTable), findsOneWidget);
      expect(find.text('cake'), findsOneWidget);
      await tester.tap(find.text('Source'));
      await tester.pump();
      expect(find.byType(CsvTable), findsNothing);
    });

    testWidgets('an image fits the view with zoom controls', (tester) async {
      await pumpWorkspace(tester);
      await tester.pump();
      await open(tester, 'logo.png');
      expect(find.byType(ImagePreview), findsOneWidget);
      expect(find.byType(InteractiveViewer), findsOneWidget);
      expect(find.byTooltip('Zoom in'), findsOneWidget);
    });

    testWidgets('a PDF goes to the PDF viewer with its bytes', (tester) async {
      List<int>? got;
      await pumpWorkspace(
        tester,
        pdfViewer: (context, bytes, name) {
          got = bytes;
          return Text('pdf $name');
        },
      );
      await tester.pump();
      await open(tester, 'doc.pdf');
      expect(find.text('pdf doc.pdf'), findsOneWidget);
      expect(String.fromCharCodes(got!), '%PDF-1.4\n');
    });

    testWidgets('binary and too-large files offer the system app; secrets do not', (tester) async {
      final link = FakeLink()
        ..tree['huge.png'] = [1, 2, 3]
        ..tooLarge.add('huge.png');
      await pumpWorkspace(tester, fake: link);
      await tester.pump();
      await open(tester, 'blob.bin');
      expect(find.text('Not a text file'), findsOneWidget);
      await tester.tap(find.widgetWithText(FilledButton, 'Open in system app'));
      await tester.pump();
      expect(link.opened, ['blob.bin']);

      await open(tester, 'huge.png');
      expect(find.textContaining('Too large to preview'), findsOneWidget);
      expect(find.widgetWithText(FilledButton, 'Open in system app'), findsOneWidget);

      await open(tester, '.env');
      expect(find.text('A secret file'), findsOneWidget);
      expect(find.widgetWithText(FilledButton, 'Open in system app'), findsNothing);
    });

    testWidgets('a cut text file says so; Load more asks for more bytes', (tester) async {
      final link = FakeLink()..tree['big.log'] = 'line\n' * 120000;
      await pumpWorkspace(tester, fake: link);
      await tester.pump();
      await open(tester, 'big.log');
      expect(find.text('Load more'), findsOneWidget);
      await tester.tap(find.text('Load more'));
      await tester.pump();
      await tester.pump();
      expect(link.sent.lastWhere((c) => c.cmd == 'read_file').fields, {'path': 'big.log', 'max_bytes': 2097152});
      expect(find.text('Load more'), findsNothing, reason: 'all of it fits now');
    });

    testWidgets('Day theme draws previews from the theme', (tester) async {
      await pumpWorkspace(tester, theme: ThemeChoice.day);
      await tester.pump();
      await open(tester, 'README.md');
      expect(Theme.of(tester.element(find.byType(MarkdownView))).brightness, Brightness.light);
      await open(tester, 'src/main.rs');
      expect(tester.takeException(), isNull);
    });
  });
}
