import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/state/attach_paths.dart';
import 'package:nasaq_desktop/state/draft.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/attachments.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'attachments_test.dart' show FakeClipboard, paste;
import 'chat_view_test.dart' show project;
import 'fake_link.dart';

/// A disk of [files] (path → size) and [folders], for [filePathsIn] and [attachProblem].
PathStat Function(String) disk(Map<String, int> files, [Set<String> folders = const {}]) => (p) {
  if (files.containsKey(p)) return (type: FileSystemEntityType.file, size: files[p]!);
  if (folders.contains(p)) return (type: FileSystemEntityType.directory, size: 0);
  return (type: FileSystemEntityType.notFound, size: -1);
};

/// A project folder with `shot.png`, `docs/spec.pdf`, `a b.txt` and a `data` folder, deleted
/// after the test.
Directory projectFolder() {
  final dir = Directory.systemTemp.createTempSync('nasaq-attach-');
  addTearDown(() => dir.deleteSync(recursive: true));
  File('${dir.path}/shot.png').writeAsBytesSync([0x89, 0x50, 0x4E, 0x47, 0, 0]);
  Directory('${dir.path}/docs').createSync();
  File('${dir.path}/docs/spec.pdf').writeAsStringSync('%PDF-1.7');
  File('${dir.path}/a b.txt').writeAsStringSync('notes');
  Directory('${dir.path}/data').createSync();
  return dir;
}

String sep() => Platform.pathSeparator;

