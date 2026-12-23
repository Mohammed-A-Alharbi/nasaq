import 'dart:async';
import 'dart:convert';

import 'package:nasaq_desktop/engine/engine_link.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

import 'fake_assign.dart';
import 'fake_env.dart';
import 'fake_execution.dart';
import 'fake_existing.dart';
import 'fake_intake.dart';
import 'fake_plan.dart';

export 'fake_existing.dart';
export 'fake_intake.dart';

/// The stages a [FakeLink] lists: the test stage, then the pipeline, not built yet.
const fakeStages = [
  {
    'id': 'dummy',
    'title': 'Test stage',
    'consumes': ['request'],
    'produces': ['dummy.json'],
    'gate': null,
    'available': true,
  },
  {
    'id': 'intake',
    'title': 'Intake',
    'consumes': ['request', 'sources'],
    'produces': ['request.yaml'],
    'gate': null,
    'available': false,
  },
  {
    'id': 'plan',
    'title': 'Plan',
    'consumes': ['request.yaml'],
    'produces': ['mimar.yaml'],
    'gate': 'G1',
    'available': false,
  },
  {
    'id': 'assign',
    'title': 'Assign',
    'consumes': ['mimar.yaml'],
    'produces': ['mimar-plus.yaml'],
    'gate': 'G2',
    'available': false,
  },
  {
    'id': 'init',
    'title': 'Initialize',
    'consumes': ['mimar-plus.yaml'],
    'produces': ['env.toml', 'env.lock'],
    'gate': 'G3',
    'available': false,
  },
];

/// The roles a [FakeLink] knows, as `nasaq-roles` defines them: `id`, names, purpose, whether
/// it can run, its default binding and fallbacks.
const fakeRoleDefs = [
  {
    'id': 'mukhattit',
    'display': {'en': 'Al-Mukhattit', 'ar': 'المخطِّط'},
    'purpose': 'Turn a task and its sources into a validated MIMAR plan.',
    'available': false,
    'default': 'route:smart',
    'fallback': ['route:balanced'],
  },
  {
    'id': 'muassis',
    'display': {'en': 'Al-Muassis', 'ar': 'المؤسِّس'},
    'purpose': 'Plan and set up the project\'s environment, diagnosing failures along the way.',
    'available': true,
    'default': 'route:balanced',
    'fallback': ['route:fast'],
  },
  {
    'id': 'test',
    'display': {'en': 'Test role', 'ar': 'دور تجريبي'},
    'purpose': 'Summarise any text in one sentence and say which language it is in.',
    'available': true,
    'default': 'route:fast',
    'fallback': ['route:balanced'],
  },
];

/// The capabilities a [FakeLink] knows, as the Hiraf declare them (without `picked` and `skipped`,
/// which [FakeLink.capabilityItems] works out).
const fakeCapabilityDefs = [
  {
    'id': 'document.read',
    'tool': 'document_read',
    'summary': 'Read a PDF or Word document as text.',
    'hirfa': 'documents',
    'effect': 'read',
    'methods': [
      {
        'id': 'pdf-text',
        'kind': 'tool',
        'run': 'local',
        'good_for': ['text PDFs'],
      },
      {
        'id': 'ocr',
        'kind': 'model',
        'run': 'cloud',
        'needs': 'vision',
        'good_for': ['scans'],
      },
    ],
  },
  {
    'id': 'web.search',
    'tool': 'web_search',
    'summary': 'Search the web.',
    'hirfa': 'web',
    'effect': 'read',
    'methods': [
      {'id': 'searxng', 'kind': 'service', 'run': 'self', 'connection': 'searxng'},
      {'id': 'brave', 'kind': 'service', 'run': 'cloud', 'connection': 'brave-search'},
    ],
  },
  {
    'id': 'image.create',
    'tool': 'image_create',
    'summary': 'Make a picture from a description.',
    'hirfa': 'images',
    'effect': 'write',
    'methods': [
      {'id': 'sketch', 'kind': 'tool', 'run': 'local', 'chain_only': true},
      {'id': 'generate', 'kind': 'model', 'run': 'cloud', 'needs': 'image'},
      {
        'id': 'sketch-then-generate',
        'kind': 'chain',
        'run': 'cloud',
        'steps': ['sketch', 'generate'],
      },
    ],
  },
];

/// The connections a [FakeLink] knows: `id`, name, docs, kind and fields.
const fakeConnectionDefs = [
  {
    'id': 'searxng',
    'name': 'SearXNG',
    'docs': 'A search server you run, such as `docker run searxng/searxng`.',
    'hirfa': 'web',
    'kind': 'service',
    'fields': [
      {'name': 'url', 'label': 'Server URL', 'secret': false, 'default': 'http://localhost:8888'},
    ],
  },
  {
    'id': 'brave-search',
    'name': 'Brave Search',
    'docs': 'An API key from api.search.brave.com.',
    'hirfa': 'web',
    'kind': 'service',
    'fields': [
      {'name': 'api_key', 'label': 'API key', 'secret': true, 'default': null},
    ],
  },
];

/// Where a [FakeLink]'s library keeps Hiraf.
const fakeLibrary = '/home/me/.local/share/nasaq/hiraf';

/// The Hiraf a [FakeLink] starts with, as `list_hiraf` shapes them (before on/off is applied):
/// a library Hirfa with two versions, one in the project, and one from `NASAQ_HIRAF`.
List<Map<String, dynamic>> fakeHiraf() => [
  {
    'id': 'media',
    'name': 'Media',
    'version': '1.2.0',
    'description': 'Read documents, search the web and make images.',
    'source': 'library',
    'dir': '$fakeLibrary/media/1.2.0',
    'folder': '$fakeLibrary/media',
    'can_pin': true,
    'can_remove': true,
    'versions': ['1.2.0', '1.1.0'],
    'pinned': null,
    'note': null,
    'skills': ['pdf-reading'],
    'capabilities': ['document.read', 'web.search', 'image.create'],
    'connections': ['searxng', 'brave-search'],
    'env': {
      'state': 'missing',
      'packages': ['pypdf', 'pillow'],
      'failed': <String>[],
      'python': null,
    },
  },
  {
    'id': 'shop-style',
    'name': 'Shop style',
    'version': '0.1.0',
    'description': 'How this shop writes copy.',
    'source': 'project',
    'dir': '/tmp/shop/.nasaq/hiraf/shop-style',
    'folder': '/tmp/shop/.nasaq/hiraf/shop-style',
    'can_pin': false,
    'can_remove': true,
    'versions': <String>[],
    'pinned': null,
    'note': null,
    'skills': ['shop-copy'],
    'capabilities': <String>[],
    'connections': <String>[],
    'env': {'state': 'none', 'packages': <String>[]},
  },
  {
    'id': 'dev-kit',
    'name': 'Dev kit',
    'version': '0.0.1',
    'description': '',
    'source': 'env',
    'dir': '/work/hiraf/dev-kit',
    'folder': '/work/hiraf/dev-kit',
    'can_pin': false,
    'can_remove': false,
    'versions': ['0.0.1'],
    'pinned': null,
    'note': null,
    'skills': <String>[],
    'capabilities': <String>[],
    'connections': <String>[],
    'env': {
      'state': 'ready',
      'packages': ['weasyprint', 'markdown'],
      'failed': ['weasyprint'],
      'python': '/home/me/.local/share/nasaq/envs/py-1a2b/bin/python',
    },
  },
];

