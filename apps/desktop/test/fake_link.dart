import 'dart:async';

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

/// An engine link for tests: push messages with [emit], read what the app sent in [sent].
///
/// It answers the board, rules and live-event commands the way `nasaq serve --stdio` does:
/// `list_stages`, `get_layout` / `save_layout`, `read_rule` / `write_rule` (on [files], with
/// [policyProblem] as the permission check), `subscribe_events` / `unsubscribe_events` (see
/// [record]) and `run_stage`. Everything else gets `ok`.
class FakeLink implements EngineLink {
  FakeLink() {
    reply = answer;
  }

  final _controller = StreamController<EngineMessage>.broadcast();
  final _exit = Completer<EngineExit>();
  final sent = <EngineCommand>[];

  /// Reply given to [request]; default [answer].
  late EngineMessage Function(EngineCommand c, String req) reply;

  /// Rule files by name; a missing name doesn't exist yet.
  final files = <String, String>{};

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
      case 'read_rule':
        final name = f['name'] as String;
        return RuleMessage(
          req: req,
          name: name,
          path: '/tmp/shop/$name',
          text: files[name] ?? '',
          readOnly: name == '.nasaq/project.toml',
        );
      case 'write_rule':
        final name = f['name'] as String;
        if (name == '.nasaq/project.toml') {
          return ErrorMessage(req: req, message: '.nasaq/project.toml is managed by NASAQ');
        }
        final text = f['create'] == true ? 'starter for $name\n' : f['text'] as String;
        final problem = name == '.nasaq/policy.toml' ? policyProblem(text) : null;
        if (problem != null) return ErrorMessage(req: req, message: problem);
        files[name] = text;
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
            for (final (i, p) in providerModels.keys.indexed)
              {'name': p, 'kind': p, 'default_model': providerModels[p]!.last, 'is_default': i == 0},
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

  /// Commands sent without waiting whose replies the engine still sends.
  static const _answered = {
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