Future<(WorkspaceSession, FakeLink)> pumpIn(WidgetTester tester, String folder, FakeClipboard clip) async {
  tester.view.physicalSize = const Size(1600, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = FakeLink();
  final session = WorkspaceSession(projectName: 'shop', projectPath: folder, connect: () async => link);
  await tester.pumpWidget(
    NasaqApp(
      settings: AppSettings(language: Language.en),
      home: WorkspaceScreen(project: project, session: session, clipboard: clip),
    ),
  );
  await session.start();
  link.emit(readyMessage());
  await tester.pump();
  return (session, link);
}

void main() {
  group('normalizePath', () {
    test('drops quotes and PowerShell\'s & prefix; reads file:// URLs with percent-encoding', () {
      expect(normalizePath(r'"C:\a b.png"', base: r'C:\p', windows: true), r'C:\a b.png');
      expect(normalizePath(r"  'C:\a b.png'  ", base: r'C:\p', windows: true), r'C:\a b.png');
      expect(normalizePath(r"& 'C:\Program Files\x.pdf'", base: r'C:\p', windows: true), r'C:\Program Files\x.pdf');
      expect(normalizePath('file:///C:/Users/me/a%20b.png', base: r'C:\p', windows: true), r'C:\Users\me\a b.png');
      expect(normalizePath('file:///home/me/a%20b.png', base: '/p', windows: false), '/home/me/a b.png');
      expect(normalizePath('"file:///home/me/%D8%B5.pdf"', base: '/p', windows: false), '/home/me/ص.pdf');
      expect(normalizePath(r'\\server\share\r.pdf', base: r'C:\p', windows: true), r'\\server\share\r.pdf');
    });

    test('~/ is the home folder; a relative path is from the project', () {
      expect(
        normalizePath('~/Downloads/x.png', base: '/p', home: '/home/me', windows: false),
        '/home/me/Downloads/x.png',
      );
      expect(
        normalizePath(r'~\Downloads\x.png', base: r'C:\p', home: r'C:\Users\me', windows: true),
        r'C:\Users\me\Downloads\x.png',
      );
      expect(normalizePath('docs/spec.pdf', base: '/p', windows: false), '/p/docs/spec.pdf');
      expect(normalizePath('./docs/spec.pdf', base: r'C:\p\', windows: true), r'C:\p\docs\spec.pdf');
      expect(normalizePath('  ', base: '/p', windows: false), isNull);
      expect(normalizePath('""', base: '/p', windows: false), isNull);
      expect(normalizePath('~/x', base: '/p', windows: false), isNull, reason: 'no home known');
    });
  });

  group('filePathsIn', () {
    final files = disk(
      {
        '/home/me/a b.png': 10,
        '/home/me/r.pdf': 20,
        '/p/docs/spec.pdf': 30,
        r'C:\Users\me\shot.png': 40,
        r'C:\Users\me\report.pdf': 50,
      },
      {'/p/docs'},
    );

    test('several lines of paths, quoted or not, give their files once each', () {
      expect(
        filePathsIn(
          '"/home/me/a b.png"\r\n/home/me/r.pdf\n\nfile:///home/me/r.pdf\n',
          base: '/p',
          windows: false,
          stat: files,
        ),
        ['/home/me/a b.png', '/home/me/r.pdf'],
      );
      expect(
        filePathsIn(
          "& 'C:\\Users\\me\\shot.png'\n\"C:\\Users\\me\\report.pdf\"",
          base: r'C:\p',
          windows: true,
          stat: files,
        ),
        [r'C:\Users\me\shot.png', r'C:\Users\me\report.pdf'],
      );
      expect(filePathsIn('docs/spec.pdf', base: '/p', windows: false, stat: files), ['/p/docs/spec.pdf']);
      expect(filePathsIn(r'/home/me/a\ b.png', base: '/p', windows: false, stat: files), ['/home/me/a b.png']);
    });

    test('text that is not only existing files stays text', () {
      expect(filePathsIn('/home/me/missing.png', base: '/p', windows: false, stat: files), isNull);
      expect(filePathsIn('/home/me/r.pdf\nand explain it', base: '/p', windows: false, stat: files), isNull);
      expect(filePathsIn('fix the login bug', base: '/p', windows: false, stat: files), isNull);
      expect(
        filePathsIn('docs', base: '/p', windows: false, stat: files),
        isNull,
        reason: 'a folder',
      );
      expect(filePathsIn('https://example.com/a.png', base: '/p', windows: false, stat: files), isNull);
      expect(filePathsIn('\n  \n', base: '/p', windows: false, stat: files), isNull);
    });

    test('reads the real disk, relative to the project', () {
      final dir = projectFolder();
      final s = sep();
      expect(filePathsIn('shot.png\ndocs/spec.pdf', base: dir.path), [
        '${dir.path}${s}shot.png',
        '${dir.path}${s}docs${s}spec.pdf',
      ]);
      expect(filePathsIn('"${dir.path}${s}a b.txt"', base: '/elsewhere'), ['${dir.path}${s}a b.txt']);
      expect(filePathsIn(Uri.file('${dir.path}${s}a b.txt').toString(), base: '/elsewhere'), [
        '${dir.path}${s}a b.txt',
      ]);
      expect(filePathsIn('data', base: dir.path), isNull);
      expect(filePathsIn('nope.png', base: dir.path), isNull);
    });
  });

  test('attachProblem: missing, a folder, over 200 MB', () {
    final st = disk({'/a.png': 1024, '/big.iso': maxAttachmentBytes + 1, '/max.bin': maxAttachmentBytes}, {'/d'});
    expect(attachProblem('/a.png', stat: st), isNull);
    expect(attachProblem('/max.bin', stat: st), isNull);
    expect(attachProblem('/big.iso', stat: st), PathProblem.tooLarge);
    expect(attachProblem('/d', stat: st), PathProblem.folder);
    expect(attachProblem('/none', stat: st), PathProblem.missing);
  });

  test('a file:// URL handed over by a file manager attaches as its path', () {
    final dir = projectFolder();
    final path = '${dir.path}${sep()}a b.txt';
    final d = Draft()..addPaths([Uri.file(path).toString()]);
    expect(d.paths, [path]);
    expect((d.parts.single as FilePart).bytes, 5);
  });

  group('the chat composer', () {
    testWidgets('pasted paths attach as chips and go out as {"path"}; other text stays text', (tester) async {
      final dir = projectFolder();
      final clip = FakeClipboard();
      final (_, link) = await pumpIn(tester, dir.path, clip);
      await tester.tap(find.byType(TextField).last);

      final outside = Directory.systemTemp.createTempSync('nasaq-outside-');
      addTearDown(() => outside.deleteSync(recursive: true));
      final pdf = File('${outside.path}${sep()}report final.pdf')..writeAsStringSync('%PDF');
      clip.copied = '"${pdf.path}"\nshot.png\n${Uri.file('${dir.path}${sep()}a b.txt')}';
      await paste(tester);
      expect(find.text('report final.pdf'), findsOneWidget);
      expect(find.text('shot.png'), findsOneWidget);
      expect(find.text('a b.txt'), findsOneWidget);
      expect(tester.widget<TextField>(find.byType(TextField).last).controller!.text, isEmpty);

      clip.copied = 'missing.png';
      await paste(tester);
      expect(find.text('missing.png'), findsOneWidget, reason: 'not a file: pasted as text');
      expect(find.byType(AttachmentChip), findsNWidgets(3));

      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      final sent = link.sent.lastWhere((c) => c.cmd == 'send');
      expect(sent.fields['text'], 'missing.png');
      expect(sent.fields['attachments'], [
        {'path': pdf.path},
        {'path': '${dir.path}${sep()}shot.png'},
        {'path': '${dir.path}${sep()}a b.txt'},
      ]);
    });

    testWidgets('a typed path becomes a chip on Enter instead of being sent', (tester) async {
      final dir = projectFolder();
      final (_, link) = await pumpIn(tester, dir.path, FakeClipboard());
      // Typed: the last key makes it a file's path, so nothing attaches until Enter.
      await tester.enterText(find.byType(TextField).last, 'docs/spec.pd');
      await tester.enterText(find.byType(TextField).last, 'docs/spec.pdf');
      await tester.pump();
      expect(find.text('spec.pdf'), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      expect(find.text('spec.pdf'), findsOneWidget);
      expect(link.sent.where((c) => c.cmd == 'send'), isEmpty, reason: 'the message is written next');

      await tester.enterText(find.byType(TextField).last, 'summarise this');
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      final sent = link.sent.lastWhere((c) => c.cmd == 'send');
      expect(sent.fields['text'], 'summarise this');
      expect(sent.fields['attachments'], [
        {'path': '${dir.path}${sep()}docs${sep()}spec.pdf'},
      ]);
    });

    testWidgets('text inserted in one go (the context menu\'s Paste) that names a file attaches it', (tester) async {
      final dir = projectFolder();
      await pumpIn(tester, dir.path, FakeClipboard());
      final box = tester.widget<TextField>(find.byType(TextField).last).controller!;
      box.text = 'see ';
      box.value = box.value.copyWith(
        text: 'see ${dir.path}${sep()}shot.png',
        selection: TextSelection.collapsed(offset: 'see ${dir.path}${sep()}shot.png'.length),
      );
      await tester.pump();
      expect(find.text('shot.png'), findsOneWidget);
      expect(box.text, 'see ');
    });

    testWidgets('Attach a file by path: Enter attaches; a missing file or a folder says why', (tester) async {
      final dir = projectFolder();
      await pumpIn(tester, dir.path, FakeClipboard());
      await tester.tap(find.byKey(const ValueKey('attach-by-path')));
      await tester.pumpAndSettle();
      expect(find.text('Attach a file by path'), findsWidgets);

      await tester.enterText(find.byKey(const ValueKey('attach-path')), 'nope.pdf');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      expect(find.text('There is no file at this path.'), findsOneWidget);

      await tester.enterText(find.byKey(const ValueKey('attach-path')), 'data');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      expect(find.text('This is a folder. Attach the files in it instead.'), findsOneWidget);

      await tester.enterText(find.byKey(const ValueKey('attach-path')), '& "${dir.path}${sep()}shot.png"');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('attach-path')), findsNothing, reason: 'closed');
      expect(find.text('shot.png'), findsOneWidget);
    });
  });

  testWidgets('the by-path dialog refuses a file over 200 MB', (tester) async {
    final draft = Draft();
    await tester.pumpWidget(
      NasaqApp(
        settings: AppSettings(language: Language.en),
        home: Scaffold(
          body: AttachPathDialog(
            draft: draft,
            base: Platform.isWindows ? r'C:\p' : '/p',
            stat: disk({Platform.isWindows ? r'C:\p\disk.iso' : '/p/disk.iso': 300 * 1024 * 1024}),
          ),
        ),
      ),
    );
    await tester.enterText(find.byKey(const ValueKey('attach-path')), 'disk.iso');
    await tester.tap(find.byKey(const ValueKey('attach-path-go')));
    await tester.pump();
    expect(find.text('This file is 300.0 MB. Files can be up to 200 MB.'), findsOneWidget);
    expect(draft.isEmpty, isTrue);
  });

  testWidgets('the request composer attaches by path too, by paste and by its button', (tester) async {
    final dir = projectFolder();
    final clip = FakeClipboard()..copied = '${dir.path}${sep()}docs${sep()}spec.pdf';
    final (_, link) = await pumpIn(tester, dir.path, clip);
    link.intake.seed();
    await tester.tap(find.byKey(const ValueKey('rail-requests')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('new-request')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('request-text')));
    await paste(tester);
    expect(find.text('spec.pdf'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('request-attach-by-path')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const ValueKey('attach-path')), 'shot.png');
    await tester.tap(find.byKey(const ValueKey('attach-path-go')));
    await tester.pumpAndSettle();
    expect(find.text('shot.png'), findsOneWidget);
  });
}