/// The getting-started checklist a [FakeLink] starts with, as `nasaq setup --json` prints it on a
/// fresh install with one project: no provider (required), skill packages not prepared, no search.
List<Map<String, dynamic>> fakeSetupItems({bool provider = false}) => [
  {
    'id': 'provider',
    'title': 'Connect a model',
    'ok': provider,
    'required': true,
    'detail': provider ? 'Connected: anthropic' : 'No model provider yet. Paste any API key (Anthropic, OpenAI, OpenRouter, Gemini, Groq…) or use a local Ollama.',
    'fix': provider ? null : {'label': 'Paste an API key', 'command': 'nasaq provider add', 'view': 'settings'},
  },
  {
    'id': 'roles',
    'title': 'Choose a model for each role',
    'ok': provider,
    'required': false,
    'detail': provider
        ? 'Every role has a model it can reach. Change any of them whenever you like.'
        : 'Needs a model provider first.',
    'fix': {'label': 'Open roles', 'command': 'nasaq role list', 'view': 'roles'},
  },
  {
    'id': 'skills',
    'title': 'Prepare skill packages',
    'ok': false,
    'required': false,
    'detail': "Not prepared yet: media. They get prepared the first time they're needed, or now in a minute or two.",
    'fix': {
      'label': 'Prepare now',
      'command': 'nasaq hirfa env',
      'action': {'cmd': 'prepare_hirfa_env'},
    },
  },
  {
    'id': 'search',
    'title': 'Connect web search',
    'ok': false,
    'required': false,
    'detail': 'Agents can still read Stack Overflow and fetch pages. For general web search connect one: LangSearch (free), Brave Search, Tavily or your own SearXNG.',
    'fix': {'label': 'Add a search key', 'command': 'nasaq connect add langsearch', 'view': 'capabilities'},
  },
  {
    'id': 'tools',
    'title': 'Tools on this computer',
    'ok': false,
    'required': false,
    'detail': 'Missing: node (web apps, Cloudflare and Supabase). NASAQ can install them for you (per user) when a task needs them.',
    'fix': null,
  },
  {
    'id': 'project',
    'title': 'Open or create a project',
    'ok': true,
    'required': false,
    'detail': '1 project(s) registered.',
    'fix': null,
  },
];

/// The project folder a [FakeLink] lists and previews: text files by path, and a few others.
Map<String, Object> fakeProjectTree() => {
  'src/main.rs': 'fn main() {\n    println!("hi");\n}\n',
  'src/lib/util.rs': 'pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n',
  'README.md': '# Shop\n\nA small shop.\n\n- one\n- two\n',
  'data.json': '{"name": "shop", "tags": ["a", "b"], "n": 3}\n',
  'Cargo.toml': '[package]\nname = "shop"\n',
  'prices.csv': 'item,price\ntea,3\ncake,5\n',
  '.env': 'TOKEN=secret\n',
  'target/debug/shop.exe': [0x4d, 0x5a, 0, 1],
  'logo.png': base64Decode(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  ),
  'doc.pdf': utf8.encode('%PDF-1.4\n'),
  'blob.bin': [1, 2, 0, 3],
};

/// An engine link for tests: push messages with [emit], read what the app sent in [sent].
///
/// It answers the commands the way `nasaq serve --stdio` does: the board (`list_stages`,
/// `get_layout` / `save_layout`, `run_stage`), rules in two layers (`list_rules`, `read_rule`,
/// `write_rule`, `delete_rule` on [files] and [defaultFiles], with [policyProblem] as the permission
/// check), settings (`get_settings`, `set_setting`, `remove_provider`), the project's files
/// (`list_dir`, `read_file`, `open_path` on [tree]), roles and routes, capabilities and
/// connections (`list_capabilities`, `list_connections`, `add_connection`, `remove_connection`,
/// and `cloud` / `pin.*` / `model.*` settings), and live events (see [record]). Everything else
/// gets `ok`.
class FakeLink implements EngineLink {
  FakeLink() {
    reply = answer;
  }

  final _controller = StreamController<EngineMessage>.broadcast();
  final _exit = Completer<EngineExit>();
  final sent = <EngineCommand>[];

  /// Reply given to [request]; default [answer].
  late EngineMessage Function(EngineCommand c, String req) reply;

  /// This project's rule files by name; a missing name doesn't exist yet.
  final files = <String, String>{};

  /// Your default rule files (`NASAQ.md`, `policy.toml`) by name.
  final defaultFiles = <String, String>{};

  /// The project folder: text (a String) or bytes by relative path.
  Map<String, Object> tree = fakeProjectTree();

  /// Files in [tree] that `read_file` says are too large to preview.
  final tooLarge = <String>{};

  /// Paths `.gitignore` leaves out.
  Set<String> ignored = {'target'};

  /// What `open_path` was asked to open: `path` or `reveal:path`.
  final opened = <String>[];

  /// Your default settings, and this project's (null: inherits).
  final defaultSettings = <String, String?>{'mode': null, 'provider': 'anthropic'};
  final projectSettings = <String, String?>{'mode': null, 'provider': null, 'model': null};
  bool inheritRules = true;

  /// Whether `get_settings` lists `notify` (M11); an older engine doesn't.
  bool notifySetting = true;

  /// Whether the engine knows `sound` (the setting and the command); an older engine doesn't.
  bool soundSupported = true;

  /// The sounds `sound` was asked to play, in order.
  List<String> get sounds => [
    for (final c in sent)
      if (c.cmd == 'sound') c.fields['name'] as String,
  ];

  /// Each provider's default model; the last listed one otherwise.
  final providerDefaults = <String, String>{};

  /// What `write_rule` says about `.nasaq/policy.toml` text; null accepts it.
  String? Function(String text) policyProblem = (_) => null;

  /// The stages `list_stages` returns.
  List<Map<String, dynamic>> stages = fakeStages;

  /// The stored layout `get_layout` returns, and `save_layout` replaces.
  Map<String, dynamic> layout = {
    'schema': 1,
    'nodes': <String, dynamic>{},
    'viewport': {'x': 0, 'y': 0, 'zoom': 1},
  };

  /// The folder's event log.
  final log = <Map<String, dynamic>>[];

  /// Role and route bindings by scope (`project`, `global`), as `set_role` / `set_route` write them.
  final roleBindings = <String, Map<String, String>>{'project': {}, 'global': {}};
  final routeBindings = <String, Map<String, String>>{'project': {}, 'global': {}};

  /// Whether the folder has `.nasaq/project.toml` (`scope: project` fails otherwise).
  bool isProject = true;

  /// The connected providers and their models (`list_providers`, `list_models`).
  Map<String, List<String>> providerModels = {
    'anthropic': ['claude-haiku-5', 'claude-sonnet-5-5'],
    'openai': ['gpt-5', 'gpt-5-mini'],
  };

  /// Whether a role run is in progress (`run_role` then gives `busy`).
  bool roleRunning = false;

  /// The capability settings in each layer: `cloud`, `pin.<capability>` and `model.<ability>`
  /// (a missing key: not set).
  final capabilityDefaults = <String, String>{};
  final capabilityProject = <String, String>{};

  /// The capabilities `list_capabilities` reports, and the connections `list_connections` does.
  List<Map<String, dynamic>> capabilityDefs = fakeCapabilityDefs;
  List<Map<String, dynamic>> connectionDefs = fakeConnectionDefs;

  /// Saved connections: plain values by connection id. Their secrets are in [keychain].
  final connectionValues = <String, Map<String, String>>{};

  /// What the OS keychain holds: `<connection>/<field>` → secret.
  final keychain = <String, String>{};

  /// The installed Hiraf (see [fakeHiraf]); [hirafItems] applies on/off.
  List<Map<String, dynamic>> hiraf = fakeHiraf();

  /// Hiraf turned off for every project, and this project's own choices.
  final hirafOffEverywhere = <String>{};
  final hirafProject = <String, bool>{};

  /// What `inspect_hirfa` finds at each source: `id`, `name`, `version`, `description`, `skills`,
  /// `capabilities` (`[{id, runs}]`), `connections`, `needs`, `imported`.
  final hirfaSources = <String, Map<String, dynamic>>{};

  /// A pin's state for `verify_hiraf` other than the one worked out (`changed`, `unreadable`).
  final pinStates = <String, String>{};

  /// What `test_connection` finds for an MCP connection: `server` and `tools`, or `error`.
  final mcpServers = <String, Map<String, dynamic>>{};

  /// The getting-started checklist `setup_status` reports (see [fakeSetupItems]).
  List<Map<String, dynamic>> setupItems = fakeSetupItems();

  /// Holds `prepare_hirfa_env`'s reply back until it completes, to show progress.
  Completer<void>? prepareGate;

  /// Requests and sources (Istilam).
  late final intake = FakeIntake(this);

  /// The MIMAR plan, its revisions, proposals and G1 (Al-Mukhattit).
  late final plan = FakePlan(this);

  /// MIMAR+ over that plan, its revisions, pins, options and G2 (Al-Muwazzi).
  late final assign = FakeAssign(this);

  /// The environment over that MIMAR+: plans, G3, apply runs and readiness (Al-Muassis).
  late final env = FakeEnv(this);

  /// Reconcile, the fast lane, impact, flows, adoption and history over all of that (M7); answered
  /// once seeded.
  late final existing = FakeExistingLink(this);

