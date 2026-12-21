import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_link.dart';

Future<(WorkspaceSession, FakeLink)> openBoard(
  WidgetTester tester, {
  Language language = Language.en,
  FakeLink? fake,
}) async {
  tester.view.physicalSize = const Size(1600, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? FakeLink();
  final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  await tester.pumpWidget(
    NasaqApp(
      settings: AppSettings(language: language),
      home: WorkspaceScreen(project: project, session: session),
    ),
  );
  await session.start();
  link.emit(readyMessage());
  await tester.pump();
  await tester.tap(find.byKey(const ValueKey('rail-board')));
  await tester.pump();
  await tester.pump();
  return (session, link);
}

Finder node(String id) => find.byKey(ValueKey('stage-$id'));

void main() {
  testWidgets('the board shows the stages from list_stages, in order, and the layout from get_layout', (tester) async {
    final (_, link) = await openBoard(tester);
    final cmds = link.sent.map((c) => c.cmd);
    expect(cmds, containsAll(['list_stages', 'get_layout']));
    expect(find.text('Test stage'), findsOneWidget);
    expect(find.text('Intake'), findsOneWidget);
    expect(find.descendant(of: node('plan'), matching: find.text('Plan')), findsOneWidget);
    expect(find.text('Not built yet'), findsNWidgets(4), reason: 'unavailable stages are labelled');
    expect(find.text('Not run yet'), findsOneWidget);
    expect(find.text('G1'), findsOneWidget);
    expect(find.byKey(const ValueKey('board-minimap')), findsOneWidget);
    // Pipeline order: left to right.
    expect(tester.getTopLeft(node('dummy')).dx, lessThan(tester.getTopLeft(node('intake')).dx));
    expect(tester.getTopLeft(node('intake')).dx, lessThan(tester.getTopLeft(node('plan')).dx));
  });

  testWidgets('saved positions from get_layout place the nodes', (tester) async {
    final link = FakeLink()
      ..layout = {
        'schema': 1,
        'nodes': {
          'plan': {'x': 0, 'y': 400},
        },
        'viewport': {'x': 0, 'y': 0, 'zoom': 1},
      };
    await openBoard(tester, fake: link);
    expect(tester.getTopLeft(node('plan')).dx, lessThan(tester.getTopLeft(node('dummy')).dx));
    expect(tester.getTopLeft(node('plan')).dy - tester.getTopLeft(node('dummy')).dy, closeTo(280, 1));
  });

  testWidgets('Run test stage sends run_stage dummy; stage messages update the node live', (tester) async {
    final (session, link) = await openBoard(tester);
    await tester.tap(find.text('Run test stage'));
    await tester.pump();
    expect(link.sent.last.cmd, 'run_stage');
    expect(link.sent.last.fields['stage'], 'dummy');

    link.emitJson({'type': 'stage_started', 'run': 'run-1', 'stage': 'dummy'});
    link.emitJson({
      'type': 'stage_progress',
      'run': 'run-1',
      'stage': 'dummy',
      'step': 2,
      'total': 4,
      'message': 'Checking the folder',
    });
    await tester.pump();
    expect(find.text('Running'), findsOneWidget);
    expect(find.text('Step 2 of 4'), findsOneWidget);
    expect(find.text('Checking the folder'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsOneWidget);
    final run = tester.widget<FilledButton>(
      find.ancestor(of: find.text('Run test stage'), matching: find.byType(FilledButton)),
    );
    expect(run.onPressed, isNull, reason: 'one stage run at a time');

    link.emitJson({
      'type': 'stage_finished',
      'run': 'run-1',
      'stage': 'dummy',
      'outcome': 'done',
      'artifacts': ['.nasaq/runs/run-1/dummy.json'],
    });
    await tester.pump();
    expect(find.text('Done'), findsOneWidget);
    expect(find.text('Running'), findsNothing);
    expect(session.stageRuns['dummy']!.status, StageStatus.done);
    final again = tester.widget<FilledButton>(
      find.ancestor(of: find.text('Run test stage'), matching: find.byType(FilledButton)),
    );
    expect(again.onPressed, isNotNull);
  });

  testWidgets('a failed run shows Failed; needs_input shows Needs input', (tester) async {
    final (_, link) = await openBoard(tester);
    link.emitJson({'type': 'stage_finished', 'run': 'r1', 'stage': 'dummy', 'outcome': 'failed', 'error': 'boom'});
    await tester.pump();
    expect(find.text('Failed'), findsOneWidget);
    link.emitJson({
      'type': 'stage_finished',
      'run': 'r2',
      'stage': 'dummy',
      'outcome': 'needs_input',
      'questions': ['Which folder?'],
    });
    await tester.pump();
    expect(find.text('Needs input'), findsOneWidget);
  });

  testWidgets('dragging a node saves the layout after a pause', (tester) async {
    final (session, link) = await openBoard(tester);
    final before = tester.getTopLeft(node('dummy'));
    await tester.drag(node('dummy'), const Offset(160, 90));
    await tester.pump();
    expect(tester.getTopLeft(node('dummy')).dx, greaterThan(before.dx + 100));
    expect(link.sent.where((c) => c.cmd == 'save_layout'), isEmpty, reason: 'saving is debounced');

    await tester.pump(WorkspaceSession.layoutSaveDelay + const Duration(milliseconds: 50));
    final save = link.sent.lastWhere((c) => c.cmd == 'save_layout');
    final saved = CanvasLayout.fromJson((save.fields['layout'] as Map).cast<String, dynamic>());
    expect(saved.nodes['dummy']!.x, greaterThan(64 + 100));
    expect(saved.nodes['dummy']!.y, greaterThan(120 + 50));
    expect(link.layout['nodes'], contains('dummy'), reason: 'the engine stored it');
    expect(session.layout!.nodes['dummy'], saved.nodes['dummy']);
  });

  testWidgets('selecting a node shows its details in the inspector', (tester) async {
    final (session, link) = await openBoard(tester);
    link.emitJson({
      'type': 'stage_finished',
      'run': 'run-9',
      'stage': 'dummy',
      'outcome': 'done',
      'artifacts': ['.nasaq/runs/run-9/dummy.json'],
    });
    await tester.pump();
    expect(find.text('Consumes'), findsNothing, reason: 'the sidebar shows the chat until a stage is picked');
    await tester.tap(node('dummy'));
    await tester.pump();
    expect(session.selectedStage, 'dummy');
    expect(find.byKey(const ValueKey('panel-inspector')), findsOneWidget);
    expect(find.text('Consumes'), findsOneWidget);
    expect(find.text('request'), findsOneWidget);
    expect(find.text('dummy.json'), findsOneWidget);
    expect(find.text('No gate'), findsOneWidget);
    expect(find.text('Run run-9'), findsOneWidget);
    expect(find.text('.nasaq/runs/run-9/dummy.json'), findsOneWidget);

    await tester.tap(node('plan'));
    await tester.pump();
    expect(find.text('Gate G1 after this stage'), findsOneWidget);
    expect(find.text('Not run since the app opened.'), findsOneWidget);
  });

  testWidgets('in Arabic the labels are Arabic and the canvas stays left to right', (tester) async {
    await openBoard(tester, language: Language.ar);
    expect(find.text('تشغيل مرحلة الاختبار'), findsOneWidget);
    expect(find.text('لم تُبنَ بعد'), findsNWidgets(4));
    expect(Directionality.of(tester.element(node('dummy'))), TextDirection.ltr);
    expect(Directionality.of(tester.element(find.text('لم تُبنَ بعد').first)), TextDirection.rtl);
    expect(tester.getTopLeft(node('dummy')).dx, lessThan(tester.getTopLeft(node('plan')).dx));
  });

  testWidgets('Day theme renders the board too', (tester) async {
    tester.view.physicalSize = const Size(1600, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final link = FakeLink();
    final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
    await tester.pumpWidget(
      NasaqApp(
        settings: AppSettings(language: Language.en)..theme = ThemeChoice.day,
        home: WorkspaceScreen(project: project, session: session),
      ),
    );
    await session.start();
    link.emit(readyMessage());
    await tester.pump();
    await tester.tap(find.byKey(const ValueKey('rail-board')));
    await tester.pump();
    await tester.pump();
    expect(Theme.of(tester.element(node('dummy'))).brightness, Brightness.light);
    expect(tester.takeException(), isNull);
  });
}
