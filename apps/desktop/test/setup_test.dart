import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/projects_cli.dart';
import 'package:nasaq_desktop/engine/protocol.dart' show ErrorMessage;
import 'package:nasaq_desktop/state/editor_tabs.dart' show WorkspaceView;
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/ui/projects/projects_screen.dart';

import 'capabilities_test.dart' show byKey, count, inside, tap;
import 'chat_view_test.dart' show pumpWorkspace;
import 'fake_link.dart';

/// `nasaq project …` without a process: one project.
class FakeProjectsCli extends ProjectsCli {
  FakeProjectsCli() : super('nasaq');
  final projects = [
    const Project(id: 'shop-1a2b', name: 'Shop', path: '/tmp/shop', createdUnix: 1, lastOpenedUnix: 2, exists: true),
  ];

  @override
  Future<List<Project>> list() async => projects;
}

/// The home screen with its checklist over [link]; [opened] records each project opened and at
/// which view.
Future<AppSettings> pumpHome(
  WidgetTester tester,
  FakeLink link, {
  Language language = Language.en,
  ThemeChoice theme = ThemeChoice.night,
  List<(String, WorkspaceView?)>? opened,
}) async {
  tester.view.physicalSize = const Size(1400, 1800);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final settings = AppSettings(language: language)..theme = theme;
  final cli = FakeProjectsCli();
  await tester.pumpWidget(
    NasaqApp(
      settings: settings,
      home: ProjectsScreen(
        connectEngine: (_) async => link,
        projectsCli: (_) => cli,
        openWorkspace: (context, p, view) async => opened?.add((p.id, view)),
      ),
    ),
  );
  await tester.pumpAndSettle();
  return settings;
}