  /// One brick at a time, built and verified (M8); answered once [FakeExecutionLink.enabled].
  late final execution = FakeExecutionLink(this);

  /// Why preparing a Hirfa's packages fails, by id.
  final prepareFailures = <String, String>{};

  /// `setup_status`: [setupItems] with the counts and `ready`.
  Map<String, dynamic> setupJson(String? req) => {
    'type': 'setup_status',
    'req': req,
    'items': setupItems,
    'done': setupItems.where((i) => i['ok'] == true).length,
    'total': setupItems.length,
    'ready': setupItems.every((i) => i['ok'] == true || i['required'] != true),
  };

  /// `prepare_hirfa_env`: every enabled Hirfa with packages (or just `id`) gets them, unless it is
  /// in [prepareFailures]; the `skills` item is ticked once none is missing.
  EngineMessage prepareEnv(Map<String, Object?> f, String? req) {
    final id = f['id'] as String?;
    if (id != null && _hirfa(id) == null) {
      return ErrorMessage(req: req, message: 'no Hirfa `$id` here (see `nasaq hirfa list`)');
    }
    final items = <Map<String, dynamic>>[];
    for (final h in hiraf.where((h) => hirfaOn(h['id'] as String) && (id == null || h['id'] == id))) {
      final env = (h['env'] as Map?)?.cast<String, dynamic>();
      if (env == null || env['state'] == 'none') continue;
      final err = prepareFailures[h['id']];
      if (err != null) {
        items.add({'id': h['id'], 'kind': 'python', 'ok': false, 'error': err});
        continue;
      }
      h['env'] = {...env, 'state': 'ready', 'python': '/home/me/.local/share/nasaq/envs/py-1a2b/bin/python'};
      items.add({
        'id': h['id'],
        'kind': 'python',
        'ok': true,
        'dir': '/home/me/.local/share/nasaq/envs/py-1a2b',
        'failed': env['failed'] ?? <String>[],
        'tool': 'uv',
        'secs': 42,
      });
    }
    final missing = hiraf.any((h) => hirfaOn(h['id'] as String) && (h['env'] as Map?)?['state'] == 'missing');
    for (final i in setupItems.where((i) => i['id'] == 'skills')) {
      i['ok'] = !missing;
      if (!missing) i['fix'] = null;
    }
    return EngineMessage.fromJson({'type': 'hirfa_env_prepared', 'req': req, 'items': items});
  }

  /// Whether [id] is on here: this project's choice, else the one for every project.
  bool hirfaOn(String id) => hirafProject[id] ?? !hirafOffEverywhere.contains(id);

  /// The `hiraf` items: an off Hirfa lists no skills, capabilities or connections.
  List<Map<String, dynamic>> get hirafItems => [
    for (final h in hiraf)
      {
        ...h,
        'enabled': hirfaOn(h['id'] as String),
        'disabled_everywhere': hirafOffEverywhere.contains(h['id']),
        'project_enabled': hirafProject[h['id']],
        if (!hirfaOn(h['id'] as String)) ...{
          'skills': <String>[],
          'capabilities': <String>[],
          'connections': <String>[],
        },
      },
  ];

  Map<String, dynamic>? _hirfa(String id, {String? source}) =>
      hiraf.where((h) => h['id'] == id && (source == null || h['source'] == source)).firstOrNull;

  /// `inspect_hirfa`'s answer for [source] in [scope], or why it can't be read.
  (Map<String, dynamic>?, String?) inspect(String source, String scope) {
    final m = hirfaSources[source];
    if (m == null) return (null, "`$source` isn't a folder, a .zip file or a Git URL (https://, ssh:// or git@)");
    final id = m['id'] as String, version = m['version'] as String;
    final project = scope == 'project';
    final dest = project ? '/tmp/shop/.nasaq/hiraf/$id' : '$fakeLibrary/$id/$version';
    final have = _hirfa(id, source: project ? 'project' : 'library');
    final caps = (m['capabilities'] as List? ?? const []).cast<Map<String, dynamic>>();
    return (
      {
        'skills': <String>[],
        'connections': <String>[],
        'needs': <String>[],
        'imported': false,
        'description': '',
        ...m,
        'capabilities': caps,
        'uses_cloud': caps.any((c) => (c['runs'] as List).contains('cloud')),
        'destination': dest,
        'exists': have != null && (project || (have['versions'] as List).contains(version)),
      },
      null,
    );
  }

  /// `install_hirfa`: an installed version fails unless `replace`.
  EngineMessage install(Map<String, Object?> f, String? req) {
    final (p, err) = inspect(f['source'] as String, f['scope'] as String);
    if (p == null) return ErrorMessage(req: req, message: err!);
    final id = p['id'] as String, version = p['version'] as String;
    if (p['exists'] == true && f['replace'] != true) {
      return ErrorMessage(
        req: req,
        message: '$id $version is already installed at ${p['destination']} (replace it to overwrite)',
      );
    }
    final project = f['scope'] == 'project';
    final item = {
      'id': id,
      'name': p['name'],
      'version': version,
      'description': p['description'],
      'source': project ? 'project' : 'library',
      'dir': p['destination'],
      'versions': project ? <String>[] : [version],
      'pinned': null,
      'note': null,
      'skills': p['skills'],
      'capabilities': [for (final c in p['capabilities'] as List) (c as Map)['id']],
      'connections': p['connections'],
    };
    final have = _hirfa(id, source: item['source'] as String);
    if (have == null) {
      hiraf = [...hiraf, item];
    } else if (!project) {
      final versions = {...(have['versions'] as List).cast<String>(), version}.toList()..sort((a, b) => b.compareTo(a));
      have
        ..['versions'] = versions
        ..['version'] = have['pinned'] ?? versions.first
        ..['dir'] = '$fakeLibrary/$id/${have['pinned'] ?? versions.first}';
    } else {
      hiraf = [for (final h in hiraf) h == have ? item : h];
    }
    record('hirfa.installed', {'id': id, 'version': version, 'project': project});
    return EngineMessage.fromJson({'type': 'hirfa_installed', 'req': req, 'hirfa': p});
  }

  /// `remove_hirfa`: one version or all from the library, or the project's copy.
  EngineMessage removeHirfa(Map<String, Object?> f, String? req) {
    final id = f['id'] as String, version = f['version'] as String?;
    if (f['scope'] == 'project') {
      final h = _hirfa(id, source: 'project');
      if (h == null) return ErrorMessage(req: req, message: '$id isn\'t installed');
      hiraf = [...hiraf]..remove(h);
      return EngineMessage.fromJson({
        'type': 'ok',
        'req': req,
        'removed': [h['dir']],
      });
    }
    final h = _hirfa(id, source: 'library');
    final versions = (h?['versions'] as List? ?? const []).cast<String>();
    final gone = versions.where((v) => version == null || v == version).toList();
    if (h == null || gone.isEmpty) {
      return ErrorMessage(req: req, message: '$id ${version ?? ''} isn\'t installed'.trim());
    }
    final left = versions.where((v) => !gone.contains(v)).toList();
    if (left.isEmpty) {
      hiraf = [...hiraf]..remove(h);
    } else {
      h
        ..['versions'] = left
        ..['version'] = left.first
        ..['dir'] = '$fakeLibrary/$id/${left.first}';
    }
    return EngineMessage.fromJson({
      'type': 'ok',
      'req': req,
      'removed': [for (final v in gone) '$fakeLibrary/$id/$v'],
    });
  }

  /// `pin_hirfa`: a library Hirfa's version (the newest when none is given).
  EngineMessage pinHirfa(Map<String, Object?> f, String? req) {
    final id = f['id'] as String;
    final h = _hirfa(id, source: 'library');
    final versions = (h?['versions'] as List? ?? const []).cast<String>();
    final v = f['version'] as String? ?? versions.firstOrNull;
    if (h == null || v == null || !versions.contains(v)) {
      return ErrorMessage(req: req, message: '$id ${f['version'] ?? ''} isn\'t installed'.trim());
    }
    h
      ..['pinned'] = v
      ..['version'] = v
      ..['dir'] = '$fakeLibrary/$id/$v';
    record('hirfa.pinned', {'id': id, 'version': v});
    return EngineMessage.fromJson({
      'type': 'ok',
      'req': req,
      'pin': {'id': id, 'version': v, 'sha256': 'ab12cd34'},
    });
  }

