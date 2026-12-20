import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/draft.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/chat_rows.dart';
import 'package:nasaq_desktop/ui/workspace/composer.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_link.dart';

/// A clipboard holding whatever the test puts in it.
class FakeClipboard extends ClipboardReader {
  List<String> copiedFiles = const [];
  Uint8List? picture;
  String? copied;

  @override
  Future<List<String>> files() async => copiedFiles;
  @override
  Future<Uint8List?> image() async => picture;
  @override
  Future<String?> text() async => copied;
}

Future<(WorkspaceSession, FakeLink, AppSettings)> pump(WidgetTester tester, FakeClipboard clip) async {
  tester.view.physicalSize = const Size(1400, 900);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = FakeLink();
  final settings = AppSettings(language: Language.en);
  final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  await tester.pumpWidget(
    NasaqApp(
      settings: settings,
      home: WorkspaceScreen(project: project, session: session, clipboard: clip),
    ),
  );
  await session.start();
  link.emit(readyMessage());
  await tester.pump();
  return (session, link, settings);
}

Future<void> paste(WidgetTester tester) async {
  await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
  await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
  await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
  await tester.pumpAndSettle();
}

void main() {
  group('Draft', () {
    test('long pastes become chips; the request text keeps them after what was typed', () {
      expect(Draft.isLong('a\nb\nc'), isFalse);
      expect(Draft.isLong(List.filled(13, 'line').join('\n')), isTrue);
      expect(Draft.isLong('x' * 2001), isTrue);
      final d = Draft()..addPasted('fn main() {}\n');
      expect(d.compose('  explain this  '), 'explain this\n\nfn main() {}');
      expect(d.compose(''), 'fn main() {}');
      expect((d.parts.single as PastedText).lines, 1);
    });

    test('files are listed once, by path; blobs by name', () {
      final d = Draft()..addPaths([r'C:\docs\report.pdf', r'C:\docs\report.pdf', '/home/me/shot.png']);
      expect(d.paths, [r'C:\docs\report.pdf', '/home/me/shot.png']);
      expect([for (final p in d.parts.cast<FilePart>()) p.name], ['report.pdf', 'shot.png']);
    });

    test('image types a model can view are recognised', () {
      expect(imageExtension(Uint8List.fromList([0x89, 0x50, 0x4E, 0x47, 0x0D])), 'png');
      expect(imageExtension(Uint8List.fromList([0xFF, 0xD8, 0xFF, 0xE0])), 'jpg');
      expect(imageExtension(Uint8List.fromList(ascii.encode('RIFF\x00\x00\x00\x00WEBP'))), 'webp');
      expect(
        imageExtension(Uint8List.fromList(ascii.encode('BM..'))),
        isNull,
        reason: 'a clipboard bitmap is converted',
      );
    });
  });

  test('send carries attachments: paths, and base64 content without a file', () {
    final c = EngineCommand.send(
      'read these',
      paths: ['/a/b.pdf'],
      blobs: {
        'shot.png': [1, 2, 3],
      },
    );
    expect(jsonDecode(c.encode()), {
      'cmd': 'send',
      'text': 'read these',
      'attachments': [
        {'path': '/a/b.pdf'},
        {'name': 'shot.png', 'data': 'AQID'},
      ],
    });
    expect(jsonDecode(EngineCommand.send('hi').encode()), {'cmd': 'send', 'text': 'hi'});
  });

  test('a request splits into its text and the engine-listed attachments', () {
    final (:text, :files) = splitAttachments(
      'summarise\n\n<attachments>\n- .nasaq/local/attachments/report.pdf (report.pdf, 2.3 MB)\n'
      '- src/main.py (main.py, 120 B)\n</attachments>',
    );
    expect(text, 'summarise');
    expect(files.map((f) => (f.path, f.name, f.size)), [
      ('.nasaq/local/attachments/report.pdf', 'report.pdf', '2.3 MB'),
      ('src/main.py', 'main.py', '120 B'),
    ]);
    expect(splitAttachments('no files').files, isEmpty);
  });

  testWidgets('Ctrl+V: short text goes in the box, long text becomes "+N lines", files and images attach', (
    tester,
  ) async {
    final clip = FakeClipboard();
    final (_, link, _) = await pump(tester, clip);
    await tester.tap(find.byType(TextField).last);

    clip.copied = 'hello';
    await paste(tester);
    expect(find.text('hello'), findsOneWidget, reason: 'short text is pasted into the box');

    clip.copied = List.generate(464, (i) => 'line $i').join('\n');
    await paste(tester);
    expect(find.text('Pasted text'), findsOneWidget);
    expect(find.text('+464 lines'), findsOneWidget);

    clip
      ..copied = null
      ..copiedFiles = [r'C:\Users\me\Downloads\spec.pdf'];
    await paste(tester);
    expect(find.text('spec.pdf'), findsOneWidget);

    clip
      ..copiedFiles = const []
      ..picture = Uint8List.fromList([0x89, 0x50, 0x4E, 0x47, 0, 0, 0, 0]);
    await paste(tester);
    expect(find.textContaining('pasted-image-'), findsOneWidget);

    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    final sent = link.sent.last;
    expect(sent.cmd, 'send');
    final text = sent.fields['text']! as String;
    expect(text, startsWith('hello\n\nline 0\nline 1'));
    expect(text, endsWith('line 463'));
    final attachments = sent.fields['attachments']! as List;
    expect(attachments.first, {'path': r'C:\Users\me\Downloads\spec.pdf'});
    expect((attachments.last as Map)['name'], startsWith('pasted-image-'));
    expect(find.byType(AttachmentChip), findsNothing, reason: 'sending clears the attachments');
  });

  testWidgets('the x button and Backspace on an empty box remove attachments', (tester) async {
    final clip = FakeClipboard()..copiedFiles = ['/data/a.csv', '/data/b.json'];
    await pump(tester, clip);
    await tester.tap(find.byType(TextField).last);
    await paste(tester);
    expect(find.byType(AttachmentChip), findsNWidgets(2));

    await tester.tap(find.byTooltip('Remove').first);
    await tester.pump();
    expect(find.text('a.csv'), findsNothing);

    await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
    await tester.pump();
    expect(find.byType(AttachmentChip), findsNothing);
  });

  testWidgets('sidebars collapse and resize, and the sizes are kept in settings', (tester) async {
    final (_, _, settings) = await pump(tester, FakeClipboard());
    expect(find.text('FILES'), findsOneWidget);

    await tester.tap(find.byTooltip('Collapse sidebar'));
    await tester.pumpAndSettle();
    expect(settings.railCollapsed, isTrue);
    expect(find.text('FILES'), findsNothing, reason: 'icons only');
    expect(find.byTooltip('Rules'), findsOneWidget);

    await tester.tap(find.byTooltip('Expand sidebar'));
    await tester.pumpAndSettle();
    final handles = find.byType(ResizeHandle);
    expect(handles, findsNWidgets(2), reason: 'one beside each sidebar: files and chat');
    // Past the drag threshold, the rail follows the pointer exactly.
    Future<double> dragBy(Finder handle, double dx, double Function() width) async {
      final g = await tester.startGesture(tester.getCenter(handle));
      await g.moveBy(Offset(dx.sign * 30, 0));
      await tester.pump();
      final before = width();
      await g.moveBy(Offset(dx, 0));
      await g.up();
      await tester.pump();
      return width() - before;
    }

    expect(await dragBy(handles.first, 60, () => settings.railWidth), 60);
    expect(await dragBy(handles.last, -100, () => settings.chatWidth), 100, reason: 'dragging left widens the chat');
    expect(settings.toJson()['rail_width'], settings.railWidth);

    await tester.drag(handles.first, const Offset(-2000, 0));
    await tester.pump();
    expect(settings.railWidth, AppSettings.minRailWidth, reason: 'widths are clamped');
    await tester.pump(const Duration(seconds: 1)); // let the double-click timer expire
  });

  testWidgets('in Arabic the rail is on the right, so dragging its edge left widens it', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final link = FakeLink();
    final settings = AppSettings(language: Language.ar);
    final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
    await tester.pumpWidget(
      NasaqApp(
        settings: settings,
        home: WorkspaceScreen(project: project, session: session),
      ),
    );
    await session.start();
    link.emit(readyMessage());
    await tester.pump();
    final handle = find.byType(ResizeHandle).first;
    expect(tester.getCenter(handle).dx, greaterThan(1000), reason: 'start side is the right in Arabic');
    final g = await tester.startGesture(tester.getCenter(handle));
    await g.moveBy(const Offset(-30, 0));
    await tester.pump();
    final before = settings.railWidth;
    await g.moveBy(const Offset(-50, 0));
    await g.up();
    await tester.pump(const Duration(seconds: 1));
    expect(settings.railWidth - before, 50);
  });

  testWidgets('Rules lists your defaults and the project files with their state', (tester) async {
    final (session, link, _) = await pump(tester, FakeClipboard());
    link.files['NASAQ.md'] = '# shop\n';
    link.files['CLAUDE.md'] = 'x';
    link.defaultFiles['NASAQ.md'] = '# mine\n';
    await tester.tap(find.byKey(const ValueKey('rail-rules')));
    await tester.pumpAndSettle();
    expect(link.sent.map((c) => c.cmd), contains('list_rules'));
    expect(session.rules, hasLength(7));
    expect(find.text('Defaults (all projects)'), findsOneWidget);
    expect(find.text('This project'), findsOneWidget);
    expect(find.byKey(const ValueKey('rule-default-NASAQ.md')), findsOneWidget);
    expect(find.byKey(const ValueKey('rule-default-policy.toml')), findsOneWidget);
    expect(find.byKey(const ValueKey('rule-project-AGENTS.md')), findsNothing, reason: 'shown only when it exists');
    expect(find.byKey(const ValueKey('rule-project-CLAUDE.md')), findsOneWidget);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rule-project-.nasaq/policy.toml')),
        matching: find.text('Inherits defaults'),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(of: find.byKey(const ValueKey('rule-project-NASAQ.md')), matching: find.text('Customised')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: find.byKey(const ValueKey('rule-default-policy.toml')), matching: find.text('Not created')),
      findsOneWidget,
    );
  });
}