void main() {
  testWidgets('home: the checklist while a model is missing, each row with one action', (tester) async {
    final link = FakeLink();
    await pumpHome(tester, link);
    expect(count(link, 'setup_status'), 1);
    expect(byKey('setup-checklist'), findsOneWidget);
    expect(find.text('Get started'), findsOneWidget);
    expect(inside('setup-progress', find.text('1 of 6 done')), findsOneWidget);

    // Not done: an open circle, the title and the engine's detail.
    expect(byKey('setup-open-provider'), findsOneWidget);
    expect(inside('setup-provider', find.text('Connect a model')), findsOneWidget);
    expect(inside('setup-provider', find.text('Required')), findsOneWidget);
    expect(inside('setup-provider', find.textContaining('No model provider yet.')), findsOneWidget);
    // Done: a check.
    expect(byKey('setup-done-project'), findsOneWidget);
    expect(inside('setup-project', find.byType(OutlinedButton)), findsNothing);

    // The first step is the one filled button; the others are outlined.
    expect(find.descendant(of: byKey('setup-checklist'), matching: find.byType(FilledButton)), findsOneWidget);
    expect(inside('setup-provider', find.widgetWithText(FilledButton, 'Paste an API key')), findsOneWidget);
    expect(inside('setup-skills', find.widgetWithText(OutlinedButton, 'Prepare now')), findsOneWidget);
    expect(inside('setup-search', find.widgetWithText(OutlinedButton, 'Add a search key')), findsOneWidget);
    // No fix: just the detail.
    expect(inside('setup-tools', find.byType(OutlinedButton)), findsNothing);
    // Not ready yet: it can't be hidden.
    expect(byKey('setup-hide'), findsNothing);
  });

  testWidgets('home: Prepare now sends prepare_hirfa_env, shows progress until the reply, then refreshes', (
    tester,
  ) async {
    final link = FakeLink()..prepareGate = Completer<void>();
    await pumpHome(tester, link);
    await tester.tap(byKey('setup-fix-skills'));
    await tester.pump();
    expect(count(link, 'prepare_hirfa_env'), 1);
    expect(link.sent.lastWhere((c) => c.cmd == 'prepare_hirfa_env').fields.containsKey('id'), false);
    expect(byKey('setup-running-skills'), findsOneWidget);
    expect(find.textContaining('The first time takes a few minutes'), findsOneWidget);
    expect(byKey('setup-fix-skills'), findsNothing);

    link.prepareGate!.complete();
    await tester.pumpAndSettle();
    expect(byKey('setup-running-skills'), findsNothing);
    expect(count(link, 'setup_status'), 2);
    expect(byKey('setup-done-skills'), findsOneWidget);
  });

  testWidgets('home: Paste an API key connects a provider through the engine and refreshes', (tester) async {
    final link = FakeLink();
    await pumpHome(tester, link);
    await tap(tester, byKey('setup-fix-provider'));
    expect(find.text('Connect a model provider'), findsOneWidget);
    await tester.enterText(find.byType(TextField).first, 'sk-ant-test');
    await tester.tap(find.widgetWithText(FilledButton, 'Connect provider'));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'add_provider').fields['key'], 'sk-ant-test');
    expect(find.text('Connect a model provider'), findsNothing);
    expect(byKey('setup-done-provider'), findsOneWidget);
    // Ready now, though not everything is done: it can be hidden.
    await tap(tester, byKey('setup-hide'));
    expect(byKey('setup-checklist'), findsNothing);
    // And brought back.
    await tap(tester, byKey('show-setup'));
    expect(byKey('setup-checklist'), findsOneWidget);
  });

  testWidgets('home: a fix that names a view opens the project there', (tester) async {
    final link = FakeLink()..setupItems = fakeSetupItems(provider: true);
    final opened = <(String, WorkspaceView?)>[];
    await pumpHome(tester, link, opened: opened);
    await tap(tester, byKey('setup-fix-search'));
    expect(opened, [('shop-1a2b', WorkspaceView.capabilities)]);
    expect(count(link, 'setup_status'), 2, reason: 'read again on the way back');
  });

  testWidgets('home: hidden while ready and hidden by the owner, or when everything is done', (tester) async {
    final link = FakeLink()..setupItems = fakeSetupItems(provider: true);
    final settings = AppSettings(language: Language.en)..setupHidden = true;
    tester.view.physicalSize = const Size(1400, 1800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      NasaqApp(
        settings: settings,
        home: ProjectsScreen(connectEngine: (_) async => link, projectsCli: (_) => FakeProjectsCli()),
      ),
    );
    await tester.pumpAndSettle();
    expect(byKey('setup-checklist'), findsNothing);
    expect(byKey('show-setup'), findsOneWidget);
  });

  testWidgets('home: a required item missing shows it even when hidden', (tester) async {
    final link = FakeLink();
    final settings = AppSettings(language: Language.en)..setupHidden = true;
    tester.view.physicalSize = const Size(1400, 1800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      NasaqApp(
        settings: settings,
        home: ProjectsScreen(connectEngine: (_) async => link, projectsCli: (_) => FakeProjectsCli()),
      ),
    );
    await tester.pumpAndSettle();
    expect(byKey('setup-checklist'), findsOneWidget);
  });

  testWidgets('home: everything done hides the checklist; Get started brings it back', (tester) async {
    final link = FakeLink();
    for (final i in link.setupItems) {
      i['ok'] = true;
    }
    await pumpHome(tester, link);
    expect(byKey('setup-checklist'), findsNothing);
    await tap(tester, byKey('show-setup'));
    expect(byKey('setup-ready'), findsOneWidget);
    expect(find.text('Ready. Everything required is done.'), findsOneWidget);
  });

  testWidgets('home: an engine without setup_status shows no checklist', (tester) async {
    final link = FakeLink();
    link.reply = (c, req) => c.cmd == 'setup_status'
        ? ErrorMessage(req: req, code: 'unknown_command', message: 'unknown command `setup_status`')
        : link.answer(c, req);
    await pumpHome(tester, link);
    expect(byKey('setup-checklist'), findsNothing);
    expect(byKey('show-setup'), findsNothing);
    expect(find.text('Shop'), findsOneWidget);
  });

  testWidgets('home in Arabic, Night: titles translated, details as sent, commands left to right', (tester) async {
    final link = FakeLink();
    await pumpHome(tester, link, language: Language.ar);
    expect(find.text('البداية'), findsOneWidget);
    expect(find.text('اربط نموذجًا'), findsOneWidget);
    expect(find.text('جهّز حزم المهارات'), findsOneWidget);
    expect(find.text('مطلوب'), findsOneWidget);
    expect(find.widgetWithText(OutlinedButton, 'جهّزها الآن'), findsOneWidget);
    final detail = tester.widget<Text>(find.textContaining('No model provider yet.'));
    expect(detail.textDirection, TextDirection.ltr);
    expect(Directionality.of(tester.element(byKey('setup-checklist'))), TextDirection.rtl);
  });

  testWidgets('home in Arabic asks the engine for Arabic details', (tester) async {
    final link = FakeLink();
    await pumpHome(tester, link, language: Language.ar);
    expect(link.sent.where((c) => c.cmd == 'setup_status').map((c) => c.fields['lang']).toSet(), {'ar'});
  });

  testWidgets('home in English asks the engine for English details', (tester) async {
    final en = FakeLink();
    await pumpHome(tester, en);
    expect(en.sent.where((c) => c.cmd == 'setup_status').map((c) => c.fields['lang']).toSet(), {'en'});
  });

  testWidgets('Settings in a project: the checklist, and a fix opening a workspace view', (tester) async {
    final (session, link) = await pumpWorkspace(tester, size: const Size(1800, 6000));
    await tester.tap(byKey('rail-settings'));
    await tester.pumpAndSettle();
    expect(count(link, 'setup_status'), 1);
    expect(byKey('setup-checklist'), findsOneWidget);
    expect(inside('setup-checklist', find.text('Get started')), findsNothing, reason: 'the section has the title');
    await tap(tester, byKey('setup-fix-search'));
    expect(find.text('What the skills can do'), findsWidgets);

    // A change that may tick an item reads the checklist again.
    final before = count(link, 'setup_status');
    await session.addConnection('brave-search', {'api_key': 'k'});
    expect(count(link, 'setup_status'), before + 1);
  });

  testWidgets('Day theme draws the checklist', (tester) async {
    final link = FakeLink();
    await pumpHome(tester, link, theme: ThemeChoice.day);
    expect(byKey('setup-checklist'), findsOneWidget);
    expect(Theme.of(tester.element(byKey('setup-checklist'))).brightness, Brightness.light);
  });
}