  /// `verify_hiraf`: each pin, installed and unchanged or not.
  List<Map<String, dynamic>> get pinCheckItems => [
    for (final h in hiraf)
      if (h['pinned'] != null)
        () {
          final id = h['id'], v = h['pinned'];
          final state = pinStates[id] ?? ((h['versions'] as List).contains(v) ? 'ok' : 'missing');
          return {
            'id': id,
            'version': v,
            'state': state,
            'detail': switch (state) {
              'ok' => '$id $v',
              'missing' => "$id $v isn't installed",
              'changed' => '$id $v differs from when it was pinned',
              _ => 'permission denied',
            },
          };
        }(),
  ];

  /// `import_mcp`, parsed the way the engine does it (enough of it for tests): `mcpServers`,
  /// `servers` or `mcp.servers`; `${input:…}` values are missing fields, keys and tokens secrets.
  EngineMessage importMcp(Map<String, Object?> f, String? req) {
    Object? j;
    try {
      j = jsonDecode(f['text'] as String);
    } on FormatException catch (e) {
      return ErrorMessage(req: req, message: 'not an MCP config: ${e.message}');
    }
    if (j is! Map) return ErrorMessage(req: req, message: 'not an MCP config: expected an object');
    final servers = (j['mcpServers'] ?? j['servers'] ?? (j['mcp'] is Map ? j['mcp']['servers'] : null)) as Map?;
    if (servers == null) return ErrorMessage(req: req, message: 'no `mcpServers` or `servers` in this config');
    final items = <Map<String, dynamic>>[];
    for (final e in servers.entries) {
      final id = e.key as String;
      final def = (e.value as Map).cast<String, dynamic>();
      final values = <String, dynamic>{...?def['env'] as Map?, ...?def['headers'] as Map?};
      final missing = <String>[], secrets = <String>[];
      final fields = <Map<String, dynamic>>[];
      for (final v in values.entries) {
        final name = v.key.toLowerCase();
        final secret = RegExp('key|token|secret|authorization', caseSensitive: false).hasMatch(v.key);
        final absent = '${v.value}'.contains(r'${input:');
        if (absent) missing.add(name);
        if (secret && !absent) secrets.add(name);
        fields.add({'name': name, 'label': v.key, 'secret': secret || absent, 'default': null});
      }
      connectionDefs = [
        ...connectionDefs.where((c) => c['id'] != id),
        {'id': id, 'name': '$id (MCP)', 'docs': '', 'hirfa': 'mcp-$id', 'kind': 'mcp', 'fields': fields},
      ];
      final connected = missing.isEmpty;
      if (connected) {
        connectionValues[id] = {};
        for (final name in secrets) {
          keychain['$id/$name'] = '${values.entries.firstWhere((v) => v.key.toLowerCase() == name).value}';
        }
      }
      hiraf = [
        ...hiraf.where((h) => h['id'] != 'mcp-$id'),
        {
          'id': 'mcp-$id',
          'name': '$id (MCP)',
          'version': '0.1.0',
          'description': 'Imported MCP server',
          'source': f['scope'] == 'project' ? 'project' : 'library',
          'dir': '$fakeLibrary/mcp-$id/0.1.0',
          'folder': f['scope'] == 'project' ? '$fakeLibrary/mcp-$id/0.1.0' : '$fakeLibrary/mcp-$id',
          'can_pin': f['scope'] != 'project',
          'can_remove': true,
          'versions': ['0.1.0'],
          'pinned': null,
          'note': null,
          'skills': <String>[],
          'capabilities': ['mcp.$id'],
          'connections': [id],
        },
      ];
      items.add({
        'id': id,
        'name': id,
        'hirfa': 'mcp-$id',
        'capability': 'mcp.$id',
        'transport': def['url'] != null ? 'http' : 'stdio',
        'connected': connected,
        'missing': missing,
        'secrets': secrets,
        'notes': [if (def['disabled'] == true) 'marked disabled in the config; imported anyway'],
      });
    }
    return EngineMessage.fromJson({'type': 'mcp_imported', 'req': req, 'items': items});
  }

  /// `test_connection`: the server in [mcpServers], once the connection is set up.
  EngineMessage testConnection(String id, String? req) {
    final def = connectionDefs.where((c) => c['id'] == id).firstOrNull;
    if (def == null) return ErrorMessage(req: req, message: 'no installed Hirfa defines the connection `$id`');
    if (!connectionValues.containsKey(id)) {
      return ErrorMessage(req: req, message: '`$id` isn\'t set up: run `nasaq connect add $id`');
    }
    if (def['kind'] != 'mcp') {
      return EngineMessage.fromJson({
        'type': 'connection_tested',
        'req': req,
        'result': {
          'id': id,
          'ok': true,
          'kind': 'service',
          'detail': 'set up; a service is checked the first time a capability uses it',
        },
      });
    }
    final server =
        mcpServers[id] ??
        {
          'server': {'name': id, 'version': '1.0.0', 'protocol': '2026-07-28'},
          'tools': [],
        };
    if (server['error'] != null) return ErrorMessage(req: req, message: server['error'] as String);
    record('connection.tested', {'id': id, 'ok': true});
    return EngineMessage.fromJson({
      'type': 'connection_tested',
      'req': req,
      'result': {'id': id, 'ok': true, 'kind': 'mcp', 'summary_updated': def['hirfa'] == 'mcp-$id', ...server},
    });
  }

  /// The privacy in force: the project's, else your default, else `ask`.
  String get cloud => capabilityProject['cloud'] ?? capabilityDefaults['cloud'] ?? 'ask';

  /// Why [m] of [cap] can't run now, or null when it can.
  String? _cantRun(Map<String, dynamic> cap, Map<String, dynamic> m) {
    if (m['run'] == 'cloud' && cloud == 'never') return 'it runs in the cloud and this project says `cloud = never`';
    final conn = m['connection'] as String?;
    if (conn != null && !connectionValues.containsKey(conn)) {
      return '$conn isn\'t connected (`nasaq connect add $conn`)';
    }
    if (m['kind'] == 'chain') {
      for (final step in (m['steps'] as List).cast<String>()) {
        final sm = (cap['methods'] as List).cast<Map<String, dynamic>>().firstWhere((x) => x['id'] == step);
        final why = _cantRun(cap, sm);
        if (why != null) return 'step $step: $why';
      }
    }
    return null;
  }

  /// The `capabilities` items: what each would use now (the pin when it can run, else the first
  /// method that can), and why the others wouldn't.
  List<Map<String, dynamic>> get capabilityItems => [for (final cap in capabilityDefs) _capabilityItem(cap)];

  Map<String, dynamic> _capabilityItem(Map<String, dynamic> cap) {
    final methods = (cap['methods'] as List).cast<Map<String, dynamic>>();
    final pin = capabilityProject['pin.${cap['id']}'] ?? capabilityDefaults['pin.${cap['id']}'];
    final order = [...methods.where((m) => m['id'] == pin), ...methods.where((m) => m['id'] != pin)];
    Map<String, dynamic>? picked;
    final skipped = <Map<String, String>>[];
    for (final m in order) {
      if (m['chain_only'] == true) continue;
      final why = _cantRun(cap, m);
      if (why != null) {
        skipped.add({'method': m['id'] as String, 'reason': why});
      } else if (picked == null) {
        final steps = m['kind'] == 'chain' ? (m['steps'] as List).cast<String>() : [m['id'] as String];
        picked = {
          'method': m['id'],
          'steps': steps,
          'runs': [for (final st in steps) methods.firstWhere((x) => x['id'] == st)['run']],
        };
      } else {
        skipped.add({'method': m['id'] as String, 'reason': 'a method earlier in the order can run'});
      }
    }
    return {
      ...cap,
      'methods': [
        for (final m in methods)
          {'connection': null, 'needs': null, 'chain_only': false, 'steps': <String>[], 'good_for': <String>[], ...m},
      ],
      'picked': picked,
      'skipped': skipped,
    };
  }

  /// The `connections` items. Secret values are never sent, only whether they're set.
  List<Map<String, dynamic>> get connectionItems => [
    for (final c in connectionDefs)
      {
        ...c,
        'connected': connectionValues.containsKey(c['id']),
        'fields': [
          for (final f in (c['fields'] as List).cast<Map<String, dynamic>>())
            {
              ...f,
              'value': f['secret'] == true ? null : connectionValues[c['id']]?[f['name']],
              'set': f['secret'] == true
                  ? keychain.containsKey('${c['id']}/${f['name']}')
                  : connectionValues[c['id']]?.containsKey(f['name']) == true,
            },
        ],
      },
  ];

