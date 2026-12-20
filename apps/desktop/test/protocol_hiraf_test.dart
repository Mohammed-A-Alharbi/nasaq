import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/engine_link.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

// Lines shaped as `nasaq serve --stdio` writes them (apps/cli/src/hiraf.rs; keys sorted as serde_json does).
const _hirafLine =
    '{"items":[{"can_pin":true,"can_remove":true,"capabilities":["document.read"],"connections":["searxng"],'
    '"description":"Read and search","dir":"/home/me/.local/share/nasaq/hiraf/media/1.2.0",'
    '"disabled_everywhere":false,"enabled":true,"folder":"/home/me/.local/share/nasaq/hiraf/media",'
    '"id":"media","name":"Media","note":"pinned 1.0.0 isn\'t installed; using 1.2.0","pinned":"1.0.0",'
    '"project_enabled":null,"skills":["pdf-reading"],"source":"library","version":"1.2.0",'
    '"versions":["1.2.0","1.1.0"]},{"capabilities":[],"connections":[],"description":"","dir":"/w/x",'
    '"disabled_everywhere":true,"enabled":false,"id":"x","name":"X","note":null,"pinned":null,'
    '"project_enabled":false,"skills":[],"source":"env","version":"0.1.0","versions":["0.1.0"]}],'
    '"req":"d1","type":"hiraf"}';

const _previewLine =
    '{"hirfa":{"capabilities":[{"id":"web.search","runs":["self","cloud"]}],"connections":["brave-search"],'
    '"description":"Search the web","destination":"/tmp/shop/.nasaq/hiraf/web-kit","exists":true,'
    '"id":"web-kit","imported":true,"name":"Web kit","needs":["python>=3.11","uv"],"skills":["web-search"],'
    '"uses_cloud":true,"version":"2.0.0"},"req":"d2","type":"hirfa_preview"}';

