import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/brand/nasaq_theme.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/roles_view.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_link.dart';
import 'session_test.dart' show pumpEvents, started;

// Lines as `nasaq serve --stdio` writes them (captured from the engine with a scratch config).
const _rolesLine =
    '{"items":[{"available":false,"binding":"route:smart","default":"route:balanced","display":{"ar":"المؤسِّس","en":"Al-Muassis"},"fallback":["route:fast"],"id":"muassis","purpose":"Plan and set up the project\'s environment, diagnosing failures along the way.","resolved":{"binding":"route:fast","model":"fake-model","provider":"local","route":"fast","skipped":["route:smart: the route isn\'t set (`nasaq route set smart`)"],"source":"default"},"source":"project"},{"available":true,"binding":"route:fast","default":"route:fast","display":{"ar":"دور تجريبي","en":"Test role"},"fallback":["route:balanced"],"id":"test","purpose":"Summarise any text in one sentence and say which language it is in.","resolved":{"binding":"local:fake-model","model":"fake-model","provider":"local","route":null,"skipped":["route:fast: the route isn\'t set (`nasaq route set fast`)","route:balanced: the route isn\'t set (`nasaq route set balanced`)"],"source":"fallback"},"source":"default"}],"req":"r1","type":"roles"}';
const _routesLine =
    '{"items":[{"model":"local:fake-model","route":"fast","source":"project"},{"model":null,"route":"balanced","source":"unset"},{"model":null,"route":"smart","source":"unset"}],"req":"r2","type":"routes"}';
const _finishedLine =
    '{"attempts":2,"input_tokens":100,"model":"fake-model","outcome":"done","output":{"language":"en","summary":"A greeting.","words":2},"output_tokens":20,"cost_usd":0.00014,"provider":"local","role":"test","skipped":[],"source":"default","type":"role_finished"}';

Future<(WorkspaceSession, FakeLink)> openRoles(
  WidgetTester tester, {
  Language language = Language.en,
  ThemeChoice theme = ThemeChoice.night,
  FakeLink? fake,
}) async {
  tester.view.physicalSize = const Size(1600, 1400);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? FakeLink();
  final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  await tester.pumpWidget(
    NasaqApp(
      settings: AppSettings(language: language)..theme = theme,
      home: WorkspaceScreen(project: project, session: session),
    ),
  );
  await session.start();
  link.emit(readyMessage());
  await tester.pump();
  await tester.tap(find.byKey(const ValueKey('rail-roles')));
  await tester.pumpAndSettle();
  return (session, link);
}

/// Scrolls the Roles page until the test role's run panel is on screen.
/// The test role's input: each role that can run has its own panel.
Finder testInput() =>
    find.descendant(of: find.byKey(const ValueKey('run-test')), matching: find.byKey(const ValueKey('role-input')));

Future<void> showRunPanel(WidgetTester tester) async {
  await tester.scrollUntilVisible(
    testInput(),
    300,
    scrollable: find.descendant(of: find.byType(RolesView), matching: find.byType(Scrollable)).first,
  );
  await tester.pumpAndSettle();
}

/// Scrolls the Roles page until the route rows are on screen.
Future<void> showRoutes(WidgetTester tester) async {
  await tester.scrollUntilVisible(
    find.byKey(const ValueKey('route-smart')),
    300,
    scrollable: find.descendant(of: find.byType(RolesView), matching: find.byType(Scrollable)).first,
  );
  await tester.pumpAndSettle();
}

Finder card(String id) => find.byKey(ValueKey('role-$id'));

/// Opens a card's or route's "Change model" menu and picks [value] (`pick-reset` for the default).
Future<void> pick(WidgetTester tester, String menuKey, String value) async {
  await tester.tap(find.byKey(ValueKey(menuKey)));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(ValueKey(value == 'reset' ? 'pick-reset' : 'pick-$value')).last);
  await tester.pumpAndSettle();
}