  /// `add_connection`, checked like the engine: plain fields take their default, a secret is required.
  EngineMessage addConnection(Map<String, Object?> f, String? req) {
    final id = f['id'] as String;
    final def = connectionDefs.where((c) => c['id'] == id).firstOrNull;
    if (def == null) return ErrorMessage(req: req, message: 'no installed Hirfa defines the connection `$id`');
    final given = (f['values'] as Map).cast<String, String>();
    final fields = (def['fields'] as List).cast<Map<String, dynamic>>();
    for (final k in given.keys) {
      if (!fields.any((x) => x['name'] == k)) return ErrorMessage(req: req, message: '`$id` has no field `$k`');
    }
    final values = <String, String>{}, secrets = <String, String>{};
    for (final field in fields) {
      final name = field['name'] as String;
      final v = given[name]?.trim();
      final value = v == null || v.isEmpty ? field['default'] as String? : v;
      if (value == null) return ErrorMessage(req: req, message: '`$id` needs ${field['label']}');
      (field['secret'] == true ? secrets : values)[name] = value;
    }
    connectionValues[id] = values;
    for (final e in secrets.entries) {
      keychain['$id/${e.key}'] = e.value;
    }
    record('connection.added', {'id': id});
    return OkMessage(req);
  }

  /// `remove_connection`: its secrets leave the keychain.
  EngineMessage removeConnection(String id, String? req) {
    if (connectionValues.remove(id) == null) return ErrorMessage(req: req, message: '`$id` isn\'t connected');
    keychain.removeWhere((k, _) => k.startsWith('$id/'));
    record('connection.removed', {'id': id});
    return OkMessage(req);
  }

  /// What the model a role resolves to, following the engine: the binding as set, then the
  /// role's fallbacks; a route that isn't set, or a provider that isn't connected, is skipped.
  Map<String, dynamic> resolveRole(Map<String, dynamic> def) {
    final id = def['id'] as String;
    final set = roleBindings['project']![id] ?? roleBindings['global']![id];
    final chain = [set ?? def['default'] as String, ...(def['fallback'] as List).cast<String>()];
    final skipped = <String>[];
    for (final (i, b) in chain.indexed) {
      String? model = b;
      String? route;
      if (b.startsWith('route:')) {
        route = b.substring(6);
        model = routeBindings['project']![route] ?? routeBindings['global']![route];
        if (model == null) {
          skipped.add("$b: the route isn't set (`nasaq route set $route`)");
          continue;
        }
      }
      final p = model.split(':').first;
      if (!providerModels.containsKey(p)) {
        skipped.add("$b: $p isn't connected (`nasaq provider add $p`)");
        continue;
      }
      return {
        'provider': p,
        'model': model.substring(p.length + 1),
        'binding': b,
        'source': i == 0 && set != null ? (roleBindings['project']![id] != null ? 'project' : 'global') : 'default',
        'route': route,
        'skipped': skipped,
      };
    }
    if (providerModels.isEmpty) return {'error': 'no provider is connected (`nasaq provider add`)'};
    final p = providerModels.keys.first;
    return {
      'provider': p,
      'model': providerModels[p]!.last,
      'binding': '$p:${providerModels[p]!.last}',
      'source': 'fallback',
      'route': null,
      'skipped': skipped,
    };
  }

  /// The `roles` items, shaped like the engine's.
  List<Map<String, dynamic>> get roleItems => [
    for (final d in fakeRoleDefs)
      {
        ...d,
        'binding': roleBindings['project']![d['id']] ?? roleBindings['global']![d['id']] ?? d['default'] as String,
        'source': roleBindings['project']![d['id']] != null
            ? 'project'
            : roleBindings['global']![d['id']] != null
            ? 'global'
            : 'default',
        'resolved': resolveRole(d),
      },
  ];

  /// The `routes` items: fast, balanced, smart, then any other set.
  /// How unset routes are filled, as `set_route_strategy` writes it.
  String routeStrategy = 'quality';

  List<Map<String, dynamic>> get routeItems {
    final names = ['fast', 'balanced', 'smart'];
    for (final m in routeBindings.values) {
      for (final k in m.keys) {
        if (!names.contains(k)) names.add(k);
      }
    }
    return [
      for (final n in names)
        {
          'route': n,
          'model': routeBindings['project']![n] ?? routeBindings['global']![n],
          'source': routeBindings['project']![n] != null
              ? 'project'
              : routeBindings['global']![n] != null
              ? 'global'
              : 'unset',
          'strategy': routeStrategy,
        },
    ];
  }

  /// Plays a `run_role` the way the engine streams it: the first answer misses fields and is
  /// rejected, the second is accepted.
  void playRoleRun(String role, {bool fail = false}) {
    final r = resolveRole(fakeRoleDefs.firstWhere((d) => d['id'] == role));
    emitJson({'type': 'role_started', 'role': role});
    emitJson({'type': 'role_attempt', 'role': role, 'attempt': 1, 'max': 3});
    emitJson({
      'type': 'role_rejected',
      'role': role,
      'attempt': 1,
      'errors': ['"language" is a required property', '"words" is a required property'],
    });
    emitJson({'type': 'role_attempt', 'role': role, 'attempt': 2, 'max': 3});
    emitJson({
      'type': 'role_finished',
      'role': role,
      'outcome': fail ? 'failed' : 'done',
      'provider': r['provider'],
      'model': r['model'],
      'source': r['source'],
      'skipped': r['skipped'] ?? [],
      if (!fail) 'output': {'summary': 'A greeting.', 'language': 'en', 'words': 2},
      if (!fail) 'attempts': 2,
      if (fail) 'error': 'the answer still didn\'t match the schema after 3 attempts',
      'input_tokens': 100,
      'output_tokens': 20,
    });
    roleRunning = false;
  }

  /// Whether `event` messages are pushed.
  bool subscribed = false;
  int _runs = 0;

  void emit(EngineMessage m) => _controller.add(m);
  void emitJson(Map<String, dynamic> j) => emit(EngineMessage.fromJson(j));
  void crash(int code, List<String> tail) => _exit.complete(EngineExit(code: code, stderrTail: tail));

  /// Appends an event to the log and pushes it while subscribed.
  Map<String, dynamic> record(String kind, [Map<String, dynamic> payload = const {}]) {
    final e = {'seq': log.length + 1, 'ts_ms': 1700000000000 + log.length, 'kind': kind, 'payload': payload};
    log.add(e);
    if (subscribed) emitJson({'type': 'event', 'item': e});
    return e;
  }