void main() {
  test('hiraf: versions, pins, notes, on/off in both layers and what each provides', () {
    final m = EngineMessage.parseLine(_hirafLine) as HirafMessage;
    expect(m.req, 'd1');
    final [media, x] = m.items;
    expect((media.id, media.name, media.version, media.source), ('media', 'Media', '1.2.0', 'library'));
    expect(media.dir, '/home/me/.local/share/nasaq/hiraf/media/1.2.0');
    expect(media.folder, '/home/me/.local/share/nasaq/hiraf/media');
    expect((media.canPin, media.canRemove), (true, true));
    expect((media.enabled, media.disabledEverywhere, media.projectEnabled), (true, false, null));
    expect(media.versions, ['1.2.0', '1.1.0']);
    expect(media.pinned, '1.0.0');
    expect(media.note, contains("isn't installed"));
    expect(
      [media.skills, media.capabilities, media.connections],
      [
        ['pdf-reading'],
        ['document.read'],
        ['searxng'],
      ],
    );
    expect((x.enabled, x.disabledEverywhere, x.projectEnabled, x.source), (false, true, false, 'env'));
    expect((x.pinned, x.note), (null, null));
  });

  test('hirfa_preview and hirfa_installed: what it provides, needs, uses and where it goes', () {
    final p = EngineMessage.parseLine(_previewLine) as HirfaPreviewMessage;
    expect((p.req, p.installed), ('d2', false));
    final h = p.hirfa;
    expect((h.id, h.name, h.version, h.description), ('web-kit', 'Web kit', '2.0.0', 'Search the web'));
    expect(h.skills, ['web-search']);
    expect(h.capabilities.single.id, 'web.search');
    expect(h.capabilities.single.runs, ['self', 'cloud']);
    expect(h.connections, ['brave-search']);
    expect(h.needs, ['python>=3.11', 'uv']);
    expect((h.imported, h.usesCloud, h.exists), (true, true, true));
    expect(h.destination, '/tmp/shop/.nasaq/hiraf/web-kit');

    final installed = EngineMessage.parseLine(_previewLine.replaceFirst('hirfa_preview', 'hirfa_installed'));
    expect((installed as HirfaPreviewMessage).installed, isTrue);
    expect(installed.hirfa.id, 'web-kit');

    // The engine couldn't work out a destination: null, not "null".
    final bare = EngineMessage.fromJson({
      'type': 'hirfa_preview',
      'hirfa': {'id': 'a', 'version': '1', 'destination': null},
    });
    expect((bare as HirfaPreviewMessage).hirfa.destination, isNull);
    expect(bare.hirfa.name, 'a');
  });

  test('hiraf_verified: each pin with its state', () {
    final m = EngineMessage.fromJson({
      'type': 'hiraf_verified',
      'req': 'd3',
      'items': [
        {'id': 'media', 'version': '1.2.0', 'state': 'ok', 'detail': 'media 1.2.0'},
        {'id': 'web', 'version': '0.9', 'state': 'changed', 'detail': 'web 0.9 differs from when it was pinned'},
      ],
    });
    final [ok, changed] = (m as HirafVerifiedMessage).items;
    expect((ok.id, ok.version, ok.state, ok.ok), ('media', '1.2.0', 'ok', true));
    expect((changed.state, changed.ok, changed.detail), ('changed', false, 'web 0.9 differs from when it was pinned'));
  });

  test('mcp_imported: connected or the fields it needs, secrets kept and notes', () {
    final line = jsonEncode({
      'type': 'mcp_imported',
      'req': 'd4',
      'items': [
        {
          'capability': 'mcp.notes',
          'connected': true,
          'hirfa': 'mcp-notes',
          'id': 'notes',
          'missing': <String>[],
          'name': 'notes',
          'notes': <String>[],
          'secrets': ['notes_api_key'],
          'transport': 'stdio',
        },
        {
          'capability': 'mcp.github',
          'connected': false,
          'hirfa': 'mcp-github',
          'id': 'github',
          'missing': ['token'],
          'name': 'github',
          'notes': ['an SSE server: NASAQ speaks Streamable HTTP, which most such servers also serve'],
          'secrets': ['token'],
          'transport': 'http',
        },
      ],
    });
    final [notes, github] = (EngineMessage.parseLine(line) as McpImportedMessage).items;
    expect((notes.id, notes.hirfa, notes.capability, notes.transport), ('notes', 'mcp-notes', 'mcp.notes', 'stdio'));
    expect(notes.connected, isTrue);
    expect(notes.missing, isEmpty);
    expect(notes.secrets, ['notes_api_key']);
    expect((github.connected, github.transport), (false, 'http'));
    expect(github.missing, ['token']);
    expect(github.notes.single, startsWith('an SSE server'));
  });

  test('connection_tested: an MCP server with its tools, or a service', () {
    final mcp = EngineMessage.fromJson({
      'type': 'connection_tested',
      'req': 'd5',
      'result': {
        'id': 'notes',
        'ok': true,
        'kind': 'mcp',
        'server': {'name': 'fake-notes', 'version': '0.3', 'protocol': '2025-06-18'},
        'tools': [
          {'name': 'add_note', 'description': 'Add a note'},
          {'name': 'list_notes', 'description': null},
        ],
        'summary_updated': true,
      },
    });
    final r = (mcp as ConnectionTestedMessage).result;
    expect(mcp.req, 'd5');
    expect(
      (r.id, r.ok, r.kind, r.serverName, r.serverVersion, r.protocol),
      ('notes', true, 'mcp', 'fake-notes', '0.3', '2025-06-18'),
    );
    expect(r.tools.map((t) => (t.name, t.description)), [('add_note', 'Add a note'), ('list_notes', '')]);
    expect(r.summaryUpdated, isTrue);

    final svc = EngineMessage.fromJson({
      'type': 'connection_tested',
      'req': 7,
      'result': {'id': 'searxng', 'ok': true, 'kind': 'service', 'detail': 'set up'},
    });
    expect(svc.req, '7', reason: 'a number req is matched as text');
    final s = (svc as ConnectionTestedMessage).result;
    expect((s.kind, s.detail, s.serverName), ('service', 'set up', null));
    expect(s.tools, isEmpty);
  });

  test('ok carries the folders remove_hirfa deleted and the pin pin_hirfa wrote', () {
    final removed = EngineMessage.fromJson({
      'type': 'ok',
      'req': 'd6',
      'removed': ['/lib/media/1.1.0', '/lib/media/1.2.0'],
    });
    expect((removed as OkMessage).removed, ['/lib/media/1.1.0', '/lib/media/1.2.0']);
    expect(removed.pin, isNull);
    final pinned = EngineMessage.fromJson({
      'type': 'ok',
      'pin': {'id': 'media', 'version': '1.1.0', 'sha256': 'ab12'},
    });
    final pin = (pinned as OkMessage).pin!;
    expect((pin.id, pin.version, pin.sha256), ('media', '1.1.0', 'ab12'));
    expect(pinned.removed, isEmpty);
  });

  test('Hiraf commands encode as the protocol table says', () {
    Map<String, dynamic> enc(EngineCommand c) => jsonDecode(c.encode(req: 'r')) as Map<String, dynamic>;
    expect(enc(EngineCommand.listHiraf()), {'cmd': 'list_hiraf', 'req': 'r'});
    expect(enc(EngineCommand.inspectHirfa('C:\\kits\\web', scope: hirfaScopeLibrary)), {
      'cmd': 'inspect_hirfa',
      'source': 'C:\\kits\\web',
      'scope': 'library',
      'req': 'r',
    });
    expect(enc(EngineCommand.installHirfa('kit.zip', scope: hirfaScopeProject, replace: true)), {
      'cmd': 'install_hirfa',
      'source': 'kit.zip',
      'scope': 'project',
      'replace': true,
      'req': 'r',
    });
    expect(enc(EngineCommand.setHirfaEnabled('media', false, scope: hirfaScopeLibrary)), {
      'cmd': 'set_hirfa_enabled',
      'id': 'media',
      'enabled': false,
      'scope': 'library',
      'req': 'r',
    });
    expect(enc(EngineCommand.removeHirfa('media', scope: hirfaScopeLibrary)), {
      'cmd': 'remove_hirfa',
      'id': 'media',
      'scope': 'library',
      'req': 'r',
    }, reason: 'no version: every version');
    expect(enc(EngineCommand.removeHirfa('media', version: '1.1.0', scope: hirfaScopeLibrary))['version'], '1.1.0');
    expect(enc(EngineCommand.pinHirfa('media')), {'cmd': 'pin_hirfa', 'id': 'media', 'req': 'r'});
    expect(enc(EngineCommand.pinHirfa('media', version: '1.1.0'))['version'], '1.1.0');
    expect(enc(EngineCommand.unpinHirfa('media')), {'cmd': 'unpin_hirfa', 'id': 'media', 'req': 'r'});
    expect(enc(EngineCommand.verifyHiraf()), {'cmd': 'verify_hiraf', 'req': 'r'});
    expect(enc(EngineCommand.importMcp('{}', scope: hirfaScopeProject)), {
      'cmd': 'import_mcp',
      'text': '{}',
      'scope': 'project',
      'req': 'r',
    });
    expect(enc(EngineCommand.testConnection('notes')), {'cmd': 'test_connection', 'id': 'notes', 'req': 'r'});
  });

  test('a late connection_tested completes only the request whose req it echoes', () async {
    final r = ReplyRouter();
    final (testReq, test) = r.open(const Duration(seconds: 5));
    final (listReq, list) = r.open(const Duration(seconds: 5));
    var done = false;
    test.then((_) => done = true);
    // Another test's answer and an unrelated list reply arrive first.
    r.route(
      EngineMessage.fromJson({
        'type': 'connection_tested',
        'req': 'someone-else',
        'result': {'id': 'x'},
      }),
    );
    r.route(ConnectionsMessage(req: listReq, items: const []));
    await Future<void>.delayed(Duration.zero);
    expect(await list, isA<ConnectionsMessage>());
    expect(done, isFalse);
    r.route(
      EngineMessage.fromJson({
        'type': 'connection_tested',
        'req': testReq,
        'result': {'id': 'notes', 'ok': true},
      }),
    );
    expect(((await test) as ConnectionTestedMessage).result.id, 'notes');
  });
}
