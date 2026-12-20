import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/projects/projects_screen.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show pumpWorkspace;
import 'fake_link.dart';

const rulesList = {
  'type': 'rules',
  'items': [
    {'kind': 'instructions', 'name': 'NASAQ.md', 'path': '/tmp/shop/NASAQ.md', 'exists': true},
    {'kind': 'policy', 'name': '.nasaq/policy.toml', 'path': '/tmp/shop/.nasaq/policy.toml', 'exists': false},
    {'kind': 'project', 'name': '.nasaq/project.toml', 'path': '/tmp/shop/.nasaq/project.toml', 'exists': true},
  ],
};

Future<(WorkspaceSession, FakeLink)> openRules(WidgetTester tester) async {
  final (session, link) = await pumpWorkspace(tester);
  await tester.tap(find.text('Rules'));
  await tester.pump();
  link.emitJson(rulesList);
  await tester.pump();
  return (session, link);
}

void main() {
  group('Rules through the engine', () {
    testWidgets('opening a file sends read_rule and shows its text; Save sends write_rule', (tester) async {
      final (_, link) = await openRules(tester);
      link.files['NASAQ.md'] = '# Rules for shop\n';
      await tester.tap(find.text('NASAQ.md'));
      await tester.pumpAndSettle();
      expect(link.sent.last.cmd, 'read_rule');
      expect(link.sent.last.fields['name'], 'NASAQ.md');
      expect(find.text('# Rules for shop\n'), findsOneWidget);

      await tester.enterText(find.byType(TextField).last, '# Rules for shop\n- Test: cargo test\n');
      await tester.pump();
      expect(find.text('Unsaved changes'), findsOneWidget);
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      final write = link.sent.lastWhere((c) => c.cmd == 'write_rule');
      expect(write.fields, {'name': 'NASAQ.md', 'text': '# Rules for shop\n- Test: cargo test\n'});
      expect(link.files['NASAQ.md'], '# Rules for shop\n- Test: cargo test\n');
      expect(find.text('Unsaved changes'), findsNothing);
      expect(link.sent.last.cmd, 'list_rules', reason: 'the list is refreshed after a save');
    });

    testWidgets('Create asks the engine for its starter (write_rule create: true), then reads it', (tester) async {
      final (_, link) = await openRules(tester);
      await tester.tap(find.text('Create'));
      await tester.pumpAndSettle();
      final create = link.sent.firstWhere((c) => c.cmd == 'write_rule');
      expect(create.fields, {'name': '.nasaq/policy.toml', 'create': true});
      expect(link.sent.last.cmd, 'read_rule');
      expect(find.text('starter for .nasaq/policy.toml\n'), findsOneWidget);
    });

    testWidgets('a policy problem from write_rule shows inline and nothing is saved', (tester) async {
      final (_, link) = await openRules(tester);
      link.files['.nasaq/policy.toml'] = '[defaults]\n';
      link.emitJson({
        'type': 'rules',
        'items': [
          {'kind': 'policy', 'name': '.nasaq/policy.toml', 'path': '/tmp/shop/.nasaq/policy.toml', 'exists': true},
        ],
      });
      await tester.pump();
      link.policyProblem = (t) => t.contains('alow') ? 'line 2: unknown table [[alow]]' : null;
      await tester.tap(find.text('.nasaq/policy.toml'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField).last, '[defaults]\n[[alow]]\n');
      await tester.pump();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(find.text('line 2: unknown table [[alow]]'), findsOneWidget);
      expect(find.text('Unsaved changes'), findsOneWidget);
      expect(link.files['.nasaq/policy.toml'], '[defaults]\n');
    });

    testWidgets('the project file is read only, as the engine says', (tester) async {
      final (_, link) = await openRules(tester);
      link.files['.nasaq/project.toml'] = 'id = "shop-1"\n';
      await tester.tap(find.text('.nasaq/project.toml'));
      await tester.pumpAndSettle();
      expect(find.text('Managed by NASAQ: read only here.'), findsOneWidget);
      expect(find.text('Save'), findsNothing);
    });
  });

  group('live Activity', () {
    testWidgets('history from events, then pushed events; leaving unsubscribes', (tester) async {
      final (session, link) = await pumpWorkspace(tester);
      link.record('request.started', {'text': 'add a README'});
      await tester.tap(find.text('Activity'));
      await tester.pump();
      await tester.pump();
      expect(link.sent.map((c) => c.cmd), containsAllInOrder(['events', 'subscribe_events']));
      expect(find.text('request.started'), findsWidgets);
      expect(find.text('Live'), findsOneWidget);

      link.record('stage.finished', {'outcome': 'done'});
      await tester.pump();
      expect(find.text('stage.finished'), findsWidgets, reason: 'pushed without polling');
      expect(link.sent.where((c) => c.cmd == 'events'), hasLength(1), reason: 'no polling');

      await tester.tap(find.text('Chat'));
      await tester.pump();
      expect(link.sent.last.cmd, isNot('subscribe_events'));
      expect(link.sent.map((c) => c.cmd), contains('unsubscribe_events'));
      expect(session.eventsLive, isFalse);
    });
  });

  group('in-app notices', () {
    testWidgets('an approval while on another tab shows a toast that opens Chat', (tester) async {
      final (_, link) = await pumpWorkspace(tester);
      await tester.tap(find.text('Skills'));
      await tester.pump();
      link.emitJson({'type': 'request_started', 'conversation': 'c1', 'text': 'add a README'});
      link.emitJson({'type': 'approval', 'id': 'a1', 'tool': 'fs_write', 'subject': 'README.md', 'reason': 'x'});
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.text('NASAQ needs your approval: fs_write README.md'), findsOneWidget);
      await tester.tap(find.text('Open chat'));
      await tester.pumpAndSettle();
      expect(find.text("Yes, don't ask again this session"), findsOneWidget, reason: 'Chat shows the approval');
      expect(find.text('NASAQ needs your approval: fs_write README.md'), findsNothing);
    });

    testWidgets('no toast for an approval when Chat is showing', (tester) async {
      final (_, link) = await pumpWorkspace(tester);
      link.emitJson({'type': 'request_started', 'conversation': 'c1', 'text': 'x'});
      link.emitJson({'type': 'approval', 'id': 'a1', 'tool': 'fs_write', 'subject': 'README.md', 'reason': 'x'});
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byType(SnackBar), findsNothing);
    });

    testWidgets('a finished request toasts on other tabs; a finished stage run opens the Board', (tester) async {
      final (_, link) = await pumpWorkspace(tester);
      await tester.tap(find.text('Settings'));
      await tester.pump();
      link.emitJson({'type': 'request_started', 'conversation': 'c1', 'text': 'x'});
      link.emitJson({
        'type': 'request_finished',
        'outcome': 'completed',
        'input_tokens': 1,
        'output_tokens': 1,
        'ms': 10,
      });
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.text('Request finished'), findsOneWidget);
      expect(find.text('Open chat'), findsOneWidget);

      link.emitJson({'type': 'stage_finished', 'run': 'r1', 'stage': 'dummy', 'outcome': 'failed', 'error': 'boom'});
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.text('dummy: Failed'), findsOneWidget);
      expect(find.text('Request finished'), findsNothing, reason: 'the newest alert replaces the older toast');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Open board'));
      await tester.pump();
      await tester.pump();
      expect(find.text('Run test stage'), findsOneWidget);
      expect(find.text('Failed'), findsOneWidget, reason: 'the node shows the failed run');
    });

    testWidgets('a stage that finishes while the Board is open needs no toast', (tester) async {
      final (_, link) = await pumpWorkspace(tester);
      await tester.tap(find.text('Board'));
      await tester.pump();
      await tester.pump();
      link.emitJson({'type': 'stage_finished', 'run': 'r1', 'stage': 'dummy', 'outcome': 'done'});
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byType(SnackBar), findsNothing);
      expect(find.text('Done'), findsOneWidget);
    });
  });

  group('folder picker', () {
    Future<void> showDialogWith(WidgetTester tester, Widget dialog) async {
      await tester.pumpWidget(
        NasaqApp(
          settings: AppSettings(language: Language.en),
          home: Builder(
            builder: (context) => Scaffold(
              body: TextButton(
                onPressed: () => showDialog<Object?>(context: context, builder: (_) => dialog),
                child: const Text('show'),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.text('show'));
      await tester.pumpAndSettle();
    }

    testWidgets('Open folder: Choose… fills the path from the folder dialog; typing still works', (tester) async {
      String? confirm;
      await showDialogWith(
        tester,
        OpenFolderDialog(
          pickDirectory: (label) async {
            confirm = label;
            return '/home/me/code/shop';
          },
        ),
      );
      await tester.enterText(find.byType(TextField), '/typed/path');
      expect(find.text('/typed/path'), findsOneWidget);
      await tester.tap(find.text('Choose…'));
      await tester.pumpAndSettle();
      expect(confirm, 'Use this folder');
      expect(find.text('/home/me/code/shop'), findsOneWidget);
    });

    testWidgets('Create project: Choose… fills Create inside; cancelling the dialog keeps the text', (tester) async {
      String? next = '/home/me/projects';
      await showDialogWith(tester, CreateProjectDialog(pickDirectory: (_) async => next));
      await tester.tap(find.text('Choose…'));
      await tester.pumpAndSettle();
      expect(find.text('/home/me/projects'), findsOneWidget);
      next = null;
      await tester.tap(find.text('Choose…'));
      await tester.pumpAndSettle();
      expect(find.text('/home/me/projects'), findsOneWidget);
    });
  });

  test('workspace tabs put Board, then Roles, between Chat and Activity', () {
    expect(WorkspaceTab.values.take(4), [
      WorkspaceTab.chat,
      WorkspaceTab.board,
      WorkspaceTab.roles,
      WorkspaceTab.activity,
    ]);
  });
}