  /// The engine's answer to [c].
  EngineMessage answer(EngineCommand c, String? req) {
    final f = c.fields;
    switch (c.cmd) {
      case 'events':
        final after = (f['after'] as int?) ?? 0;
        final limit = (f['limit'] as int?) ?? 200;
        return EngineMessage.fromJson({
          'type': 'events',
          'req': req,
          'items': log.where((e) => (e['seq'] as int) > after).take(limit).toList(),
        });
      case 'subscribe_events':
        final after = f['after'] as int?;
        // `ok` goes out first, then the replay (the reply itself is emitted in the next microtask).
        scheduleMicrotask(
          () => scheduleMicrotask(() {
            for (final e in log.where((e) => after != null && (e['seq'] as int) > after)) {
              emitJson({'type': 'event', 'item': e});
            }
            subscribed = true;
          }),
        );
        return OkMessage(req);
      case 'unsubscribe_events':
        subscribed = false;
        return OkMessage(req);
      case 'list_stages':
        return EngineMessage.fromJson({'type': 'stages', 'req': req, 'items': stages});
      case 'get_layout':
        return EngineMessage.fromJson({'type': 'layout', 'req': req, 'layout': layout});
      case 'save_layout':
        layout = (f['layout'] as Map).cast<String, dynamic>();
        return OkMessage(req);
      case 'list_rules':
        return EngineMessage.fromJson({'type': 'rules', 'req': req, 'items': ruleItems});
      case 'read_rule':
        final name = f['name'] as String;
        final scope = f['scope'] == 'default' ? 'default' : 'project';
        final layer = scope == 'default' ? defaultFiles : files;
        if (!ruleItems.any((r) => r['scope'] == scope && r['name'] == name)) {
          return ErrorMessage(req: req, message: 'no rule file named `$name`');
        }
        return EngineMessage.fromJson({
          'type': 'rule',
          'req': req,
          'scope': scope,
          'name': name,
          'path': rulePath(scope, name),
          'text': layer[name] ?? '',
          'read_only': name == '.nasaq/project.toml',
        });
      case 'write_rule':
        final name = f['name'] as String;
        final scope = f['scope'] == 'default' ? 'default' : 'project';
        final layer = scope == 'default' ? defaultFiles : files;
        if (name == '.nasaq/project.toml') {
          return ErrorMessage(req: req, message: '.nasaq/project.toml is managed by NASAQ');
        }
        String text;
        if (f['create'] == true) {
          if (layer.containsKey(name)) return ErrorMessage(req: req, message: '$name already exists');
          if (f['from'] == 'default') {
            final base = defaultFiles[name == '.nasaq/policy.toml' ? 'policy.toml' : name];
            if (base == null) {
              return ErrorMessage(req: req, message: 'you have no default ${name.split('/').last} yet');
            }
            text = base;
          } else {
            text = 'starter for $name\n';
          }
        } else {
          text = f['text'] as String;
        }
        final problem = name.endsWith('policy.toml') ? policyProblem(text) : null;
        if (problem != null) return ErrorMessage(req: req, message: problem);
        layer[name] = text;
        return OkMessage(req);
      case 'delete_rule':
        final name = f['name'] as String;
        if (f['scope'] == 'default') {
          return ErrorMessage(req: req, message: 'only a project\'s rule files can be removed');
        }
        if (name == '.nasaq/project.toml') {
          return ErrorMessage(req: req, message: "`.nasaq/project.toml` is managed by NASAQ and can't be removed here");
        }
        files.remove(name);
        return OkMessage(req);
      case 'get_settings':
        return EngineMessage.fromJson(settingsJson(req));
      case 'set_setting':
        return setSetting(f, req);
      case 'list_capabilities':
        return EngineMessage.fromJson({'type': 'capabilities', 'req': req, 'items': capabilityItems});
      case 'list_connections':
        return EngineMessage.fromJson({'type': 'connections', 'req': req, 'items': connectionItems});
      case 'add_connection':
        return addConnection(f, req);
      case 'remove_connection':
        return removeConnection(f['id'] as String, req);
      case 'test_connection':
        return testConnection(f['id'] as String, req);
      case 'list_hiraf':
        return EngineMessage.fromJson({'type': 'hiraf', 'req': req, 'items': hirafItems});
      case 'setup_status':
        return EngineMessage.fromJson(setupJson(req));
      case 'add_provider':
        // A key ticks the provider, and the roles can reach a model.
        for (final i in setupItems.where((i) => i['id'] == 'provider' || i['id'] == 'roles')) {
          i
            ..['ok'] = true
            ..['detail'] = i['id'] == 'provider' ? 'Connected: anthropic' : 'Every role has a model it can reach.';
          if (i['id'] == 'provider') i['fix'] = null;
        }
        return OkMessage(req);
      case 'prepare_hirfa_env':
        return prepareEnv(f, req);
      case 'inspect_hirfa':
        final (p, err) = inspect(f['source'] as String, f['scope'] as String);
        if (p == null) return ErrorMessage(req: req, message: err!);
        return EngineMessage.fromJson({'type': 'hirfa_preview', 'req': req, 'hirfa': p});
      case 'install_hirfa':
        return install(f, req);
      case 'set_hirfa_enabled':
        final id = f['id'] as String;
        if (_hirfa(id) == null) return ErrorMessage(req: req, message: 'no Hirfa `$id` here (see `nasaq hirfa list`)');
        final on = f['enabled'] as bool;
        if (f['scope'] == 'project') {
          hirafProject[id] = on;
        } else if (on) {
          hirafOffEverywhere.remove(id);
        } else {
          hirafOffEverywhere.add(id);
        }
        return OkMessage(req);
      case 'remove_hirfa':
        return removeHirfa(f, req);
      case 'pin_hirfa':
        return pinHirfa(f, req);
      case 'unpin_hirfa':
        final h = _hirfa(f['id'] as String, source: 'library');
        if (h != null) {
          final versions = (h['versions'] as List).cast<String>();
          h
            ..['pinned'] = null
            ..['version'] = versions.first
            ..['dir'] = '$fakeLibrary/${h['id']}/${versions.first}';
        }
        return OkMessage(req);
      case 'verify_hiraf':
        return EngineMessage.fromJson({'type': 'hiraf_verified', 'req': req, 'items': pinCheckItems});
      case 'import_mcp':
        return importMcp(f, req);
      case 'remove_provider':
        final name = f['name'] as String;
        if (providerModels.remove(name) == null) return ErrorMessage(req: req, message: 'no provider named `$name`');
        if (defaultSettings['provider'] == name) defaultSettings['provider'] = providerModels.keys.firstOrNull;
        return OkMessage(req);
      case 'list_dir':
        return listDir(f['path'] as String? ?? '', req);
      case 'read_file':
        return readFile(f['path'] as String, f['max_bytes'] as int?, req);
      case 'open_path':
        final path = f['path'] as String;
        if (!tree.keys.any((k) => k == path || k.startsWith('$path/'))) {
          return ErrorMessage(req: req, message: '`$path` doesn\'t exist');
        }
        opened.add(f['reveal'] == true ? 'reveal:$path' : path);
        return OkMessage(req);
      case 'run_stage':
        final stage = stages.where((s) => s['id'] == f['stage']).firstOrNull;
        if (stage == null || stage['available'] != true) {
          return ErrorMessage(req: req, message: '${f['stage']} is not built yet');
        }
        return OkMessage(req, run: 'run-${++_runs}');
      case 'list_roles':
        return EngineMessage.fromJson({'type': 'roles', 'req': req, 'items': roleItems});
      case 'list_routes':
        return EngineMessage.fromJson({'type': 'routes', 'req': req, 'items': routeItems});
      case 'list_providers':
        return EngineMessage.fromJson({
          'type': 'providers',
          'req': req,
          'items': [
            for (final p in providerModels.keys)
              {
                'name': p,
                'kind': p,
                'default_model': providerDefaults[p] ?? providerModels[p]!.last,
                'is_default': p == (defaultSettings['provider'] ?? providerModels.keys.firstOrNull),
              },
          ],
        });
      case 'list_models':
        final p = f['provider'] as String? ?? providerModels.keys.first;
        final items = providerModels[p];
        if (items == null) return ErrorMessage(req: req, message: 'no provider named $p');
        return EngineMessage.fromJson({'type': 'models', 'req': req, 'provider': p, 'items': items});
      case 'set_route_strategy':
        final v = f['strategy'] as String?;
        if (v != null && !const ['quality', 'cost', 'local', 'off'].contains(v)) {
          return ErrorMessage(req: req, message: '`$v`: use quality, cost, local, off or default');
        }
        routeStrategy = v ?? 'quality';
        return OkMessage(req);
      case 'set_role' || 'set_route':
        final isRole = c.cmd == 'set_role';
        final name = f[isRole ? 'role' : 'route'] as String;
        final binding = f['binding'] as String?;
        final scope = f['scope'] == 'project' ? 'project' : 'global';
        if (isRole && !fakeRoleDefs.any((d) => d['id'] == name)) {
          return ErrorMessage(req: req, message: 'no role named `$name`');
        }
        if (!isRole && binding != null && binding.startsWith('route:')) {
          return ErrorMessage(req: req, message: 'a route has to point at a model (provider:model), not another route');
        }
        if (binding != null && !binding.contains(':')) {
          return ErrorMessage(req: req, message: '`$binding`: use provider:model or route:<name>');
        }
        if (scope == 'project' && !isProject) {
          return ErrorMessage(
            req: req,
            message: "this folder isn't a project yet: `nasaq project add .` first, or leave out --project",
          );
        }
        final map = (isRole ? roleBindings : routeBindings)[scope]!;
        final from = binding == null ? map.remove(name) : map[name];
        if (binding != null) map[name] = binding;
        record('${isRole ? 'role' : 'route'}.binding_changed', {
          isRole ? 'role' : 'route': name,
          'scope': scope,
          'from': from,
          'to': binding,
        });
        return EngineMessage.fromJson({'type': 'ok', 'req': req, 'from': from});
      case 'sound':
        if (!soundSupported) return ErrorMessage(req: req, code: 'unknown_command', message: 'unknown command');
        final on = (projectSettings['sound'] ?? defaultSettings['sound'] ?? 'on') != 'off';
        return EngineMessage.fromJson({
          'type': 'sound',
          'req': req,
          'name': f['name'],
          'result': on ? 'played' : 'off',
        });
      case 'run_role':
        final def = fakeRoleDefs.where((d) => d['id'] == f['role']).firstOrNull;
        if (def == null) return ErrorMessage(req: req, message: 'no role named `${f['role']}`');
        if (def['available'] != true) {
          return ErrorMessage(req: req, message: "role `${f['role']}` can't run yet: its stage isn't built");
        }
        if ((f['input'] as String? ?? '').trim().isEmpty) {
          return ErrorMessage(req: req, message: '`run_role` needs `input` text');
        }
        if (roleRunning) return ErrorMessage(req: req, code: 'busy', message: 'a role is already running');
        roleRunning = true;
        return OkMessage(req);
      default:
        return execution.reply(c, req) ??
            existing.reply(c, req) ??
            intake.reply(c, req) ??
            env.reply(c, req) ??
            assign.reply(c, req) ??
            plan.reply(c, req) ??
            OkMessage(req);
    }
  }

