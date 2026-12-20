import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/ui/workspace/capabilities_view.dart';

import 'chat_view_test.dart' show pumpWorkspace;
import 'fake_link.dart';

// Lines as `nasaq serve --stdio` writes them, captured from the engine with a sample Hirfa
// (image.create, web.search, document.read; a self-hosted and an MCP connection).
const _capabilitiesLine =
    '{"items":[{"effect":"write","hirfa":"media","id":"image.create","methods":[{"chain_only":false,"conn'
    'ection":null,"good_for":["shapes","charts","icons"],"id":"draw","kind":"tool","needs":null,"run":"lo'
    'cal","steps":[]},{"chain_only":false,"connection":null,"good_for":[],"id":"model","kind":"model","ne'
    'eds":"image","run":"cloud","steps":[]}],"picked":{"method":"draw","runs":["local"],"steps":["draw"]}'
    ',"skipped":[{"method":"model","reason":"no connected model can do `image`"}],"summary":"Make an imag'
    'e file: shapes, charts and icons drawn locally; pictures with a model.","tool":"image_create"},{"eff'
    'ect":"read","hirfa":"media","id":"web.search","methods":[{"chain_only":false,"connection":"searxng",'
    '"good_for":[],"id":"searxng","kind":"service","needs":null,"run":"self","steps":[]},{"chain_only":fa'
    'lse,"connection":"tavily","good_for":[],"id":"tavily","kind":"mcp","needs":null,"run":"cloud","steps'
    '":[]}],"picked":null,"skipped":[{"method":"searxng","reason":"connection `searxng` isn\'t set up (`n'
    'asaq connect add searxng`)"},{"method":"tavily","reason":"connection `tavily` isn\'t set up (`nasaq '
    'connect add tavily`)"}],"summary":"Search the web; results with titles, links and snippets.","tool":'
    '"web_search"},{"effect":"read","hirfa":"media","id":"document.read","methods":[{"chain_only":false,"'
    'connection":null,"good_for":[],"id":"read","kind":"chain","needs":null,"run":"local","steps":["text"'
    ',"vision"]},{"chain_only":true,"connection":null,"good_for":[],"id":"text","kind":"tool","needs":nul'
    'l,"run":"local","steps":[]},{"chain_only":true,"connection":null,"good_for":[],"id":"vision","kind":'
    '"model","needs":"vision","run":"cloud","steps":[]}],"picked":{"method":"read","runs":["local","cloud'
    '"],"steps":["text","vision"]},"skipped":[],"summary":"Read a document (PDF, DOCX, text) into text, p'
    'age by page.","tool":"document_read"}],"req":"a","type":"capabilities"}';
const _connectionsLine =
    '{"items":[{"connected":false,"docs":"","fields":[{"default":"http://localhost:8888","label":"Instanc'
    'e URL","name":"url","secret":false,"set":false,"value":null}],"hirfa":"media","id":"searxng","kind":'
    '"service","name":"SearXNG (self-hosted)"},{"connected":false,"docs":"https://tavily.com","fields":[{'
    '"default":null,"label":"API key","name":"key","secret":true,"set":false,"value":null}],"hirfa":"medi'
    'a","id":"tavily","kind":"mcp","name":"Tavily (MCP)"}],"req":"b","type":"connections"}';

Future<FakeLink> openCapabilities(
  WidgetTester tester, {
  FakeLink? fake,
  Language language = Language.en,
  Size size = const Size(1800, 3200),
}) async {
  final (_, link) = await pumpWorkspace(tester, fake: fake, language: language, size: size);
  await tester.tap(find.byKey(const ValueKey('rail-capabilities')));
  await tester.pumpAndSettle();
  return link;
}

Finder byKey(String k) => find.byKey(ValueKey(k));
Finder inside(String k, Finder f) => find.descendant(of: byKey(k), matching: f);

Future<void> tap(WidgetTester tester, Finder f) async {
  await Scrollable.ensureVisible(tester.element(f), alignment: 0.5);
  await tester.pumpAndSettle();
  await tester.tap(f);
  await tester.pumpAndSettle();
}

Map<String, Object?> lastSet(FakeLink link) => link.sent.lastWhere((c) => c.cmd == 'set_setting').fields;
int count(FakeLink link, String cmd) => link.sent.where((c) => c.cmd == cmd).length;

