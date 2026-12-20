import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/projects_cli.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/preview/media_view.dart' show PdfViewerBuilder;
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'fake_link.dart';

const project = Project(id: 'shop-1', name: 'shop', path: '/tmp/shop', createdUnix: 0, lastOpenedUnix: 0, exists: true);

Future<(WorkspaceSession, FakeLink)> pumpWorkspace(
  WidgetTester tester, {
  Language language = Language.en,
  ThemeChoice theme = ThemeChoice.night,
  FakeLink? fake,
  Size size = const Size(1400, 900),
  PdfViewerBuilder? pdfViewer,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? FakeLink();
  final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  await tester.pumpWidget(
    NasaqApp(
      settings: AppSettings(language: language)..theme = theme,
      home: WorkspaceScreen(project: project, session: session, pdfViewer: pdfViewer),
    ),
  );
  await session.start();
  link.emit(readyMessage());
  await tester.pump();
  return (session, link);
}

void main() {
  testWidgets('streams a request, shows a tool step, an approval and the footer', (tester) async {
    final (session, link) = await pumpWorkspace(tester);
    expect(find.text('What should NASAQ do?'), findsOneWidget);

    await tester.enterText(find.byType(TextField).last, 'add a README');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(link.sent.last.cmd, 'send', reason: 'Enter sends');
    expect(link.sent.last.fields['text'], 'add a README');

    link.emitJson({'type': 'request_started', 'conversation': 'c1', 'text': 'add a README'});
    link.emitJson({'type': 'text', 'text': "I'll create **README.md**."});
    link.emitJson({
      'type': 'approval',
      'id': 'a1',
      'tool': 'fs_write',
      'subject': 'README.md',
      'reason': 'writes a file',
    });
    await tester.pump();

    expect(find.text('add a README'), findsOneWidget);
    expect(find.text('Needs you'), findsWidgets);
    expect(find.text("Yes, don't ask again this session"), findsOneWidget);

    await tester.tap(find.text('Yes'));
    await tester.pump();
    expect(link.sent.last.cmd, 'approve');
    expect(link.sent.last.fields['decision'], 'once');

    link.emitJson({'type': 'tool_start', 'id': 't1', 'tool': 'fs_write', 'subject': 'README.md'});
    link.emitJson({
      'type': 'tool_end',
      'id': 't1',
      'tool': 'fs_write',
      'ok': true,
      'output': 'Created README.md (12 lines)',
    });
    link.emitJson({
      'type': 'request_finished',
      'outcome': 'completed',
      'input_tokens': 2400,
      'output_tokens': 180,
      'ms': 12000,
    });
    await tester.pump();

    expect(find.text('Worked 12s'), findsOneWidget);
    expect(find.text('↑ 2.4k ↓ 180'), findsOneWidget);

    await tester.tap(find.text('fs_write').first);
    await tester.pump();
    expect(find.text('Created README.md (12 lines)'), findsOneWidget, reason: 'the inspector shows the output');
    expect(session.selectedTool?.id, 't1');
  });

  testWidgets('Arabic lays the workspace out right to left', (tester) async {
    await pumpWorkspace(tester, language: Language.ar);
    expect(find.text('ماذا تريد من نسق؟'), findsOneWidget);
    final dir = Directionality.of(tester.element(find.text('ماذا تريد من نسق؟')));
    expect(dir, TextDirection.rtl);
  });

  testWidgets('not connected: the provider form sits in the side panel and the tabs still work', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final link = FakeLink();
    final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
    await tester.pumpWidget(
      NasaqApp(
        settings: AppSettings(language: Language.en),
        home: WorkspaceScreen(project: project, session: session),
      ),
    );
    await session.start();
    link.emit(readyMessage(connected: false));
    await tester.pump();
    expect(find.text('Connect a model provider'), findsOneWidget);
    expect(find.text('Connect provider'), findsOneWidget);
    // Skills, settings and files don't need a model: their tabs open while the form waits.
    await tester.tap(find.byKey(const ValueKey('rail-toolchain')));
    await tester.pumpAndSettle();
    expect(find.text('Media'), findsOneWidget, reason: 'the Toolchain view lists the Hiraf');
    expect(find.text('Connect a model provider'), findsOneWidget, reason: 'the form stays in the side panel');
    expect(tester.takeException(), isNull);
  });

  testWidgets('engine exit shows stderr and Restart engine', (tester) async {
    final (_, link) = await pumpWorkspace(tester);
    link.crash(101, ['thread main panicked']);
    await tester.pump();
    await tester.pump();
    expect(find.text('The engine stopped'), findsOneWidget);
    expect(find.text('thread main panicked'), findsOneWidget);
    expect(find.text('Restart engine'), findsWidgets);
  });

  testWidgets('keyboard: Shift+Tab cycles the mode, Ctrl+N starts a conversation, Ctrl+S stops', (tester) async {
    final (session, link) = await pumpWorkspace(tester);
    await tester.tap(find.byType(TextField).last);
    await tester.pump();

    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.pump();
    expect(link.sent.last.cmd, 'set_mode');
    expect(link.sent.last.fields['mode'], 'auto');

    link.emitJson({'type': 'state', 'mode': 'ask', 'busy': true});
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyN);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pump();
    final cmds = link.sent.map((c) => c.cmd).toList();
    expect(cmds, containsAllInOrder(['stop', 'new_conversation']));
    expect(session.items, isEmpty);
  });
}