void main() {
  group('routes filled by NASAQ', () {
    // As the engine writes it with no routes set: each filled from the connected models, with why.
    const autoLine =
        '{"items":[{"model":"anthropic:claude-haiku-5-5","reason":"fast by its manifest tier; anthropic is your default provider","route":"fast","source":"auto","strategy":"quality"},{"model":"anthropic:claude-sonnet-5-5","reason":"balanced by its manifest tier","route":"balanced","source":"auto","strategy":"quality"},{"model":null,"reason":null,"route":"smart","source":"unset","strategy":"quality"}],"type":"routes"}';

    test('parse the source, reason and strategy', () {
      final m = EngineMessage.parseLine(autoLine) as RoutesMessage;
      expect(m.items.first.source, 'auto');
      expect(m.items.first.reason, contains('manifest tier'));
      expect(m.items.last.model, isNull);
      expect(m.items.map((r) => r.strategy).toSet(), {'quality'});
    });

    testWidgets('show why each was chosen, and the strategy can be changed', (tester) async {
      final (_, link) = await openRoles(tester);
      link.emit(EngineMessage.parseLine(autoLine));
      await tester.pumpAndSettle();
      await tester.scrollUntilVisible(
        find.byKey(const ValueKey('route-smart')),
        300,
        scrollable: find.descendant(of: find.byType(RolesView), matching: find.byType(Scrollable)).first,
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('route-reason-fast')), findsOneWidget);
      expect(find.text('Chosen by NASAQ'), findsNWidgets(2));
      expect(find.text('No connected model can run this route.'), findsOneWidget);
      await tester.ensureVisible(find.byKey(const ValueKey('route-strategy')));
      await tester.tap(find.text('Cheapest of each tier'));
      await tester.pumpAndSettle();
      final c = link.sent.lastWhere((c) => c.cmd == 'set_route_strategy');
      expect(c.fields, {'strategy': 'cost', 'scope': 'global'});
    });
  });

  group('protocol', () {
    test('roles: names, binding and where it is set, the resolved model, route and skipped choices', () {
      final m = EngineMessage.parseLine(_rolesLine) as RolesMessage;
      expect(m.req, 'r1');
      expect(m.items.map((r) => r.id), ['muassis', 'test']);
      final a = m.items.first;
      expect(a.name(false), 'Al-Muassis');
      expect(a.name(true), 'المؤسِّس');
      expect(a.available, isFalse);
      expect((a.binding, a.source, a.defaultBinding), ('route:smart', 'project', 'route:balanced'));
      expect(a.fallback, ['route:fast']);
      expect(a.resolved.id, 'local:fake-model');
      expect(a.resolved.route, 'fast');
      expect(a.resolved.skipped, ["route:smart: the route isn't set (`nasaq route set smart`)"]);
      expect(a.resolved.error, isNull);
      final t = m.items.last;
      expect(t.available, isTrue);
      expect(t.resolved.source, 'fallback');
      expect(t.resolved.route, isNull);
      expect(t.resolved.skipped, hasLength(2));
    });

    test('a role whose model cannot be resolved carries the error', () {
      final m = EngineMessage.fromJson({
        'type': 'roles',
        'items': [
          {
            'id': 'test',
            'display': {'en': 'Test role', 'ar': 'دور تجريبي'},
            'available': true,
            'binding': 'route:fast',
            'source': 'default',
            'resolved': {'error': 'no provider is connected'},
          },
        ],
      }) as RolesMessage;
      expect(m.items.single.resolved.error, 'no provider is connected');
      expect(m.items.single.resolved.id, isEmpty);
    });

    test('routes: model or null, and the source', () {
      final m = EngineMessage.parseLine(_routesLine) as RoutesMessage;
      expect(m.items.map((r) => (r.route, r.model, r.source)), [
        ('fast', 'local:fake-model', 'project'),
        ('balanced', null, 'unset'),
        ('smart', null, 'unset'),
      ]);
    });

    test('role run messages', () {
      expect((EngineMessage.parseLine('{"role":"test","type":"role_started"}') as RoleStarted).role, 'test');
      final a = EngineMessage.parseLine('{"attempt":1,"max":3,"role":"test","type":"role_attempt"}') as RoleAttempt;
      expect((a.role, a.attempt, a.max), ('test', 1, 3));
      final r = EngineMessage.parseLine(
        '{"attempt":1,"errors":["\\"language\\" is a required property","\\"words\\" is a required property"],"role":"test","type":"role_rejected"}',
      ) as RoleRejected;
      expect(r.attempt, 1);
      expect(r.errors, ['"language" is a required property', '"words" is a required property']);
      final f = EngineMessage.parseLine(_finishedLine) as RoleFinished;
      expect((f.outcome, f.provider, f.model, f.source, f.attempts), ('done', 'local', 'fake-model', 'default', 2));
      expect(f.output, {'language': 'en', 'summary': 'A greeting.', 'words': 2});
      expect((f.inputTokens, f.outputTokens, f.costUsd), (100, 20, 0.00014));
      final failed = EngineMessage.fromJson({
        'type': 'role_finished',
        'role': 'test',
        'outcome': 'failed',
        'error': 'x',
      }) as RoleFinished;
      expect((failed.outcome, failed.error, failed.provider, failed.output), ('failed', 'x', null, null));
    });

    test('ok from set_role carries from', () {
      final m = EngineMessage.parseLine('{"from":"route:smart","req":"r10","type":"ok"}') as OkMessage;
      expect(m.from, 'route:smart');
      expect((EngineMessage.parseLine('{"from":null,"req":"r3","type":"ok"}') as OkMessage).from, isNull);
    });

    test('role commands', () {
      Map<String, dynamic> j(EngineCommand c) => jsonDecode(c.encode()) as Map<String, dynamic>;
      expect(j(EngineCommand.listRoles()), {'cmd': 'list_roles'});
      expect(j(EngineCommand.listRoutes()), {'cmd': 'list_routes'});
      expect(j(EngineCommand.setRole('test', 'openai:gpt-5', scope: 'project')), {
        'cmd': 'set_role',
        'role': 'test',
        'binding': 'openai:gpt-5',
        'scope': 'project',
      });
      // null is sent, not left out: it means "back to the default".
      expect(j(EngineCommand.setRole('test', null, scope: 'global')), {
        'cmd': 'set_role',
        'role': 'test',
        'binding': null,
        'scope': 'global',
      });
      expect(j(EngineCommand.setRoute('fast', null, scope: 'project')), {
        'cmd': 'set_route',
        'route': 'fast',
        'binding': null,
        'scope': 'project',
      });
      expect(j(EngineCommand.runRole('test', 'Hello')), {'cmd': 'run_role', 'role': 'test', 'input': 'Hello'});
      expect(j(EngineCommand.runRole('test', 'Hello', model: 'route:smart')), {
        'cmd': 'run_role',
        'role': 'test',
        'input': 'Hello',
        'model': 'route:smart',
      });
    });
  });

  group('session', () {
    test('refreshRoles asks for roles and routes and stores them', () async {
      final (s, link) = await started();
      s.refreshRoles();
      await pumpEvents();
      expect(link.sent.map((c) => c.cmd), containsAll(['list_roles', 'list_routes']));
      expect(s.roles!.map((r) => r.id), ['mukhattit', 'muassis', 'test']);
      expect(s.routes!.map((r) => r.route), ['fast', 'balanced', 'smart']);
    });

    test('setRole sends the scope, then lists roles and routes again', () async {
      final (s, link) = await started();
      final err = await s.setRole('test', 'openai:gpt-5', scope: 'project');
      await pumpEvents();
      expect(err, isNull);
      final cmds = link.sent.map((c) => c.cmd).toList();
      expect(cmds.sublist(cmds.indexOf('set_role')), ['set_role', 'list_roles', 'list_routes']);
      final test = s.roles!.firstWhere((r) => r.id == 'test');
      expect((test.binding, test.source, test.resolved.id), ('openai:gpt-5', 'project', 'openai:gpt-5'));
    });

    test('setRole returns the engine error without a toast', () async {
      final (s, link) = await started();
      link.isProject = false;
      final toasts = <String>[];
      s.notices.listen(toasts.add);
      final err = await s.setRole('test', 'openai:gpt-5', scope: 'project');
      await pumpEvents();
      expect(err, contains("isn't a project yet"));
      expect(toasts, isEmpty);
    });

    test('setRoute and a route the role follows', () async {
      final (s, _) = await started();
      await s.setRoute('fast', 'anthropic:claude-haiku-5', scope: 'global');
      await pumpEvents();
      expect(s.routes!.first.model, 'anthropic:claude-haiku-5');
      expect(s.routes!.first.source, 'global');
      final test = s.roles!.firstWhere((r) => r.id == 'test');
      expect(test.resolved.route, 'fast');
      expect(test.resolved.id, 'anthropic:claude-haiku-5');
    });

    test('loadReachableModels lists every provider; the active provider keeps the model menu', () async {
      final (s, link) = await started();
      await s.loadReachableModels();
      await pumpEvents();
      expect(link.sent.where((c) => c.cmd == 'list_models').map((c) => c.fields['provider']), ['anthropic', 'openai']);
      expect(s.reachableModels, {
        'anthropic': ['anthropic:claude-haiku-5', 'anthropic:claude-sonnet-5-5'],
        'openai': ['openai:gpt-5', 'openai:gpt-5-mini'],
      });
      expect(s.modelsProvider, 'anthropic', reason: 'openai models must not replace the active provider list');
      expect(s.models, ['claude-haiku-5', 'claude-sonnet-5-5']);
    });

    test('a role run folds attempts, rejections and the result', () async {
      final (s, link) = await started();
      expect(await s.runRole('test', 'Hello there'), isNull);
      await pumpEvents();
      expect(s.roleRunning, isTrue);
      expect(s.roleRuns['test']!.input, 'Hello there');
      link.emitJson({'type': 'role_started', 'role': 'test'});
      link.emitJson({'type': 'role_attempt', 'role': 'test', 'attempt': 1, 'max': 3});
      link.emitJson({
        'type': 'role_rejected',
        'role': 'test',
        'attempt': 1,
        'errors': ['"words" is a required property'],
      });
      link.emitJson({'type': 'role_attempt', 'role': 'test', 'attempt': 2, 'max': 3});
      await pumpEvents();
      final run = s.roleRuns['test']!;
      expect(run.input, 'Hello there', reason: 'role_started continues the run runRole began');
      expect((run.status, run.attempt, run.max), (RoleRunStatus.running, 2, 3));
      expect(run.rejections.single.errors, ['"words" is a required property']);
      link.emit(EngineMessage.parseLine(_finishedLine));
      await pumpEvents();
      expect(run.status, RoleRunStatus.done);
      expect(run.result!.output, {'language': 'en', 'summary': 'A greeting.', 'words': 2});
      expect(s.roleRunning, isFalse);
    });

    test('a run whose messages arrive before the reply is processed keeps them', () async {
      final (s, link) = await started();
      link.reply = (c, req) {
        final r = link.answer(c, req);
        if (c.cmd == 'run_role') link.playRoleRun('test');
        return r;
      };
      await s.runRole('test', 'Hello');
      await pumpEvents();
      final run = s.roleRuns['test']!;
      expect(run.input, 'Hello');
      expect(run.status, RoleRunStatus.done);
      expect(run.rejections, hasLength(1));
    });

    test('busy comes back as the error; a failed run keeps its error; the engine exiting fails a run', () async {
      final (s, link) = await started();
      link.roleRunning = true;
      expect(await s.runRole('test', 'Hello'), 'a role is already running');
      link.roleRunning = false;
      await s.runRole('test', 'Hello');
      link.emitJson({'type': 'role_finished', 'role': 'test', 'outcome': 'failed', 'error': 'no provider'});
      await pumpEvents();
      expect(s.roleRuns['test']!.status, RoleRunStatus.failed);
      expect(s.roleRuns['test']!.error, 'no provider');
      link.roleRunning = false;
      await s.runRole('test', 'Again');
      link.crash(1, const []);
      await pumpEvents();
      expect(s.roleRuns['test']!.status, RoleRunStatus.failed);
      expect(s.roleRuns['test']!.error, 'The engine stopped.');
    });
  });

  group('Roles view', () {
    testWidgets('one card per role from list_roles, in order, with binding, source and model in use', (tester) async {
      final link = FakeLink()..routeBindings['project']!['fast'] = 'anthropic:claude-haiku-5';
      final (_, _) = await openRoles(tester, fake: link);
      expect(link.sent.map((c) => c.cmd), containsAll(['list_roles', 'list_routes', 'list_providers', 'list_models']));
      expect(card('mukhattit'), findsOneWidget);
      expect(tester.getTopLeft(card('mukhattit')).dy, lessThan(tester.getTopLeft(card('muassis')).dy));
      expect(tester.getTopLeft(card('muassis')).dy, lessThan(tester.getTopLeft(card('test')).dy));
      final test = find.descendant(of: card('test'), matching: find.byType(Text));
      String texts(Finder f) => tester.widgetList<Text>(f).map((t) => t.data ?? t.textSpan?.toPlainText()).join(' | ');
      expect(texts(test), allOf(contains('Test role'), contains('route:fast'), contains('Role default')));
      expect(texts(test), contains('anthropic:claude-haiku-5'));
      expect(texts(test), contains('through route:fast'));
      // Not built yet: labelled, and still choosable.
      expect(
        find.descendant(of: card('mukhattit'), matching: find.text('Runs once its stage is built')),
        findsOneWidget,
      );
      expect(find.descendant(of: card('test'), matching: find.text('Runs once its stage is built')), findsNothing);
      // Mukhattit's routes aren't set: each skipped choice is a warning line.
      expect(
        find.descendant(of: card('mukhattit'), matching: find.textContaining("route:smart: the route isn't set")),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('role-menu-mukhattit')), findsOneWidget);
    });

    testWidgets('a resolved error shows on the card', (tester) async {
      final link = FakeLink()..providerModels = {};
      await openRoles(tester, fake: link);
      expect(
        find.descendant(of: card('test'), matching: find.textContaining('no provider is connected')),
        findsOneWidget,
      );
    });

    testWidgets('changing a model sends set_role with the scope, then refreshes', (tester) async {
      final (_, link) = await openRoles(tester);
      await pick(tester, 'role-menu-test', 'openai:gpt-5');
      var set = link.sent.lastWhere((c) => c.cmd == 'set_role');
      expect(set.fields, {'role': 'test', 'binding': 'openai:gpt-5', 'scope': 'global'}, reason: 'like the CLI');
      final cmds = link.sent.map((c) => c.cmd).toList();
      expect(cmds.sublist(cmds.lastIndexOf('set_role') + 1), containsAll(['list_roles', 'list_routes']));
      expect(find.descendant(of: card('test'), matching: find.text('Your defaults')), findsOneWidget);
      expect(find.descendant(of: card('test'), matching: find.text('openai:gpt-5')), findsWidgets);

      // This project, a route, then back to the default (binding: null).
      await tester.tap(find.text('This project'));
      await tester.pumpAndSettle();
      await pick(tester, 'role-menu-muassis', 'route:smart');
      set = link.sent.lastWhere((c) => c.cmd == 'set_role');
      expect(set.fields, {'role': 'muassis', 'binding': 'route:smart', 'scope': 'project'});
      expect(find.descendant(of: card('muassis'), matching: find.text('This project')), findsOneWidget);
      await pick(tester, 'role-menu-muassis', 'reset');
      set = link.sent.lastWhere((c) => c.cmd == 'set_role');
      expect(set.fields, {'role': 'muassis', 'binding': null, 'scope': 'project'});
      expect(find.descendant(of: card('muassis'), matching: find.text('Role default')), findsOneWidget);
    });

    testWidgets('a set_role error shows inline on the card', (tester) async {
      final link = FakeLink()..isProject = false;
      await openRoles(tester, fake: link);
      await tester.tap(find.text('This project'));
      await tester.pumpAndSettle();
      await pick(tester, 'role-menu-test', 'openai:gpt-5');
      expect(find.byKey(const ValueKey('role-error-test')), findsOneWidget);
      expect(find.textContaining("this folder isn't a project yet"), findsOneWidget);
      expect(find.byType(SnackBar), findsNothing);
    });

    testWidgets('routes: Not set, changed with set_route, cleared', (tester) async {
      final (_, link) = await openRoles(tester);
      await showRoutes(tester);
      final fast = find.byKey(const ValueKey('route-fast'));
      expect(find.descendant(of: fast, matching: find.text('No connected model can run this route.')), findsOneWidget);
      await pick(tester, 'route-menu-fast', 'anthropic:claude-haiku-5');
      expect(link.sent.lastWhere((c) => c.cmd == 'set_route').fields, {
        'route': 'fast',
        'binding': 'anthropic:claude-haiku-5',
        'scope': 'global',
      });
      expect(find.descendant(of: fast, matching: find.text('anthropic:claude-haiku-5')), findsOneWidget);
      // The test role follows the route.
      expect(find.descendant(of: card('test'), matching: find.text('through route:fast')), findsOneWidget);
      await pick(tester, 'route-menu-fast', 'reset');
      expect(link.sent.lastWhere((c) => c.cmd == 'set_route').fields['binding'], isNull);
      expect(find.descendant(of: fast, matching: find.text('No connected model can run this route.')), findsOneWidget);
    });

    testWidgets('the test panel sends run_role and shows attempts, rejections and the output', (tester) async {
      final (_, link) = await openRoles(tester);
      await showRunPanel(tester);
      expect(find.byKey(const ValueKey('run-test')), findsOneWidget);
      expect(find.byKey(const ValueKey('run-muassis')), findsOneWidget, reason: 'Al-Muassis runs since M6');
      expect(find.byKey(const ValueKey('run-mukhattit')), findsNothing, reason: 'only roles that can run');
      await tester.enterText(testInput(), 'Hello there');
      await tester.pump();
      await tester.tap(find.text('Run test role'));
      await tester.pump();
      expect(link.sent.last.cmd, 'run_role');
      expect(link.sent.last.fields, {'role': 'test', 'input': 'Hello there'});

      link.emitJson({'type': 'role_started', 'role': 'test'});
      link.emitJson({'type': 'role_attempt', 'role': 'test', 'attempt': 1, 'max': 3});
      link.emitJson({
        'type': 'role_rejected',
        'role': 'test',
        'attempt': 1,
        'errors': ['"language" is a required property'],
      });
      link.emitJson({'type': 'role_attempt', 'role': 'test', 'attempt': 2, 'max': 3});
      await tester.pump();
      expect(find.text('Attempt 2 of 3'), findsOneWidget);
      expect(find.textContaining("Attempt 1 didn't match the schema"), findsOneWidget);
      expect(find.text('"language" is a required property'), findsOneWidget);
      final button = tester.widget<FilledButton>(
        find.ancestor(of: find.text('Run test role'), matching: find.byWidgetPredicate((w) => w is FilledButton)),
      );
      expect(button.onPressed, isNull, reason: 'one run at a time');

      link.emit(EngineMessage.parseLine(_finishedLine));
      await tester.pump();
      expect(find.text('Done'), findsOneWidget);
      final output = find.byKey(const ValueKey('role-output'));
      expect(output, findsOneWidget);
      expect(find.descendant(of: output, matching: find.textContaining('"summary": "A greeting."')), findsOneWidget);
      expect(find.text('local:fake-model'), findsOneWidget);
      expect(find.text('2 attempts'), findsOneWidget);
      expect(find.text('↑ 100 ↓ 20 · \$0.0001'), findsOneWidget);
    });

    testWidgets('busy and failed runs show inline', (tester) async {
      final link = FakeLink()..roleRunning = true;
      await openRoles(tester, fake: link);
      await showRunPanel(tester);
      await tester.enterText(testInput(), 'Hello');
      await tester.pump();
      await tester.tap(find.text('Run test role'));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('run-error')), findsOneWidget);
      expect(find.text('a role is already running'), findsOneWidget);

      link.roleRunning = false;
      await tester.tap(find.text('Run test role'));
      await tester.pump();
      await tester.pump();
      expect(find.byKey(const ValueKey('run-error')), findsNothing);
      link.playRoleRun('test', fail: true);
      await tester.pump();
      expect(find.text('Failed'), findsOneWidget);
      expect(find.byKey(const ValueKey('role-run-error')), findsOneWidget);
      expect(find.byKey(const ValueKey('role-output')), findsNothing);
    });

    testWidgets('Arabic: names in Arabic, right to left, the output stays left to right', (tester) async {
      final (_, link) = await openRoles(tester, language: Language.ar);
      expect(find.text('دور تجريبي'), findsOneWidget);
      expect(find.text('المؤسِّس'), findsOneWidget);
      expect(find.text('يعمل حين تُبنى مرحلته'), findsOneWidget);
      // The rail is on the right in Arabic: the card starts right of the page middle edge.
      final c = tester.getRect(card('test'));
      final menu = tester.getRect(find.byKey(const ValueKey('role-menu-test')));
      expect(menu.center.dx, lessThan(c.center.dx), reason: 'the menu button sits at the end, on the left');
      // A route's name sits at the start (right) and clear of its model.
      await showRoutes(tester);
      final name = tester.getRect(find.text('balanced'));
      final value = tester.getRect(
        find.descendant(
          of: find.byKey(const ValueKey('route-balanced')),
          matching: find.text('لا يوجد نموذج متصل يمكنه تشغيل هذا المسار.'),
        ),
      );
      expect(name.left, greaterThan(value.right), reason: 'the route name must not run into its model');
      await showRunPanel(tester);
      await tester.enterText(testInput(), 'مرحبا بكم');
      await tester.pump();
      await tester.tap(find.text('تشغيل الدور التجريبي'));
      await tester.pump();
      link.playRoleRun('test');
      await tester.pump();
      final output = find.byKey(const ValueKey('role-output'));
      expect(
        tester
            .widget<Directionality>(find.descendant(of: output, matching: find.byType(Directionality)).first)
            .textDirection,
        TextDirection.ltr,
      );
      expect(find.text('اكتمل'), findsOneWidget);
    });

    testWidgets('Day theme draws the cards from the theme', (tester) async {
      await openRoles(tester, theme: ThemeChoice.day);
      final ctx = tester.element(card('test'));
      expect(Theme.of(ctx).brightness, Brightness.light);
      expect(Theme.of(ctx).extension<NasaqTokens>(), isNotNull);
      expect(tester.takeException(), isNull);
    });
  });
}