void main() {
  test('capabilities and connections parse from engine lines; secrets are never kept', () {
    final caps = EngineMessage.parseLine(_capabilitiesLine) as CapabilitiesMessage;
    expect(caps.req, 'a');
    final [image, search, doc] = caps.items;
    expect((image.id, image.tool, image.effect, image.hirfa), ('image.create', 'image_create', 'write', 'media'));
    expect(image.methods.map((m) => (m.id, m.kind, m.run, m.needs)), [
      ('draw', 'tool', 'local', null),
      ('model', 'model', 'cloud', 'image'),
    ]);
    expect(image.methods.first.goodFor, ['shapes', 'charts', 'icons']);
    expect(image.picked!.method, 'draw');
    expect(
      [image.picked!.steps, image.picked!.runs],
      [
        ['draw'],
        ['local'],
      ],
    );
    expect(image.skippedReason('model'), 'no connected model can do `image`');
    expect((search.effect, search.picked), ('read', null));
    expect(search.methods.map((m) => m.connection), ['searxng', 'tavily']);
    expect(search.skipped.map((k) => k.method), ['searxng', 'tavily']);
    expect(doc.methods.first.steps, ['text', 'vision']);
    expect(doc.methods.map((m) => m.chainOnly), [false, true, true]);
    expect(
      [doc.picked!.steps, doc.picked!.runs],
      [
        ['text', 'vision'],
        ['local', 'cloud'],
      ],
    );

    final conns = EngineMessage.parseLine(_connectionsLine) as ConnectionsMessage;
    final [searxng, tavily] = conns.items;
    expect((searxng.name, searxng.kind, searxng.connected), ('SearXNG (self-hosted)', 'service', false));
    final url = searxng.fields.single;
    expect(
      (url.label, url.secret, url.defaultValue, url.value),
      ('Instance URL', false, 'http://localhost:8888', null),
    );
    expect((tavily.kind, tavily.docs, tavily.fields.single.secret), ('mcp', 'https://tavily.com', true));
    final leak = ConnectionField.fromJson({'name': 'key', 'secret': true, 'value': 'sk-leak', 'set': true});
    expect((leak.set, leak.value), (true, null), reason: 'a secret value is dropped even if an engine sent one');
    expect(
      EngineCommand.addConnection('searxng', {'url': 'http://x'}).encode(req: 'r'),
      '{"cmd":"add_connection","id":"searxng","values":{"url":"http://x"},"req":"r"}',
    );
    expect(EngineCommand.removeConnection('searxng').encode(), '{"cmd":"remove_connection","id":"searxng"}');
  });

  testWidgets('lists each capability with its effect, what runs now and why others cannot', (tester) async {
    final link = await openCapabilities(tester);
    expect(link.sent.map((c) => c.cmd), containsAll(['get_settings', 'list_capabilities', 'list_connections']));
    expect(find.text('Capabilities'), findsWidgets, reason: 'the tab and the page title');

    expect(inside('capability-document.read', find.text('document.read')), findsOneWidget);
    expect(inside('effect-document.read', find.text('Reads')), findsOneWidget);
    expect(inside('effect-image.create', find.text('Makes files')), findsOneWidget);
    expect(inside('picked-document.read', find.text('pdf-text')), findsOneWidget);
    expect(inside('picked-document.read', find.text('Local')), findsOneWidget);
    expect(inside('picked-image.create', find.text('generate')), findsOneWidget);
    expect(inside('picked-image.create', find.text('Cloud')), findsOneWidget);
    // Nothing for web.search is connected.
    expect(byKey('cant-run-web.search'), findsOneWidget);
    expect(inside('capability-web.search', find.textContaining("searxng isn't connected")), findsOneWidget);

    expect(byKey('method-document.read-ocr'), findsNothing, reason: 'methods show when opened');
    await tap(tester, byKey('methods-document.read'));
    expect(inside('method-document.read-ocr', find.text('Model')), findsOneWidget);
    expect(inside('method-document.read-ocr', find.textContaining('Needs a model for')), findsOneWidget);
    await tap(tester, byKey('methods-image.create'));
    expect(inside('method-image.create-sketch', find.text('Only inside a chain')), findsOneWidget);
    expect(byKey('pin-image.create-sketch'), findsNothing, reason: 'a chain-only method cannot be pinned');
    // A chain shows each step and where it runs.
    final chain = byKey('method-image.create-sketch-then-generate');
    expect(find.descendant(of: chain, matching: find.text('Steps')), findsOneWidget);
    expect(find.descendant(of: chain, matching: find.text('sketch')), findsOneWidget);
    expect(find.descendant(of: chain, matching: find.text('Local')), findsOneWidget);

    expect(inside('connection-searxng', find.text('Not connected')), findsOneWidget);
    expect(inside('connection-searxng', find.text('Service')), findsOneWidget);
  });

  testWidgets('no capabilities installed: says how to get the built-in skills', (tester) async {
    final link = FakeLink()
      ..capabilityDefs = []
      ..connectionDefs = [];
    await openCapabilities(tester, fake: link);
    expect(find.textContaining('scripts/install', findRichText: true), findsOneWidget);
    expect(byKey('no-connections'), findsOneWidget);
  });

  testWidgets('pin and unpin send pin.<capability> in the chosen scope and list capabilities again', (tester) async {
    final link = await openCapabilities(tester);
    await tap(tester, byKey('methods-document.read'));
    final before = count(link, 'list_capabilities');
    await tap(tester, byKey('pin-document.read-ocr'));
    expect(lastSet(link), {'key': 'pin.document.read', 'scope': 'project', 'value': 'ocr'});
    expect(count(link, 'list_capabilities'), before + 1);
    expect(inside('capability-document.read', find.text('Pinned: ocr')), findsOneWidget);
    expect(inside('picked-document.read', find.text('ocr')), findsOneWidget, reason: 'the pin runs now');

    await tap(tester, byKey('unpin-document.read'));
    expect(lastSet(link), {'key': 'pin.document.read', 'scope': 'project', 'value': null});
    expect(link.capabilityProject, isNot(contains('pin.document.read')));
    expect(inside('picked-document.read', find.text('pdf-text')), findsOneWidget);

    // A pin in your defaults shows as inherited in the project.
    await tap(tester, find.descendant(of: byKey('capabilities-scope'), matching: find.text('Defaults (all projects)')));
    await tap(tester, byKey('pin-document.read-ocr'));
    expect(lastSet(link), {'key': 'pin.document.read', 'scope': 'default', 'value': 'ocr'});
    await tap(tester, find.descendant(of: byKey('capabilities-scope'), matching: find.text('This project')));
    expect(inside('capability-document.read', find.text('Inherits pin: ocr')), findsOneWidget);
  });

  testWidgets('connect sends the fields, never shows the secret again, and refreshes both lists', (tester) async {
    final link = await openCapabilities(tester);
    // A plain field starts with its default; a secret field starts empty and obscured.
    final url = tester.widget<TextField>(byKey('field-searxng-url'));
    expect(url.controller!.text, 'http://localhost:8888');
    final key = tester.widget<TextField>(byKey('field-brave-search-api_key'));
    expect((key.obscureText, key.controller!.text), (true, ''));

    final lists = (count(link, 'list_connections'), count(link, 'list_capabilities'));
    await tester.enterText(byKey('field-brave-search-api_key'), 'bsk-123');
    await tap(tester, byKey('connect-brave-search'));
    expect(link.sent.lastWhere((c) => c.cmd == 'add_connection').fields, {
      'id': 'brave-search',
      'values': {'api_key': 'bsk-123'},
    });
    expect(link.keychain['brave-search/api_key'], 'bsk-123');
    expect((count(link, 'list_connections'), count(link, 'list_capabilities')), (lists.$1 + 1, lists.$2 + 1));
    expect(tester.widget<TextField>(byKey('field-brave-search-api_key')).controller!.text, '');
    expect(find.text('bsk-123'), findsNothing);
    expect(inside('connection-brave-search', find.text('Connected')), findsOneWidget);
    expect(inside('connection-brave-search', find.text('Save changes')), findsOneWidget);
    expect(inside('connection-brave-search', find.textContaining('Saved in the OS keychain')), findsOneWidget);
    expect(inside('picked-web.search', find.text('brave')), findsOneWidget, reason: 'its method can run now');

    // Saving without retyping the secret: the engine's error shows on the card.
    await tap(tester, byKey('connect-brave-search'));
    expect(inside('connection-brave-search', find.textContaining('needs API key')), findsOneWidget);

    await tap(tester, byKey('connect-searxng'));
    expect(link.sent.lastWhere((c) => c.cmd == 'add_connection').fields, {
      'id': 'searxng',
      'values': {'url': 'http://localhost:8888'},
    });
    expect(inside('picked-web.search', find.text('searxng')), findsOneWidget, reason: 'self-hosted before cloud');

    await tap(tester, byKey('remove-searxng'));
    expect(find.text('Remove SearXNG?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(link.sent.where((c) => c.cmd == 'remove_connection'), isEmpty);
    await tap(tester, byKey('remove-searxng'));
    await tester.tap(byKey('confirm-remove-connection'));
    await tester.pumpAndSettle();
    expect(link.sent.lastWhere((c) => c.cmd == 'remove_connection').fields, {'id': 'searxng'});
    expect(inside('connection-searxng', find.text('Not connected')), findsOneWidget);
    expect(byKey('remove-searxng'), findsNothing);
    expect(inside('picked-web.search', find.text('brave')), findsOneWidget);
  });

  testWidgets('privacy: the project inherits Ask first, sets its own, and goes back with Use default', (tester) async {
    final link = await openCapabilities(tester);
    expect(inside('cloud-layer', find.text('Inherits: Ask first')), findsOneWidget);
    expect(find.text('Nothing leaves this computer.'), findsOneWidget);

    await tap(tester, byKey('cloud-never'));
    expect(lastSet(link), {'key': 'cloud', 'scope': 'project', 'value': 'never'});
    expect(link.cloud, 'never');
    expect(inside('cloud-layer', find.text('This project')), findsOneWidget);
    // Cloud methods can't run now.
    expect(inside('picked-image.create', find.text('Cloud')), findsNothing);
    expect(byKey('cant-run-image.create'), findsOneWidget);

    await tap(tester, byKey('use-default-cloud'));
    expect(lastSet(link), {'key': 'cloud', 'scope': 'project', 'value': null});
    expect(inside('cloud-layer', find.text('Inherits: Ask first')), findsOneWidget);
  });

  testWidgets('privacy in your defaults: the project then inherits it', (tester) async {
    final link = await openCapabilities(tester);
    await tap(tester, find.descendant(of: byKey('capabilities-scope'), matching: find.text('Defaults (all projects)')));
    expect(byKey('use-default-cloud'), findsNothing);
    await tap(tester, byKey('cloud-allow'));
    expect(lastSet(link), {'key': 'cloud', 'scope': 'default', 'value': 'allow'});
    await tap(tester, find.descendant(of: byKey('capabilities-scope'), matching: find.text('This project')));
    expect(inside('cloud-layer', find.text('Inherits: Allow')), findsOneWidget);
  });

  testWidgets('outside a project the project layer says why and changes nothing', (tester) async {
    final link = FakeLink()..isProject = false;
    await openCapabilities(tester, fake: link);
    expect(find.textContaining("This folder isn't a project"), findsOneWidget);
    await tap(tester, byKey('cloud-never'));
    expect(link.sent.where((c) => c.cmd == 'set_setting'), isEmpty);
  });

  testWidgets('a model for an ability is chosen from the reachable models; Use default removes it', (tester) async {
    final link = await openCapabilities(tester);
    expect(inside('setting-model.vision', find.text('Inherits:')), findsOneWidget);
    await tap(tester, inside('change-model.vision', find.byType(OutlinedButton)));
    await tester.tap(byKey('pick-openai:gpt-5'));
    await tester.pumpAndSettle();
    expect(lastSet(link), {'key': 'model.vision', 'scope': 'project', 'value': 'openai:gpt-5'});
    expect(inside('setting-model.vision', find.text('openai:gpt-5')), findsOneWidget);
    await tap(tester, byKey('use-default-model.vision'));
    expect(lastSet(link), {'key': 'model.vision', 'scope': 'project', 'value': null});
    expect(link.capabilityProject, isEmpty);
  });

  for (final width in [1800.0, 1100.0]) {
    testWidgets('Arabic, $width wide: right to left, without overflow', (tester) async {
      final link = FakeLink()..connectionValues['searxng'] = {'url': 'http://localhost:8888'};
      await openCapabilities(tester, fake: link, language: Language.ar, size: Size(width, 3200));
      expect(find.text('القدرات'), findsWidgets);
      expect(find.text('لا يغادر شيء هذا الجهاز.'), findsOneWidget);
      final page = find.byType(CapabilitiesView);
      expect(Directionality.of(tester.element(page)), TextDirection.rtl);
      await tap(tester, byKey('methods-image.create'));
      // The capability id stays left to right inside Arabic, at the start (right) of its card.
      final card = tester.getRect(byKey('capability-web.search'));
      final id = tester.getRect(inside('capability-web.search', find.text('web.search')));
      expect(id.center.dx, greaterThan(card.center.dx));
      expect(inside('connection-searxng', find.text('متصل')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  }
}