  /// Where a rule file lives, as the engine says.
  String rulePath(String scope, String name) => scope == 'default' ? '/home/me/.config/nasaq/$name' : '/tmp/shop/$name';

  /// The `rules` items: your defaults, then this project's files, shaped like the engine's.
  List<Map<String, dynamic>> get ruleItems => [
    for (final (kind, name) in [('instructions', 'NASAQ.md'), ('policy', 'policy.toml')])
      {
        'scope': 'default',
        'kind': kind,
        'name': name,
        'path': rulePath('default', name),
        'exists': defaultFiles.containsKey(name),
        'truncated': false,
        'starter': true,
      },
    for (final (kind, name) in [
      ('instructions', 'NASAQ.md'),
      ('instructions', 'AGENTS.md'),
      ('instructions', 'CLAUDE.md'),
      ('policy', '.nasaq/policy.toml'),
      ('project', '.nasaq/project.toml'),
    ])
      {
        'scope': 'project',
        'kind': kind,
        'name': name,
        'path': rulePath('project', name),
        'exists': kind == 'project' ? isProject : files.containsKey(name),
        'truncated': false,
        'starter': name == 'NASAQ.md' || kind == 'policy',
        if (kind == 'policy') 'inherit': inheritRules,
      },
  ];

  /// The `settings` reply, shaped like the engine's.
  Map<String, dynamic> settingsJson(String? req) {
    final provider = defaultSettings['provider'];
    String? modelOf(String? p) => p == null ? null : providerDefaults[p] ?? providerModels[p]?.last;
    final effectiveProvider = projectSettings['provider'] ?? provider;
    return {
      'type': 'settings',
      'req': req,
      'project': isProject,
      'items': [
        {
          'key': 'mode',
          'default': defaultSettings['mode'],
          'project': projectSettings['mode'],
          'effective': projectSettings['mode'] ?? defaultSettings['mode'] ?? 'ask',
          'error': null,
          'choices': ['plan', 'ask', 'auto', 'bypass'],
        },
        {'key': 'inherit_rules', 'default': true, 'project': inheritRules, 'effective': inheritRules},
        {
          'key': 'provider',
          'default': provider,
          'project': projectSettings['provider'],
          'effective': effectiveProvider,
          'choices': providerModels.keys.toList(),
        },
        {
          'key': 'model',
          'default': modelOf(provider),
          'project': projectSettings['model'],
          'effective': projectSettings['model'] ?? modelOf(effectiveProvider),
        },
        {
          'key': 'budget_cap',
          'default': defaultSettings['budget_cap'] == null ? null : double.parse(defaultSettings['budget_cap']!),
          'project': projectSettings['budget_cap'] == null ? null : double.parse(projectSettings['budget_cap']!),
          'effective': (projectSettings['budget_cap'] ?? defaultSettings['budget_cap']) == null
              ? null
              : double.parse((projectSettings['budget_cap'] ?? defaultSettings['budget_cap'])!),
        },
        {
          'key': 'cloud',
          'default': capabilityDefaults['cloud'] ?? 'ask',
          'project': capabilityProject['cloud'],
          'effective': cloud,
          'choices': ['never', 'ask', 'allow'],
        },
        if (notifySetting)
          {
            'key': 'notify',
            'default': defaultSettings['notify'],
            'project': projectSettings['notify'],
            'effective': projectSettings['notify'] ?? defaultSettings['notify'] ?? 'on',
            'choices': ['on', 'off', ...fakeNoticeKinds],
            'os': execution.os,
            'os_reason': execution.osReason,
          },
        if (soundSupported)
          {
            'key': 'sound',
            'default': defaultSettings['sound'],
            'project': projectSettings['sound'],
            'effective': projectSettings['sound'] ?? defaultSettings['sound'] ?? 'on',
            'choices': ['on', 'off'],
          },
        for (final k in ({
          ...capabilityDefaults.keys,
          ...capabilityProject.keys,
        }.where((k) => k != 'cloud').toList()..sort()))
          {
            'key': k,
            'default': capabilityDefaults[k],
            'project': capabilityProject[k],
            'effective': capabilityProject[k] ?? capabilityDefaults[k],
          },
      ],
      'files': {
        'default_policy': '/home/me/.config/nasaq/policy.toml',
        'default_instructions': '/home/me/.config/nasaq/NASAQ.md',
        'project_policy': '/tmp/shop/.nasaq/policy.toml',
        'project': '/tmp/shop/.nasaq/project.toml',
      },
    };
  }

  /// `set_setting`, checked like the engine checks it.
  EngineMessage setSetting(Map<String, Object?> f, String? req) {
    final key = f['key'] as String;
    final scope = f['scope'] == 'project' ? 'project' : 'default';
    final value = (f['value'] as String?)?.trim();
    final v = value == null || value.isEmpty ? null : value;
    String? from;
    switch ((key, scope)) {
      case ('mode', _):
        if (v != null && !['plan', 'ask', 'auto', 'bypass'].contains(v)) {
          return ErrorMessage(req: req, message: 'unknown mode `$v` (plan, ask, auto or bypass)');
        }
        final m = scope == 'default' ? defaultSettings : projectSettings;
        from = m['mode'];
        m['mode'] = v;
      case ('inherit_rules', 'project'):
        if (v != null && v != 'true' && v != 'false') {
          return ErrorMessage(req: req, message: '`inherit_rules` is true or false, not `$v`');
        }
        from = inheritRules ? null : 'false';
        inheritRules = v != 'false';
      case ('inherit_rules', _):
        return ErrorMessage(req: req, message: '`inherit_rules` is a project setting');
      case ('notify', _) when notifySetting:
        final problem = fakeNotifyProblem(v);
        if (problem != null) return ErrorMessage(req: req, message: problem);
        final m = scope == 'default' ? defaultSettings : projectSettings;
        from = m['notify'];
        m['notify'] = v;
        execution.notify = projectSettings['notify'] ?? defaultSettings['notify'] ?? 'on';
      case ('sound', _) when soundSupported:
        if (v != null && v != 'on' && v != 'off') {
          return ErrorMessage(req: req, message: '`sound` is on or off, not `$v`');
        }
        final m = scope == 'default' ? defaultSettings : projectSettings;
        from = m['sound'];
        m['sound'] = v;
      case ('budget_cap', _):
        final n = v == null ? null : double.tryParse(v.replaceFirst(r'$', ''));
        if (v != null && (n == null || n < 0)) {
          return ErrorMessage(req: req, message: '`budget_cap` is an amount in USD, such as 20');
        }
        final m = scope == 'default' ? defaultSettings : projectSettings;
        from = m['budget_cap'];
        m['budget_cap'] = n?.toString();
      case ('provider', 'default'):
        if (v == null) return ErrorMessage(req: req, message: "the default provider can't be empty");
        if (!providerModels.containsKey(v)) return ErrorMessage(req: req, message: 'no provider named `$v`');
        from = defaultSettings['provider'];
        defaultSettings['provider'] = v;
      case ('model', 'default'):
        if (v == null) return ErrorMessage(req: req, message: "the default model can't be empty");
        final p = defaultSettings['provider'];
        if (p == null) return ErrorMessage(req: req, message: 'connect a provider first');
        from = providerDefaults[p] ?? providerModels[p]?.last;
        providerDefaults[p] = v;
      case ('provider' || 'model', 'project'):
        if (!isProject) {
          return ErrorMessage(
            req: req,
            message: "this folder isn't a project yet: add it as a project first, or change the default instead",
          );
        }
        if (key == 'provider' && v != null && !providerModels.containsKey(v)) {
          return ErrorMessage(req: req, message: 'no provider named `$v`');
        }
        from = projectSettings[key];
        projectSettings[key] = v;
      case _ when key == 'cloud' || key.startsWith('pin.') || key.startsWith('model.'):
        final problem = _checkCapabilitySetting(key, v);
        if (problem != null) return ErrorMessage(req: req, message: problem);
        if (scope == 'project' && !isProject) {
          return ErrorMessage(
            req: req,
            message: "this folder isn't a project yet: add it as a project first, or change the default instead",
          );
        }
        final m = scope == 'default' ? capabilityDefaults : capabilityProject;
        from = v == null ? m.remove(key) : m[key];
        if (v != null) m[key] = v;
      default:
        return ErrorMessage(req: req, message: 'unknown setting `$key` (mode, inherit_rules, provider or model)');
    }
    record('setting.changed', {'key': key, 'scope': scope, 'from': from, 'to': v});
    return EngineMessage.fromJson({'type': 'ok', 'req': req, 'from': from});
  }

