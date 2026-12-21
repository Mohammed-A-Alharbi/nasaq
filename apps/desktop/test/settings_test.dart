import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/state/settings.dart';

import 'chat_view_test.dart' show pumpWorkspace;
import 'fake_link.dart';

Finder setting(String key) => find.byKey(ValueKey('setting-$key'));
Finder inSetting(String key, Finder f) => find.descendant(of: setting(key), matching: f);

Future<FakeLink> openSettings(
  WidgetTester tester, {
  FakeLink? fake,
  Language language = Language.en,
  ThemeChoice theme = ThemeChoice.night,
}) async {
  final (_, link) = await pumpWorkspace(
    tester,
    fake: fake,
    language: language,
    theme: theme,
    size: const Size(1800, 1400),
  );
  await tester.tap(find.byKey(const ValueKey('rail-settings')));
  await tester.pumpAndSettle();
  return link;
}

/// Scrolls [f] to the middle of its page, clear of the bars.
Future<void> reveal(WidgetTester tester, Finder f) async {
  await Scrollable.ensureVisible(tester.element(f), alignment: 0.5);
  await tester.pumpAndSettle();
}

Future<void> scope(WidgetTester tester, String label) async {
  await reveal(tester, find.byKey(const ValueKey('settings-scope')));
  await tester.tap(find.descendant(of: find.byKey(const ValueKey('settings-scope')), matching: find.text(label)));
  await tester.pumpAndSettle();
}

Future<void> pickMenu(WidgetTester tester, String key, String value) async {
  await reveal(tester, find.byKey(ValueKey('change-$key')));
  await tester.tap(find.byKey(ValueKey('change-$key')));
  await tester.pumpAndSettle();
  await tester.tap(find.text(value).last);
  await tester.pumpAndSettle();
}

