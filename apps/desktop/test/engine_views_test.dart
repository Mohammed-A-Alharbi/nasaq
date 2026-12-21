import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/projects/projects_screen.dart';

import 'chat_view_test.dart' show pumpWorkspace;
import 'fake_link.dart';

Future<(WorkspaceSession, FakeLink)> openRules(WidgetTester tester, {FakeLink? fake}) async {
  final (session, link) = await pumpWorkspace(tester, fake: fake);
  await tester.tap(find.byKey(const ValueKey('rail-rules')));
  await tester.pumpAndSettle();
  return (session, link);
}

Finder rule(String scope, String name) => find.byKey(ValueKey('rule-$scope-$name'));

void main() {
  group('Rules through the engine', () {
    testWidgets('opening a file sends read_rule with its scope; Save sends write_rule', (tester) async {
      final link = FakeLink()..files['NASAQ.md'] = '# Rules for shop\n';
      await openRules(tester, fake: link);
      await tester.tap(rule('project', 'NASAQ.md'));
      await tester.pumpAndSettle();
      expect(link.sent.last.cmd, 'read_rule');
      expect(link.sent.last.fields, {'name': 'NASAQ.md', 'scope': 'project'});
      expect(find.text('# Rules for shop\n'), findsOneWidget);

      await tester.enterText(find.byKey(const ValueKey('rule-editor')), '# Rules for shop\n- Test: cargo test\n');
      await tester.pump();
      expect(find.text('Unsaved changes'), findsOneWidget);
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      final write = link.sent.lastWhere((c) => c.cmd == 'write_rule');
      expect(write.fields, {'name': 'NASAQ.md', 'scope': 'project', 'text': '# Rules for shop\n- Test: cargo test\n'});
      expect(link.files['NASAQ.md'], '# Rules for shop\n- Test: cargo test\n');
      expect(find.text('Unsaved changes'), findsNothing);
      expect(link.sent.map((c) => c.cmd).skip(link.sent.indexOf(write)), contains('list_rules'));
    });

    testWidgets('a default file is read and written with scope default', (tester) async {
      final link = FakeLink()..defaultFiles['NASAQ.md'] = '# My rules\n';
      await openRules(tester, fake: link);
      await tester.tap(rule('default', 'NASAQ.md'));
      await tester.pumpAndSettle();
      expect(link.sent.last.fields, {'name': 'NASAQ.md', 'scope': 'default'});
      await tester.enterText(find.byKey(const ValueKey('rule-editor')), '# My rules\n- Be brief\n');
      await tester.pump();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(link.defaultFiles['NASAQ.md'], '# My rules\n- Be brief\n');
      expect(find.text('Use defaults instead'), findsNothing, reason: 'only a project file can go back to defaults');
    });

    testWidgets('a missing default is created from the starter', (tester) async {
      final (_, link) = await openRules(tester);
      await tester.tap(rule('default', 'policy.toml'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('create-default')));
      await tester.pumpAndSettle();
      final create = link.sent.firstWhere((c) => c.cmd == 'write_rule');
      expect(create.fields, {'name': 'policy.toml', 'scope': 'default', 'create': true});
      expect(find.text('starter for policy.toml\n'), findsOneWidget);
    });

    testWidgets('a missing project file inherits; Customise from defaults copies the default', (tester) async {
      final link = FakeLink()..defaultFiles['NASAQ.md'] = '# My rules\n';
      await openRules(tester, fake: link);
      await tester.tap(rule('project', 'NASAQ.md'));
      await tester.pumpAndSettle();
      expect(find.text('Inherits defaults'), findsWidgets);
      await tester.tap(find.byKey(const ValueKey('customise-from-defaults')));
      await tester.pumpAndSettle();
      final create = link.sent.firstWhere((c) => c.cmd == 'write_rule');
      expect(create.fields, {'name': 'NASAQ.md', 'scope': 'project', 'create': true, 'from': 'default'});
      expect(link.files['NASAQ.md'], '# My rules\n');
      expect(find.text('# My rules\n'), findsOneWidget, reason: 'the copy opens to edit');
      expect(find.descendant(of: rule('project', 'NASAQ.md'), matching: find.text('Customised')), findsOneWidget);
    });

    testWidgets('without a default, Customise is disabled and Start from scratch uses the starter', (tester) async {
      final (_, link) = await openRules(tester);
      await tester.tap(rule('project', '.nasaq/policy.toml'));
      await tester.pumpAndSettle();
      final copy = tester.widget<FilledButton>(find.byKey(const ValueKey('customise-from-defaults')));
      expect(copy.onPressed, isNull);
      expect(find.text('Create your default policy.toml first to copy it.'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('start-from-scratch')));
      await tester.pumpAndSettle();
      final create = link.sent.firstWhere((c) => c.cmd == 'write_rule');
      expect(create.fields, {'name': '.nasaq/policy.toml', 'scope': 'project', 'create': true});
      expect(find.text('starter for .nasaq/policy.toml\n'), findsOneWidget);
    });

    testWidgets('Use defaults instead confirms, then sends delete_rule', (tester) async {
      final link = FakeLink()..files['NASAQ.md'] = '# shop\n';
      await openRules(tester, fake: link);
      await tester.tap(rule('project', 'NASAQ.md'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('use-defaults-instead')));
      await tester.pumpAndSettle();
      expect(find.text('Use your defaults instead of this NASAQ.md?'), findsOneWidget);
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      expect(link.sent.where((c) => c.cmd == 'delete_rule'), isEmpty, reason: 'nothing is deleted without a yes');

      await tester.tap(find.byKey(const ValueKey('use-defaults-instead')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Delete file and use defaults'));
      await tester.pumpAndSettle();
      expect(link.sent.lastWhere((c) => c.cmd == 'delete_rule').fields, {'name': 'NASAQ.md', 'scope': 'project'});
      expect(link.files.containsKey('NASAQ.md'), isFalse);
      expect(find.byKey(const ValueKey('start-from-scratch')), findsOneWidget, reason: 'back to inheriting');
    });

    testWidgets('project.toml is read only and has no Use defaults instead', (tester) async {
      await openRules(tester);
      await tester.tap(rule('project', '.nasaq/project.toml'));
      await tester.pumpAndSettle();
      expect(find.text('Managed by NASAQ: read only here.'), findsOneWidget);
      expect(find.text('Save'), findsNothing);
      expect(find.text('Use defaults instead'), findsNothing);
    });

    testWidgets('a project policy that ignores your defaults says so', (tester) async {
      final link = FakeLink()
        ..files['.nasaq/policy.toml'] = '[defaults]\ninherit = false\n'
        ..inheritRules = false;
      await openRules(tester, fake: link);
      expect(
        find.descendant(of: rule('project', '.nasaq/policy.toml'), matching: find.text('Ignores defaults')),
        findsOneWidget,
      );
      await tester.tap(rule('project', '.nasaq/policy.toml'));
      await tester.pumpAndSettle();
      expect(find.textContaining('ignores your default permission rules'), findsOneWidget);
    });

    testWidgets('an engine error on save shows inline', (tester) async {
      final link = FakeLink()
        ..files['.nasaq/policy.toml'] = '[defaults]\n'
        ..policyProblem = (text) => text.contains('tool = 3') ? 'policy.toml: invalid type: integer `3`' : null;
      await openRules(tester, fake: link);
      await tester.tap(rule('project', '.nasaq/policy.toml'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const ValueKey('rule-editor')), '[[allow]]\ntool = 3\n');
      await tester.pump();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(find.text('policy.toml: invalid type: integer `3`'), findsOneWidget);
      expect(link.files['.nasaq/policy.toml'], '[defaults]\n', reason: 'not saved');
    });
  });

  group('live Activity', () {
    testWidgets('history from events, then pushed events; closing the tab unsubscribes', (tester) async {
      final (session, link) = await pumpWorkspace(tester);
      link.record('request.started', {'text': 'add a README'});
      await tester.tap(find.byKey(const ValueKey('rail-activity')));
      await tester.pump();
      await tester.pump();
      expect(link.sent.map((c) => c.cmd), containsAllInOrder(['events', 'subscribe_events']));
      expect(find.text('request.started'), findsWidgets);
      expect(find.text('Live'), findsOneWidget);

      link.record('stage.finished', {'outcome': 'done'});
      await tester.pump();
      expect(find.text('stage.finished'), findsWidgets, reason: 'pushed without polling');
      expect(link.sent.where((c) => c.cmd == 'events'), hasLength(1), reason: 'no polling');

      await tester.tap(find.byKey(const ValueKey('rail-board')));
      await tester.pump();
      expect(link.sent.map((c) => c.cmd), isNot(contains('unsubscribe_events')), reason: 'still open in a tab');
      await tester.tap(
        find.byKey(const ValueKey('tab-view:activity')),
        buttons: kMiddleMouseButton,
        kind: PointerDeviceKind.mouse,
      );
      await tester.pump();
      expect(find.byKey(const ValueKey('tab-view:activity')), findsNothing, reason: 'middle click closes a tab');
      expect(
        link.sent.map((c) => c.cmd),
        isNot(contains('unsubscribe_events')),
        reason: 'the Board keeps events live for its request and source nodes',
      );
      await tester.tap(find.byKey(const ValueKey('close-view:board')));
      await tester.pump();
      expect(link.sent.map((c) => c.cmd), contains('unsubscribe_events'));
      expect(session.eventsLive, isFalse);
    });
  });

  group('in-app notices', () {
    testWidgets('an approval while the chat is hidden shows a toast that opens Chat', (tester) async {
      final (_, link) = await pumpWorkspace(tester);
      await tester.tap(find.byKey(const ValueKey('toggle-chat')));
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

    testWidgets('a finished request toasts when the chat is hidden; a finished stage run opens the Board', (
      tester,
    ) async {
      final (_, link) = await pumpWorkspace(tester);
      await tester.tap(find.byKey(const ValueKey('rail-settings')));
      await tester.pump();
      await tester.tap(find.byKey(const ValueKey('panel-inspector')));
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
      expect(find.text('Test stage: Failed'), findsOneWidget, reason: 'named from list_stages');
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
      await tester.tap(find.byKey(const ValueKey('rail-board')));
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
}