  /// What the engine says about [value] for a capability setting, or null when it is fine.
  String? _checkCapabilitySetting(String key, String? value) {
    if (value == null) return null;
    if (key == 'cloud') {
      return ['never', 'ask', 'allow'].contains(value) ? null : '`cloud` is never, ask or allow, not `$value`';
    }
    if (key.startsWith('pin.')) {
      final cap = key.substring(4);
      final def = capabilityDefs.where((c) => c['id'] == cap).firstOrNull;
      if (def == null) return 'no installed capability `$cap`';
      final m = (def['methods'] as List).cast<Map<String, dynamic>>().where((m) => m['id'] == value).firstOrNull;
      if (m == null) return '`$cap` has no method `$value`';
      if (m['chain_only'] == true) return '`$value` only runs inside a chain of `$cap`';
      return null;
    }
    final needs = key.substring(6);
    if (!['text', 'vision', 'image', 'embed'].contains(needs)) {
      return '`model.$needs`: the model capabilities are text, vision, image, embed';
    }
    final i = value.indexOf(':');
    if (i < 0) return 'write the model as provider:model';
    if (!providerModels.containsKey(value.substring(0, i))) return 'no provider named `${value.substring(0, i)}`';
    return null;
  }

  static bool _isSecret(String path) {
    final name = path.split('/').last;
    return name == '.env' || name.startsWith('.env.') || name.endsWith('.pem') || name.endsWith('.key');
  }

  bool _ignored(String path) => ignored.any((i) => path == i || path.startsWith('$i/'));

  /// `list_dir` on [tree]: folders first, then files, by name.
  EngineMessage listDir(String path, String? req) {
    final prefix = path.isEmpty ? '' : '$path/';
    if (path.isNotEmpty && !tree.keys.any((k) => k.startsWith(prefix))) {
      return ErrorMessage(req: req, message: '`$path` doesn\'t exist');
    }
    final dirs = <String>{}, fileNames = <String>{};
    for (final k in tree.keys) {
      if (!k.startsWith(prefix)) continue;
      final rest = k.substring(prefix.length);
      final i = rest.indexOf('/');
      if (i >= 0) {
        dirs.add(rest.substring(0, i));
      } else {
        fileNames.add(rest);
      }
    }
    int byName(String a, String b) => a.toLowerCase().compareTo(b.toLowerCase());
    Map<String, dynamic> entry(String name, bool dir) {
      final p = '$prefix$name';
      final v = tree[p];
      return {
        'name': name,
        'path': p,
        'kind': dir ? 'dir' : 'file',
        'size': dir ? null : (v is String ? utf8.encode(v).length : (v as List).length),
        'ignored': _ignored(p),
        'secret': !dir && _isSecret(p),
        'link': false,
      };
    }

    return EngineMessage.fromJson({
      'type': 'dir',
      'req': req,
      'path': path,
      'items': [
        for (final d in dirs.toList()..sort(byName)) entry(d, true),
        for (final f in fileNames.toList()..sort(byName)) entry(f, false),
      ],
      'truncated': false,
    });
  }

  static const _languages = {
    'rs': 'rust',
    'dart': 'dart',
    'json': 'json',
    'toml': 'toml',
    'yaml': 'yaml',
    'yml': 'yaml',
    'md': 'markdown',
    'js': 'javascript',
    'py': 'python',
  };

  /// `read_file` on [tree], with the engine's kinds and text limit.
  EngineMessage readFile(String path, int? maxBytes, String? req) {
    final v = tree[path];
    if (v == null) return ErrorMessage(req: req, message: '`$path` doesn\'t exist');
    final name = path.split('/').last;
    final bytes = v is String ? utf8.encode(v) : (v as List).cast<int>();
    final out = <String, dynamic>{'type': 'file', 'req': req, 'path': path, 'name': name, 'size': bytes.length};
    final ext = name.contains('.') ? name.split('.').last.toLowerCase() : '';
    if (_isSecret(path)) return EngineMessage.fromJson({...out, 'kind': 'secret'});
    if (tooLarge.contains(path)) return EngineMessage.fromJson({...out, 'kind': 'too_large'});
    if (const {'png', 'jpg', 'jpeg', 'gif', 'webp', 'svg'}.contains(ext)) {
      return EngineMessage.fromJson({
        ...out,
        'kind': 'image',
        'media_type': ext == 'svg' ? 'image/svg+xml' : 'image/${ext == 'jpg' ? 'jpeg' : ext}',
        'data': base64Encode(bytes),
        if (ext == 'svg') 'text': utf8.decode(bytes, allowMalformed: true),
        if (ext == 'svg') 'language': 'svg',
      });
    }
    if (ext == 'pdf') {
      return EngineMessage.fromJson({
        ...out,
        'kind': 'pdf',
        'media_type': 'application/pdf',
        'data': base64Encode(bytes),
      });
    }
    if (bytes.contains(0)) return EngineMessage.fromJson({...out, 'kind': 'binary'});
    final limit = (maxBytes ?? 512 * 1024).clamp(1024, 4 * 1024 * 1024);
    final cut = bytes.length > limit ? bytes.sublist(0, limit) : bytes;
    final text = utf8.decode(cut, allowMalformed: true);
    return EngineMessage.fromJson({
      ...out,
      'kind': 'text',
      'language': _languages[ext] ?? 'text',
      'lines': '\n'.allMatches(text).length + (text.isEmpty || text.endsWith('\n') ? 0 : 1),
      'truncated': bytes.length > cut.length,
      'text': text,
    });
  }

  /// Commands sent without waiting whose replies the engine still sends.
  static const _answered = {
    'list_rules',
    'list_stages',
    'get_layout',
    'save_layout',
    'unsubscribe_events',
    'list_roles',
    'list_routes',
    'list_providers',
  };

  @override
  Stream<EngineMessage> get messages => _controller.stream;

  @override
  void send(EngineCommand command, {String? req}) {
    sent.add(command);
    if (_answered.contains(command.cmd)) {
      final r = answer(command, req);
      scheduleMicrotask(() => emit(r));
    }
  }

  int _n = 0;

  @override
  Future<EngineMessage> request(EngineCommand command, {Duration timeout = const Duration(seconds: 30)}) async {
    sent.add(command);
    final req = 't${++_n}';
    if (command.cmd == 'prepare_hirfa_env') await prepareGate?.future;
    if (command.cmd == 'submit_task') {
      intake.beforeSubmit();
      await intake.submitGate?.future;
    }
    final r = reply(command, req);
    scheduleMicrotask(() => emit(r));
    return r;
  }

  @override
  Future<EngineExit> get exited => _exit.future;

  @override
  Future<void> close() async {}
}

/// A ready message with sensible defaults.
ReadyMessage readyMessage({bool connected = true, String mode = 'ask'}) => EngineMessage.fromJson({
  'type': 'ready',
  'protocol': 1,
  'version': '0.2.0',
  'cwd': '/tmp/shop',
  'project': 'shop-1a2b',
  'provider': 'anthropic',
  'model': 'claude-sonnet-5-5',
  'mode': mode,
  'modes': ['plan', 'ask', 'auto', 'bypass'],
  'conversation': 'c1',
  'connected': connected,
}) as ReadyMessage;
