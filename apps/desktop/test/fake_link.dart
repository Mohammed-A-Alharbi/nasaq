import 'dart:async';
import 'dart:convert';

import 'package:nasaq_desktop/engine/engine_link.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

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
    'available': false,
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
        return OkMessage(req);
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
          'key': 'cloud',
          'default': capabilityDefaults['cloud'] ?? 'ask',
          'project': capabilityProject['cloud'],
          'effective': cloud,
          'choices': ['never', 'ask', 'allow'],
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
    final r = reply(command, 't${++_n}');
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