void main() {
  testWidgets('the project inherits each default until it sets its own; Use default goes back', (tester) async {
    final link = await openSettings(tester);
    expect(link.sent.map((c) => c.cmd), contains('get_settings'));
    expect(inSetting('mode', find.text('Inherits:')), findsOneWidget);
    expect(inSetting('mode', find.text('Not set (built in: ask)')), findsOneWidget);
    expect(inSetting('provider', find.text('anthropic')), findsOneWidget);
    expect(inSetting('mode', find.text('Customise')), findsOneWidget);

    await pickMenu(tester, 'mode', 'plan');
    final set = link.sent.lastWhere((c) => c.cmd == 'set_setting');
    expect(set.fields, {'key': 'mode', 'scope': 'project', 'value': 'plan'});
    expect(link.projectSettings['mode'], 'plan');
    expect(inSetting('mode', find.text('Inherits:')), findsNothing);
    expect(inSetting('mode', find.text('This project')), findsOneWidget, reason: 'marked as the project\'s own');
    expect(inSetting('mode', find.text('Change')), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('use-default-mode')));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields, {
      'key': 'mode',
      'scope': 'project',
      'value': null,
    });
    expect(link.projectSettings['mode'], isNull);
    expect(inSetting('mode', find.text('Inherits:')), findsOneWidget);
  });

  testWidgets('Defaults (all projects) edits your defaults, which the project then inherits', (tester) async {
    final link = await openSettings(tester);
    await scope(tester, 'Defaults (all projects)');
    expect(inSetting('mode', find.text('Inherits:')), findsNothing);
    expect(setting('inherit_rules'), findsNothing, reason: 'a project-only setting');
    await pickMenu(tester, 'mode', 'auto');
    expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields, {
      'key': 'mode',
      'scope': 'default',
      'value': 'auto',
    });
    expect(find.byKey(const ValueKey('clear-mode')), findsOneWidget, reason: 'back to the built-in mode');

    await scope(tester, 'This project');
    expect(inSetting('mode', find.text('auto')), findsOneWidget);
    expect(inSetting('mode', find.text('Inherits:')), findsOneWidget);
  });

  testWidgets('the AI cost cap is set as a default for every project and shown as inherited', (tester) async {
    final link = await openSettings(tester);
    await scope(tester, 'Defaults (all projects)');
    expect(inSetting('budget_cap', find.text('No cap: G2 waits for you')), findsOneWidget);
    await reveal(tester, find.byKey(const ValueKey('change-budget_cap')));
    await tester.tap(find.byKey(const ValueKey('change-budget_cap')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const ValueKey('budget-cap-field')), '20');
    await tester.tap(find.byKey(const ValueKey('budget-cap-save')));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields, {
      'key': 'budget_cap',
      'scope': 'default',
      'value': '20',
    });
    expect(inSetting('budget_cap', find.text(r'$20.0')), findsOneWidget);
    await scope(tester, 'This project');
    expect(inSetting('budget_cap', find.text('Inherits:')), findsOneWidget);
  });

  testWidgets('the model comes from list_models of the provider in use', (tester) async {
    final link = await openSettings(tester);
    await scope(tester, 'Defaults (all projects)');
    expect(link.sent.where((c) => c.cmd == 'list_models').map((c) => c.fields['provider']), contains('anthropic'));
    await reveal(tester, find.byKey(const ValueKey('change-model')));
    await tester.tap(find.byKey(const ValueKey('change-model')));
    await tester.pumpAndSettle();
    expect(find.text('claude-haiku-5'), findsWidgets);
    await tester.tap(find.text('claude-haiku-5').last);
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields, {
      'key': 'model',
      'scope': 'default',
      'value': 'claude-haiku-5',
    });
    expect(link.providerDefaults['anthropic'], 'claude-haiku-5');
  });

  testWidgets('Use my default permission rules: off sends false, on removes the override', (tester) async {
    final link = await openSettings(tester);
    expect(tester.widget<Switch>(find.byKey(const ValueKey('inherit-rules'))).value, isTrue);
    await reveal(tester, find.byKey(const ValueKey('inherit-rules')));
    await tester.tap(find.byKey(const ValueKey('inherit-rules')));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields, {
      'key': 'inherit_rules',
      'scope': 'project',
      'value': 'false',
    });
    expect(link.inheritRules, isFalse);
    expect(tester.widget<Switch>(find.byKey(const ValueKey('inherit-rules'))).value, isFalse);
    await tester.tap(find.byKey(const ValueKey('inherit-rules')));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields['value'], isNull);
    expect(link.inheritRules, isTrue);
  });

  testWidgets('outside a project, its provider and model are disabled and say why', (tester) async {
    final link = FakeLink()..isProject = false;
    await openSettings(tester, fake: link);
    expect(find.textContaining("This folder isn't a project"), findsOneWidget);
    expect(tester.widget<OutlinedButton>(find.byKey(const ValueKey('change-provider'))).onPressed, isNull);
    expect(tester.widget<OutlinedButton>(find.byKey(const ValueKey('change-model'))).onPressed, isNull);
    expect(tester.widget<OutlinedButton>(find.byKey(const ValueKey('change-mode'))).onPressed, isNotNull);
  });

  testWidgets('an engine error shows inline on the setting', (tester) async {
    final link = FakeLink();
    await openSettings(tester, fake: link);
    link.isProject = false; // the folder stopped being a project after the settings were read
    await pickMenu(tester, 'provider', 'openai');
    expect(inSetting('provider', find.textContaining("isn't a project yet")), findsOneWidget);
  });

  testWidgets('providers: make one the default, remove one after confirming', (tester) async {
    final link = await openSettings(tester);
    expect(find.byKey(const ValueKey('provider-anthropic')), findsOneWidget);
    expect(find.byKey(const ValueKey('make-default-anthropic')), findsNothing, reason: 'already the default');
    await reveal(tester, find.byKey(const ValueKey('make-default-openai')));
    await tester.tap(find.byKey(const ValueKey('make-default-openai')));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields, {
      'key': 'provider',
      'scope': 'default',
      'value': 'openai',
    });
    expect(find.byKey(const ValueKey('make-default-openai')), findsNothing);
    expect(find.byKey(const ValueKey('make-default-anthropic')), findsOneWidget);

    await reveal(tester, find.byKey(const ValueKey('remove-anthropic')));
    await tester.tap(find.byKey(const ValueKey('remove-anthropic')));
    await tester.pumpAndSettle();
    expect(find.text('Remove anthropic?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(link.sent.where((c) => c.cmd == 'remove_provider'), isEmpty);
    await tester.tap(find.byKey(const ValueKey('remove-anthropic')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remove provider and key'));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'remove_provider').fields, {'name': 'anthropic'});
    expect(find.byKey(const ValueKey('provider-anthropic')), findsNothing);
  });

  testWidgets('Arabic and Day: the scope switch reads right to left, from the theme', (tester) async {
    await openSettings(tester, language: Language.ar, theme: ThemeChoice.day);
    expect(find.text('الافتراضي (كل المشاريع)'), findsOneWidget);
    expect(find.text('هذا المشروع'), findsWidgets);
    final sw = find.byKey(const ValueKey('settings-scope'));
    expect(Directionality.of(tester.element(sw)), TextDirection.rtl);
    expect(Theme.of(tester.element(sw)).brightness, Brightness.light);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Roles words its scope switch the same way, defaults first', (tester) async {
    await pumpWorkspace(tester, size: const Size(1600, 1200));
    await tester.tap(find.byKey(const ValueKey('rail-roles')));
    await tester.pumpAndSettle();
    final sw = find.byKey(const ValueKey('role-scope'));
    final defaults = find.descendant(of: sw, matching: find.text('Defaults (all projects)'));
    final project = find.descendant(of: sw, matching: find.text('This project'));
    expect(defaults, findsOneWidget);
    expect(project, findsOneWidget);
    expect(tester.getCenter(defaults).dx, lessThan(tester.getCenter(project).dx));
  });
}
