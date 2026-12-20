import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/engine_link.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/toolchain_view.dart';

import 'capabilities_test.dart' show byKey, count, inside, openCapabilities, tap;
import 'chat_view_test.dart' show pumpWorkspace;
import 'fake_link.dart';

/// What the file dialogs were asked, and what they answer.
class FakePickers {
  String? folder, zip, json;
  final asked = <String>[];
  final files = <String, String>{};

  Future<String?> pickFolder(String confirm) async {
    asked.add('folder');
    return folder;
  }

  Future<String?> pickFile(String label, List<String> extensions) async {
    asked.add(extensions.join(','));
    return extensions.contains('zip') ? zip : json;
  }

  Future<String> readText(String path) async => files[path] ?? (throw const FormatException('no such file'));
}

/// The Toolchain view over [fake], loaded the way its tab loads it.
Future<(WorkspaceSession, FakeLink)> openToolchain(
  WidgetTester tester, {
  FakeLink? fake,
  FakePickers? pickers,
  Language language = Language.en,
  Size size = const Size(1800, 4000),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? FakeLink();
  final p = pickers ?? FakePickers();
  final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  await tester.pumpWidget(
    NasaqApp(
      settings: AppSettings(language: language),
      home: Scaffold(
        body: ToolchainView(session: session, pickFolder: p.pickFolder, pickFile: p.pickFile, readText: p.readText),
      ),
    ),
  );
  await session.start();
  link.emit(readyMessage());
  await tester.pump();
  await session.refreshHiraf();
  await session.refreshConnections();
  await tester.pumpAndSettle();
  return (session, link);
}

Map<String, Object?> last(FakeLink link, String cmd) => link.sent.lastWhere((c) => c.cmd == cmd).fields;

Future<void> menu(WidgetTester tester, String id, String action) async {
  await tap(tester, byKey('menu-$id'));
  await tester.tap(byKey('$action-$id'));
  await tester.pumpAndSettle();
}

const _webKit = {
  'id': 'web-kit',
  'name': 'Web kit',
  'version': '2.0.0',
  'description': 'Search the web.',
  'skills': ['web-search'],
  'capabilities': [
    {
      'id': 'web.search',
      'runs': ['self', 'cloud'],
    },
  ],
  'connections': ['brave-search'],
  'needs': ['python>=3.11'],
};

const _mcpConfig = '''
{"mcpServers": {
  "notes": {"command": "notes-mcp", "env": {"NOTES_API_KEY": "nk-123"}},
  "github": {"url": "https://api.github.com/mcp", "headers": {"Authorization": "\${input:token}"}}
}}''';

/// A link whose `test_connection` answers later, matched by `req` like the real engine's.
class _LateTestLink extends FakeLink {
  _LateTestLink() {
    messages.listen(router.route);
  }
  final router = ReplyRouter();
  String? testReq;
  Duration? testTimeout;

  @override
  Future<EngineMessage> request(EngineCommand command, {Duration timeout = const Duration(seconds: 30)}) {
    if (command.cmd != 'test_connection') return super.request(command, timeout: timeout);
    sent.add(command);
    testTimeout = timeout;
    final (req, reply) = router.open(timeout);
    testReq = req;
    return reply;
  }
}

void main() {
  testWidgets('the Toolchain tab sits beside Capabilities and asks for the Hiraf', (tester) async {
    final (_, link) = await pumpWorkspace(tester, size: const Size(1600, 1000));
    final rail = tester.getRect(byKey('rail-toolchain'));
    expect(rail.top, greaterThan(tester.getRect(byKey('rail-capabilities')).top));
    expect(rail.top, lessThan(tester.getRect(byKey('rail-rules')).top));
    await tester.tap(byKey('rail-toolchain'));
    await tester.pumpAndSettle();
    expect(find.byType(ToolchainView), findsOneWidget);
    expect(count(link, 'list_hiraf'), 1);
    expect(find.text('Media'), findsOneWidget);
  });

  testWidgets('lists each Hirfa with version, source, other versions, pin, what it provides and notes', (tester) async {
    final link = FakeLink();
    link.hiraf.first
      ..['pinned'] = '1.2.0'
      ..['note'] = 'pinned 1.2.0 is the one in use';
    await openToolchain(tester, fake: link);
    expect(inside('hirfa-media', find.text('1.2.0')), findsOneWidget);
    expect(inside('source-media', find.text('Library')), findsOneWidget);
    expect(inside('source-shop-style', find.text('This project')), findsOneWidget);
    expect(inside('source-dev-kit', find.text('NASAQ_HIRAF')), findsOneWidget);
    expect(byKey('other-media-1.1.0'), findsOneWidget);
    expect(inside('pinned-media', find.text('Pinned 1.2.0')), findsOneWidget);
    expect(inside('hirfa-media', find.text('document.read')), findsOneWidget);
    expect(inside('hirfa-media', find.text('pdf-reading')), findsOneWidget);
    expect(inside('hirfa-media', find.text('brave-search')), findsOneWidget);
    expect(inside('note-media', find.text('pinned 1.2.0 is the one in use')), findsOneWidget);
    // The version is mono, so it pastes into a terminal as it is.
    final version = tester.widget<Text>(inside('version-media', find.byType(Text)));
    expect(version.style?.fontFamily, contains('Mono'));
    // A Hirfa from NASAQ_HIRAF can't be pinned or removed here.
    expect(byKey('menu-dev-kit'), findsNothing);
  });

  testWidgets('the switch turns a Hirfa off in this project by default, or for all projects', (tester) async {
    final (_, link) = await openToolchain(tester);
    expect(tester.widget<Switch>(byKey('switch-media')).value, isTrue);
    await tap(tester, byKey('switch-media'));
    expect(last(link, 'set_hirfa_enabled'), {'id': 'media', 'enabled': false, 'scope': 'project'});
    expect(tester.widget<Switch>(byKey('switch-media')).value, isFalse);
    expect(inside('state-media', find.text('Off in this project')), findsOneWidget);
    // Off: it provides nothing, and the card is drawn muted.
    expect(inside('hirfa-media', find.text('document.read')), findsNothing);
    expect(inside('hirfa-media', find.textContaining("aren't used")), findsOneWidget);
    final card = tester.widget<Card>(inside('hirfa-media', find.byType(Card)).first);
    expect(card.color, isNotNull);

    await tap(tester, find.descendant(of: byKey('enable-scope'), matching: find.text('All projects')));
    await tap(tester, byKey('switch-shop-style'));
    expect(last(link, 'set_hirfa_enabled'), {'id': 'shop-style', 'enabled': false, 'scope': 'library'});
    expect(inside('state-shop-style', find.text('Off for all projects')), findsOneWidget);

    // Off everywhere but on in this project: the project's choice wins, and it says so.
    await tap(tester, find.descendant(of: byKey('enable-scope'), matching: find.text('This project')));
    await tap(tester, byKey('switch-shop-style'));
    expect(last(link, 'set_hirfa_enabled'), {'id': 'shop-style', 'enabled': true, 'scope': 'project'});
    expect(inside('state-shop-style', find.textContaining('On in this project')), findsOneWidget);
    expect(count(link, 'list_hiraf'), 4, reason: 'listed once, then after each change');
  });

  testWidgets('install: inspect, preview what it provides and needs, then install it', (tester) async {
    final link = FakeLink()..hirfaSources['C:\\kits\\web-kit'] = _webKit;
    await openToolchain(tester, fake: link);
    expect(byKey('install-hirfa'), findsNothing, reason: 'nothing to install before a preview');

    await tester.enterText(byKey('hirfa-source'), 'C:\\kits\\nowhere');
    await tap(tester, byKey('inspect-hirfa'));
    expect(inside('install-error', find.textContaining("isn't a folder, a .zip file or a Git URL")), findsOneWidget);

    await tester.enterText(byKey('hirfa-source'), 'C:\\kits\\web-kit');
    await tap(tester, byKey('inspect-hirfa'));
    expect(last(link, 'inspect_hirfa'), {'source': 'C:\\kits\\web-kit', 'scope': 'library'});
    expect(link.sent.where((c) => c.cmd == 'install_hirfa'), isEmpty, reason: 'inspecting installs nothing');
    final preview = byKey('hirfa-preview');
    expect(inside('hirfa-preview', find.text('Web kit')), findsOneWidget);
    expect(inside('hirfa-preview', find.text('web-search')), findsOneWidget);
    expect(inside('preview-capability-web.search', find.text('Cloud')), findsOneWidget);
    expect(inside('preview-capability-web.search', find.text('Self-hosted')), findsOneWidget);
    expect(byKey('needs-python>=3.11'), findsOneWidget);
    expect(inside('hirfa-preview', find.text('brave-search')), findsOneWidget);
    expect(inside('uses-cloud', find.textContaining('run in the cloud')), findsOneWidget);
    expect(inside('preview-destination', find.text('$fakeLibrary/web-kit/2.0.0')), findsOneWidget);
    expect(preview, findsOneWidget);
    expect(byKey('replace-installed'), findsNothing);

    // Installing into this project reads it again: the destination changes.
    await tap(tester, find.descendant(of: byKey('install-scope'), matching: find.text('This project')));
    expect(last(link, 'inspect_hirfa'), {'source': 'C:\\kits\\web-kit', 'scope': 'project'});
    expect(inside('preview-destination', find.text('/tmp/shop/.nasaq/hiraf/web-kit')), findsOneWidget);
    await tap(tester, find.descendant(of: byKey('install-scope'), matching: find.text('Library (all projects)')));

    expect(inside('install-hirfa', find.text('Install web-kit 2.0.0')), findsOneWidget);
    await tap(tester, byKey('install-hirfa'));
    expect(last(link, 'install_hirfa'), {'source': 'C:\\kits\\web-kit', 'scope': 'library', 'replace': false});
    expect(find.text('Installed web-kit 2.0.0.'), findsOneWidget);
    expect(byKey('hirfa-web-kit'), findsOneWidget, reason: 'the list is read again');
    expect(byKey('hirfa-preview'), findsNothing);
    expect(tester.widget<TextField>(byKey('hirfa-source')).controller!.text, isEmpty);

    // The same version again: it is there already, so installing needs Replace.
    await tester.enterText(byKey('hirfa-source'), 'C:\\kits\\web-kit');
    await tap(tester, byKey('inspect-hirfa'));
    expect(inside('replace-installed', find.text('Replace installed version')), findsOneWidget);
    expect(tester.widget<FilledButton>(byKey('install-hirfa')).onPressed, isNull);
    await tap(tester, byKey('replace-installed'));
    await tap(tester, byKey('install-hirfa'));
    expect(last(link, 'install_hirfa')['replace'], isTrue);

    // Editing the source drops the preview it no longer matches.
    await tester.enterText(byKey('hirfa-source'), 'C:\\kits\\web-kit');
    await tap(tester, byKey('inspect-hirfa'));
    await tester.enterText(byKey('hirfa-source'), 'C:\\kits\\other');
    await tester.pumpAndSettle();
    expect(byKey('hirfa-preview'), findsNothing);
    expect(byKey('inspect-hirfa'), findsOneWidget);
  });

  testWidgets('an install the engine refuses shows its error inline', (tester) async {
    final link = FakeLink()..hirfaSources['kit.zip'] = {..._webKit, 'version': '1.2.0', 'id': 'media'};
    await openToolchain(tester, fake: link);
    await tester.enterText(byKey('hirfa-source'), 'kit.zip');
    await tap(tester, byKey('inspect-hirfa'));
    await tap(tester, byKey('replace-installed'));
    link.reply = (c, req) => c.cmd == 'install_hirfa'
        ? ErrorMessage(req: req, message: 'manifest changed while installing')
        : link.answer(c, req);
    await tap(tester, byKey('install-hirfa'));
    expect(inside('install-error', find.text('manifest changed while installing')), findsOneWidget);
    expect(byKey('hirfa-preview'), findsOneWidget, reason: 'the preview stays to try again');
  });

  testWidgets('Choose folder… and Choose .zip… fill the source and show the preview', (tester) async {
    final pickers = FakePickers()
      ..folder = '/home/me/kits/web-kit'
      ..zip = '/home/me/web-kit.zip';
    final link = FakeLink()
      ..hirfaSources['/home/me/kits/web-kit'] = _webKit
      ..hirfaSources['/home/me/web-kit.zip'] = {..._webKit, 'version': '2.1.0'};
    await openToolchain(tester, fake: link, pickers: pickers);
    await tap(tester, byKey('pick-hirfa-folder'));
    expect(pickers.asked.last, 'folder');
    expect(tester.widget<TextField>(byKey('hirfa-source')).controller!.text, '/home/me/kits/web-kit');
    expect(inside('install-hirfa', find.text('Install web-kit 2.0.0')), findsOneWidget);
    await tap(tester, byKey('pick-hirfa-zip'));
    expect(pickers.asked.last, 'zip');
    expect(last(link, 'inspect_hirfa')['source'], '/home/me/web-kit.zip');
    expect(inside('install-hirfa', find.text('Install web-kit 2.1.0')), findsOneWidget);
  });

  testWidgets('the menu pins this version or the newest, and unpins', (tester) async {
    final (_, link) = await openToolchain(tester);
    await menu(tester, 'media', 'pinNewest');
    expect(last(link, 'pin_hirfa'), {'id': 'media'});
    expect(inside('pinned-media', find.text('Pinned 1.2.0')), findsOneWidget);

    // Pinned to the newest: only Unpin and the removals are left to offer.
    await tap(tester, byKey('menu-media'));
    expect(byKey('pinNewest-media'), findsNothing);
    expect(byKey('pinThis-media'), findsNothing);
    await tester.tap(byKey('unpin-media'));
    await tester.pumpAndSettle();
    expect(last(link, 'unpin_hirfa'), {'id': 'media'});
    expect(byKey('pinned-media'), findsNothing);

    await menu(tester, 'media', 'pinThis');
    expect(last(link, 'pin_hirfa'), {'id': 'media', 'version': '1.2.0'});

    // A project's own Hirfa isn't in the library: no pins, only removal from the project.
    await tap(tester, byKey('menu-shop-style'));
    expect(byKey('pinThis-shop-style'), findsNothing);
    expect(byKey('removeThis-shop-style'), findsOneWidget);
    expect(find.text('Remove from this project'), findsOneWidget);
  });

  testWidgets('removing asks first and names the folder; all versions names the Hirfa\'s folder', (tester) async {
    final (session, link) = await openToolchain(tester);
    await menu(tester, 'media', 'removeThis');
    expect(find.text('Remove Media?'), findsOneWidget);
    expect(inside('remove-folder', find.text('$fakeLibrary/media/1.2.0')), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(link.sent.where((c) => c.cmd == 'remove_hirfa'), isEmpty);

    await menu(tester, 'media', 'removeThis');
    await tester.tap(byKey('confirm-remove-hirfa'));
    await tester.pumpAndSettle();
    expect(last(link, 'remove_hirfa'), {'id': 'media', 'version': '1.2.0', 'scope': 'library'});
    expect(find.text('Deleted 1 folder.'), findsOneWidget);
    expect(inside('hirfa-media', find.text('1.1.0')), findsOneWidget, reason: 'the older version is left');

    link.hiraf.first['versions'] = ['1.1.0', '1.0.0'];
    await session.refreshHiraf();
    await tester.pumpAndSettle();
    await menu(tester, 'media', 'removeAll');
    expect(inside('remove-folder', find.text('$fakeLibrary/media')), findsOneWidget);
    await tester.tap(byKey('confirm-remove-hirfa'));
    await tester.pumpAndSettle();
    expect(last(link, 'remove_hirfa'), {'id': 'media', 'scope': 'library'});
    expect(byKey('hirfa-media'), findsNothing);

    await menu(tester, 'shop-style', 'removeThis');
    expect(inside('remove-folder', find.text('/tmp/shop/.nasaq/hiraf/shop-style')), findsOneWidget);
    await tester.tap(byKey('confirm-remove-hirfa'));
    await tester.pumpAndSettle();
    expect(last(link, 'remove_hirfa'), {'id': 'shop-style', 'scope': 'project'});
  });

  testWidgets('Check pins lists each pin with ✓ or ✗ and what was found', (tester) async {
    final link = FakeLink();
    await openToolchain(tester, fake: link);
    await tap(tester, byKey('verify-hiraf'));
    expect(byKey('no-pins'), findsOneWidget);

    link.hiraf.first['pinned'] = '1.1.0';
    link.hiraf[2]['pinned'] = '0.0.9';
    link.pinStates['dev-kit'] = 'missing';
    link.hiraf.add({...link.hiraf.first, 'id': 'web', 'pinned': '0.9'});
    link.pinStates['web'] = 'changed';
    await tap(tester, byKey('verify-hiraf'));
    expect(byKey('pin-ok-media'), findsOneWidget);
    expect(inside('pin-check-media', find.text('Unchanged')), findsOneWidget);
    expect(byKey('pin-bad-dev-kit'), findsOneWidget);
    expect(inside('pin-check-dev-kit', find.textContaining("isn't installed")), findsOneWidget);
    expect(inside('pin-check-web', find.text('Changed since pinned')), findsOneWidget);
    expect(inside('pin-check-web', find.text('0.9')), findsOneWidget);
  });

  testWidgets('import MCP: connected and missing servers, keychain fields, and Set up opens the form', (tester) async {
    final (_, link) = await openToolchain(tester);
    await tap(tester, byKey('import-mcp'));
    expect(inside('import-error', find.text('Paste a config or choose a .json file.')), findsOneWidget);
    expect(link.sent.where((c) => c.cmd == 'import_mcp'), isEmpty);

    await tester.enterText(byKey('mcp-config'), '{"mcpServers": ');
    await tap(tester, byKey('import-mcp'));
    expect(inside('import-error', find.textContaining('not an MCP config')), findsOneWidget);

    await tester.enterText(byKey('mcp-config'), _mcpConfig);
    await tap(tester, find.descendant(of: byKey('import-scope'), matching: find.text('This project')));
    await tap(tester, byKey('import-mcp'));
    expect(last(link, 'import_mcp'), {'text': _mcpConfig.trim(), 'scope': 'project'});

    expect(inside('imported-notes', find.text('Local process')), findsOneWidget);
    expect(inside('imported-notes', find.text('mcp.notes')), findsOneWidget);
    expect(inside('import-status-notes', find.text('Connected')), findsOneWidget);
    expect(inside('secrets-notes', find.text('Kept in the OS keychain: notes_api_key')), findsOneWidget);
    expect(link.keychain['notes/notes_api_key'], 'nk-123');
    expect(byKey('setup-notes'), findsNothing);
    expect(byKey('test-notes'), findsOneWidget);

    expect(inside('imported-github', find.text('HTTP')), findsOneWidget);
    expect(inside('import-status-github', find.text('Not connected')), findsOneWidget);
    expect(inside('imported-github', find.text('Needs: authorization')), findsOneWidget);
    expect(byKey('test-github'), findsNothing);
    expect(byKey('hirfa-mcp-notes'), findsOneWidget, reason: 'each server is a Hirfa now');

    await tap(tester, byKey('setup-github'));
    expect(find.text('Set up github'), findsOneWidget);
    expect(byKey('setup-form-github'), findsOneWidget);
    await tester.enterText(byKey('field-github-authorization'), 'ghp-1');
    await tester.tap(byKey('connect-github'));
    await tester.pumpAndSettle();
    expect(last(link, 'add_connection'), {
      'id': 'github',
      'values': {'authorization': 'ghp-1'},
    });
    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();
    expect(inside('import-status-github', find.text('Connected')), findsOneWidget);
    expect(byKey('setup-github'), findsNothing);
    expect(byKey('test-github'), findsOneWidget);
  });

  testWidgets('Choose .json… reads the file into the box; the engine still parses it', (tester) async {
    final pickers = FakePickers()
      ..json = '/home/me/.cursor/mcp.json'
      ..files['/home/me/.cursor/mcp.json'] = _mcpConfig;
    final (_, link) = await openToolchain(tester, pickers: pickers);
    await tap(tester, byKey('pick-mcp-json'));
    expect(pickers.asked.last, 'json');
    expect(tester.widget<TextField>(byKey('mcp-config')).controller!.text, _mcpConfig);
    expect(link.sent.where((c) => c.cmd == 'import_mcp'), isEmpty, reason: 'picking only reads the file');
    await tap(tester, byKey('import-mcp'));
    expect(last(link, 'import_mcp')['scope'], 'library');
    expect(byKey('imported-notes'), findsOneWidget);

    pickers.json = '/gone.json';
    await tap(tester, byKey('pick-mcp-json'));
    expect(inside('import-error', find.textContaining("Couldn't read that file")), findsOneWidget);
  });

  testWidgets('Test on an imported server shows its name, version and tools, or the error', (tester) async {
    final link = FakeLink()
      ..mcpServers['notes'] = {
        'server': {'name': 'fake-notes', 'version': '0.3', 'protocol': '2025-06-18'},
        'tools': [
          {'name': 'add_note', 'description': 'Add a note'},
          {'name': 'list_notes', 'description': 'List the notes'},
        ],
      };
    await openToolchain(tester, fake: link);
    await tester.enterText(byKey('mcp-config'), _mcpConfig);
    await tap(tester, byKey('import-mcp'));
    await tap(tester, byKey('test-notes'));
    expect(last(link, 'test_connection'), {'id': 'notes'});
    expect(inside('test-result-notes', find.text('fake-notes')), findsOneWidget);
    expect(inside('test-result-notes', find.text('0.3')), findsOneWidget);
    expect(inside('test-result-notes', find.text('2 tools')), findsOneWidget);
    expect(inside('test-result-notes', find.text('add_note')), findsOneWidget);
    expect(inside('test-result-notes', find.text('List the notes')), findsOneWidget);
    expect(inside('test-result-notes', find.textContaining("capability's summary")), findsOneWidget);

    link.mcpServers['notes'] = {'error': 'notes-mcp exited: command not found'};
    await tap(tester, byKey('test-notes'));
    expect(inside('test-error-notes', find.text('notes-mcp exited: command not found')), findsOneWidget);
    expect(byKey('test-result-notes'), findsNothing);
  });

  testWidgets('the Capabilities view tests a connected MCP connection too', (tester) async {
    final link = FakeLink()
      ..connectionDefs = [
        ...fakeConnectionDefs,
        {
          'id': 'tavily',
          'name': 'Tavily (MCP)',
          'docs': '',
          'hirfa': 'media',
          'kind': 'mcp',
          'fields': [
            {'name': 'key', 'label': 'API key', 'secret': true, 'default': null},
          ],
        },
      ]
      ..mcpServers['tavily'] = {
        'server': {'name': 'tavily-mcp', 'version': '1.4.2', 'protocol': '2026-07-28'},
        'tools': [
          {'name': 'search', 'description': 'Search the web'},
        ],
      };
    await openCapabilities(tester, fake: link);
    expect(byKey('test-tavily'), findsNothing, reason: 'not set up yet');
    expect(byKey('test-searxng'), findsNothing, reason: 'services are checked on first use');
    await tester.enterText(byKey('field-tavily-key'), 'tvly-1');
    await tap(tester, byKey('connect-tavily'));
    await tap(tester, byKey('test-tavily'));
    expect(inside('test-result-tavily', find.text('tavily-mcp')), findsOneWidget);
    expect(inside('test-result-tavily', find.text('1.4.2')), findsOneWidget);
    expect(inside('test-result-tavily', find.text('search')), findsOneWidget);
    expect(inside('test-result-tavily', find.text('1 tool')), findsOneWidget);
  });

  testWidgets('test_connection waits for the reply with its own req, with a longer timeout', (tester) async {
    final link = _LateTestLink()..connectionValues['brave-search'] = {};
    final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
    addTearDown(session.dispose);
    await session.start();
    link.emit(readyMessage());
    await tester.pump();
    ConnectionTest? result;
    String? error;
    unawaited(session.testConnection('notes').then((r) => (result, error) = r));
    await tester.pump();
    expect(link.testReq, isNotNull);
    expect(link.testTimeout, WorkspaceSession.connectionTestTimeout);
    expect(WorkspaceSession.connectionTestTimeout, greaterThan(const Duration(seconds: 60)));

    // Other replies, and a test answer for another req, don't complete it.
    await session.refreshConnections();
    link.emitJson({
      'type': 'connection_tested',
      'req': 'other',
      'result': {'id': 'other', 'ok': true},
    });
    await tester.pump();
    expect((result, error), (null, null));

    link.emitJson({
      'type': 'connection_tested',
      'req': link.testReq,
      'result': {
        'id': 'notes',
        'ok': true,
        'kind': 'mcp',
        'server': {'name': 'fake-notes', 'version': '0.3'},
        'tools': [
          {'name': 'add_note', 'description': 'Add a note'},
        ],
      },
    });
    await tester.pump();
    expect(error, isNull);
    expect(result!.serverName, 'fake-notes');
    expect(result!.tools.single.name, 'add_note');

    // An error with its req is the answer too.
    unawaited(session.testConnection('notes').then((r) => (result, error) = r));
    await tester.pump();
    link.emit(ErrorMessage(req: link.testReq, message: '`notes` isn\'t set up'));
    await tester.pump();
    expect(error, '`notes` isn\'t set up');
  });

  testWidgets('package state: ready, not prepared with Prepare packages, failed packages as a warning', (tester) async {
    final link = FakeLink()..prepareGate = Completer<void>();
    final (session, _) = await openToolchain(tester, fake: link);
    expect(inside('env-media', find.text('Packages not prepared')), findsOneWidget);
    expect(inside('hirfa-media', find.text('pypdf')), findsOneWidget);
    expect(inside('env-dev-kit', find.text('Packages ready')), findsOneWidget);
    expect(byKey('prepare-dev-kit'), findsNothing);
    expect(inside('env-failed-dev-kit', find.text("Didn't install: weasyprint")), findsOneWidget);
    expect(byKey('env-shop-style'), findsNothing, reason: 'it needs no packages');

    await Scrollable.ensureVisible(tester.element(byKey('prepare-media')), alignment: 0.5);
    await tester.pumpAndSettle();
    await tester.tap(byKey('prepare-media'));
    await tester.pump();
    expect(last(link, 'prepare_hirfa_env'), {'id': 'media'});
    expect(byKey('env-preparing-media'), findsOneWidget);
    expect(byKey('prepare-media'), findsNothing);
    final lists = count(link, 'list_hiraf');

    link.prepareGate!.complete();
    await tester.pumpAndSettle();
    expect(count(link, 'list_hiraf'), lists + 1, reason: 'listed again after preparing');
    expect(inside('env-media', find.text('Packages ready')), findsOneWidget);
    expect(inside('hirfa-media', find.text('Prepared in 42s.')), findsOneWidget);
    expect(byKey('env-preparing-media'), findsNothing);
    expect(session.setup.running('env:media'), false);
  });

  testWidgets('package state: a Hirfa that fails to prepare says why and can be tried again', (tester) async {
    final link = FakeLink()..prepareFailures['media'] = 'pip failed: no network';
    await openToolchain(tester, fake: link);
    await tap(tester, byKey('prepare-media'));
    expect(inside('env-error-media', find.textContaining('pip failed: no network')), findsOneWidget);
    expect(inside('env-media', find.text('Packages not prepared')), findsOneWidget);
    expect(byKey('prepare-media'), findsOneWidget);
  });

  testWidgets('package state: an off Hirfa shows none', (tester) async {
    final link = FakeLink()..hirafOffEverywhere.add('media');
    await openToolchain(tester, fake: link);
    expect(byKey('env-media'), findsNothing);
  });

  for (final width in [1800.0, 1100.0]) {
    testWidgets('Arabic, $width wide: right to left, ids and versions stay left to right, no overflow', (tester) async {
      final link = FakeLink()..hirfaSources['C:\\kits\\web-kit'] = _webKit;
      link.hiraf.first['note'] = 'pinned 1.0.0 isn\'t installed; using 1.2.0';
      await openToolchain(tester, fake: link, language: Language.ar, size: Size(width, 4000));
      expect(find.text('العُدّة'), findsOneWidget);
      expect(Directionality.of(tester.element(find.byType(ToolchainView))), TextDirection.rtl);
      // The name is at the start (right) of its card; the switch at the end (left).
      final card = tester.getRect(byKey('hirfa-media'));
      expect(tester.getRect(find.text('Media')).center.dx, greaterThan(card.center.dx));
      expect(tester.getRect(byKey('switch-media')).center.dx, lessThan(card.center.dx));
      final version = find.descendant(of: byKey('version-media'), matching: find.byType(Directionality)).first;
      expect(tester.widget<Directionality>(version).textDirection, TextDirection.ltr);
      await tester.enterText(byKey('hirfa-source'), 'C:\\kits\\web-kit');
      await tap(tester, byKey('inspect-hirfa'));
      expect(inside('install-hirfa', find.text('تثبيت web-kit 2.0.0')), findsOneWidget);
      await tester.enterText(byKey('mcp-config'), _mcpConfig);
      await tap(tester, byKey('import-mcp'));
      expect(inside('imported-github', find.text('يحتاج: authorization')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  }
}
