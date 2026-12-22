// A stand-in for `nasaq` that speaks engine protocol v1 with canned answers, for running the
// desktop app before (or without) the real engine.
//
//   dart compile exe tool/fake_engine.dart -o build/fake_nasaq.exe
//   $env:NASAQ_BIN = "$PWD\build\fake_nasaq.exe"; flutter run -d windows     # PowerShell
//   NASAQ_BIN=$PWD/build/fake_nasaq flutter run -d linux                     # bash
//
// Supports `project list|new|add|remove --json` and `serve --stdio -C <dir>`.
// State lives in FAKE_NASAQ_HOME (default: <temp>/nasaq-fake). FAKE_NASAQ_DISCONNECTED=1 starts
// without a provider so the onboarding shows. A message containing "fail" fails, "retry" retries,
// "slow" streams slowly; any other message streams text, asks one approval and runs a fake tool.
// Rules come in two layers: your defaults in FAKE_NASAQ_HOME/defaults and the project's files in
// the folder (with starters, copies from the default, removal, and a simple policy check). Settings
// (mode, provider, model, inherit_rules) have defaults in FAKE_NASAQ_HOME/settings.json and project
// values in memory. `list_dir` and `read_file` show the real folder (skipping .git, dimming names
// listed in .gitignore, never reading secrets); `open_path` only logs. The board layout in .nasaq/canvas/layout.json, and `run_stage dummy` reports four steps; set
// FAKE_NASAQ_STAGE_OUTCOME (done, needs_input, send_back, failed) to pick how it ends. Roles and
// routes resolve like the engine's (project bindings in memory, global ones in FAKE_NASAQ_HOME);
// `run_role test` has one rejected attempt, then passes (input containing "fail" fails).
// Capabilities and connections (`list_capabilities`, `list_connections`, `add_connection`,
// `remove_connection`, and the `cloud`, `pin.*`, `model.*` settings) are kept in memory: three
// capabilities, a self-hosted and a cloud search connection, picked local before self-hosted
// before cloud and never cloud under `cloud = never`.
// Hiraf (`list_hiraf` and the install, on/off, pin, remove, verify and MCP import commands) are kept
// in memory, each with its package state; `prepare_hirfa_env` takes two seconds per Hirfa and
// `test_connection` answers after a moment. `setup_status` works the checklist out from the
// provider, the packages, the search connections and the projects.
// Requests and sources (`submit_task`, `list_tasks`, `get_task`, `list_sources`, `read_source`,
// `search_sources`, `approve_source_read`) start with two requests, as do the planning commands
// (`plan_request`, `answer_plan_questions`, `get_plan`, `validate_plan`, `list_plan_revisions`,
// `diff_plan`, `edit_plan`, `propose_plan_edit`, `list_plan_proposals`, `accept_plan_proposal`,
// `reject_plan_proposal`, `get_plan_gate`, `decide_plan_gate`, `list_planning_modes`): a plan for
// REQ-0001 at rev 2 waiting at G1, and three questions before planning REQ-0002. The assignment
// commands (`assign_plan`, `get_assignment`, `list_assign_revisions`, `diff_assignment`,
// `pin_assign_model`, `unpin_assign_model`, `reassign_brick`, `choose_assign_option`,
// `list_assign_stale`, `get_assign_gate`, `decide_assign_gate`) start from MIMAR+ rev 2 for plan
// rev 1: four waves, one brick pinned, one stale, one unassignable, over the $5 cap, G2 waiting.
// The environment commands (`env_detect`, `env_plan`, `get_env_plan`, `get_env_gate`,
// `decide_env_gate`, `env_apply`, `retry_env_step`, `skip_env_step`, `get_readiness`, `get_env`,
// `set_isolation`, `env_drift`) plan from MIMAR+ once G2 approves it: thirteen steps, Node fails once
// and passes on retry, Rust is a guided install (FAKE_NASAQ_RUST=1: installed), the Supabase
// connection needs its key (add it in Connections), Postgres needs Docker (FAKE_NASAQ_NO_DOCKER=1:
// absent, which blocks G3; FAKE_NASAQ_CONTAINER=1: MIMAR+ asks for the container tier).
// The existing-project commands (`reconcile`, `classify_task`, `get_impact`, `run_flow`,
// `adopt_discover`, `get_adopt_proposal`, `decide_adopt`, `timeline`, `timeline_at`,
// `compare_revisions`, `plan_facets`) see a project with a brick building, a stale assignment and
// Node drifted; REQ-0003 is a hotfix that `run_flow` takes to ready on the fast lane, REQ-0004 a new
// feature whose flow stops at G1 for a conflict; the gates carry their deltas.
// FAKE_NASAQ_ADOPT=1: the folder isn't a NASAQ project yet and can be adopted
// (FAKE_NASAQ_ADOPT_CONFLICT=1: the repository changes after the first discovery).
// The execution commands (`run_start`, `get_run`, `run_status`, `list_runs`, `run_stop`,
// `get_brick_run`, `decide_brick_gate`, `send_back_brick`, `retry_brick`, `skip_brick`,
// `approve_build_step`, `get_evidence`, `list_review_queue`) build one brick at a time with live
// steps: 0.1.1.1 passes and waits for review, 1.1.1.1 is caught as a false fix then passes,
// 1.2.1.1 fails its check, is blocked by the secret scan and passes on retry, 1.1.2.1 waits at
// approve_before and asks before a command (FAKE_NASAQ_ONE_MODEL=1: one model is connected, so
// every review runs on the builder's model and raises the gate).
// `run_start` with `plan: true` (and `run_pause`, `run_resume`, `decide_run_budget`, `attach_run`,
// `detach_run`, `get_run_journal`, `get_run_graph`) plays a waves run by Al-Munassiq: W1 builds two
// bricks side by side and one conflicts (rebase-resolve), W2 falls back from a model that is gone,
// the run pauses at 80 % of a $2 cap, the engine restarts in W3 and recovers the run, one brick is
// escalated then sent back to the planner, the other waits for review (tool/fake_coordinator.dart).
// M10 (`get_review`, `list_reviews`, `get_run_report`, `get_delivery`, `decide_delivery`): review
// minutes against a 90-minute day, the run report, and G4 Delivery once a run ends done
// (tool/fake_delivery.dart). FAKE_NASAQ_APPROVE_AFTER=1: 0.1.1.1 also waits at approve_after;
// FAKE_NASAQ_NO_GH=1: gh is signed out, so only a local merge is offered;
// FAKE_NASAQ_DELIVERY_CONFLICT=1: the first delivery conflicts with main in src/shared.rs.
// M11: FAKE_NASAQ_TIER=container (or fallback: no container runtime answers) picks the tier each
// attempt runs in (host by default); FAKE_NASAQ_REVIEW_DAY=1 makes the waves run wait for the next
// UTC day for 1.1.2.1's review (the next day starts 8 seconds later); runs send `run_notice`, and
// the `notify` setting says whether the OS would have shown them (the fake never shows one).
// All are kept in memory (tool/fake_execution.dart, tool/fake_existing.dart, tool/fake_requests.dart, tool/fake_planning.dart, tool/fake_assign.dart,
// tool/fake_env.dart; the desktop tests use the same code).

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'fake_assign.dart';
import 'fake_env.dart';
import 'fake_execution.dart';
import 'fake_existing.dart';
import 'fake_planning.dart';
import 'fake_requests.dart';

final _home = Directory(Platform.environment['FAKE_NASAQ_HOME'] ?? '${Directory.systemTemp.path}/nasaq-fake');
File get _projectsFile => File('${_home.path}/projects.json');

int _now() => DateTime.now().millisecondsSinceEpoch ~/ 1000;

List<Map<String, dynamic>> _loadProjects() {
  if (!_projectsFile.existsSync()) return [];
  final j = jsonDecode(_projectsFile.readAsStringSync()) as List;
  return [for (final p in j) (p as Map).cast<String, dynamic>()];
}

void _saveProjects(List<Map<String, dynamic>> ps) {
  _home.createSync(recursive: true);
  final tmp = File('${_projectsFile.path}.tmp')..writeAsStringSync(jsonEncode(ps));
  tmp.renameSync(_projectsFile.path);
}

Map<String, dynamic> _withExists(Map<String, dynamic> p) => {
  ...p,
  'exists': Directory(p['path'] as String).existsSync(),
};

String _slug(String name) =>
    name.toLowerCase().replaceAll(RegExp(r'[^a-z0-9]+'), '-').replaceAll(RegExp(r'^-+|-+$'), '');

Map<String, dynamic> _register(String name, String path) {
  final ps = _loadProjects();
  final abs = Directory(path).absolute.path;
  final existing = ps.where((p) => p['path'] == abs).firstOrNull;
  if (existing != null) return existing;
  final id =
      '${_slug(name).isEmpty ? 'project' : _slug(name)}-${DateTime.now().microsecondsSinceEpoch.toRadixString(16).substring(4, 12)}';
  final p = {'id': id, 'name': name, 'path': abs, 'created_unix': _now(), 'last_opened_unix': 0};
  _saveProjects([...ps, p]);
  return p;
}

void _touch(String path) {
  final ps = _loadProjects();
  for (final p in ps) {
    if (p['path'] == Directory(path).absolute.path) p['last_opened_unix'] = _now();
  }
  _saveProjects(ps);
}

Never _fail(String msg) {
  stderr.writeln('error: $msg');
  exit(1);
}

void _projectCommand(List<String> args) {
  final a = args.where((x) => x != '--json').toList();
  if (a.isEmpty) _fail('usage: nasaq project list|new|add|remove');
  switch (a.first) {
    case 'list':
      stdout.writeln(
        jsonEncode({
          'projects': [for (final p in _loadProjects()) _withExists(p)],
        }),
      );
    case 'new':
      if (a.length < 2) _fail('nasaq project new <name>');
      final name = a[1];
      final i = a.indexOf('--path');
      final path = i > 0 && i + 1 < a.length ? a[i + 1] : '${_home.path}/NasaqProjects/${_slug(name)}';
      Directory(path).createSync(recursive: true);
      stdout.writeln(jsonEncode({'project': _withExists(_register(name, path))}));
    case 'add':
      if (a.length < 2) _fail('nasaq project add <dir>');
      final dir = Directory(a[1]);
      if (!dir.existsSync()) _fail('${a[1]}: no such folder');
      final name = dir.absolute.uri.pathSegments.where((s) => s.isNotEmpty).lastOrNull ?? 'folder';
      stdout.writeln(jsonEncode({'project': _withExists(_register(name, dir.path))}));
    case 'remove':
      if (a.length < 2) _fail('nasaq project remove <id>');
      final ps = _loadProjects();
      if (!ps.any((p) => p['id'] == a[1])) _fail('no project ${a[1]}');
      _saveProjects(ps.where((p) => p['id'] != a[1]).toList());
      stdout.writeln(jsonEncode({'removed': a[1]}));
    default:
      _fail('unknown project command ${a.first}');
  }
}

/// One `serve --stdio` session.
class FakeServer {
  FakeServer(this.cwd);
  final String cwd;

  String? provider = 'anthropic';
  String? model = 'claude-sonnet-5-5';
  String mode = 'ask';
  String conversation = _newId();
  bool busy = false;
  int inTokens = 0, outTokens = 0;
  final queue = <String>[];
  final convs = <Map<String, dynamic>>[
    {'id': '1a29-f6d6', 'title': 'Add a README', 'updated_unix': _now() - 3600, 'requests': 2},
    {'id': '7c01-a2b9', 'title': 'Explain the auth flow', 'updated_unix': _now() - 86400 * 2, 'requests': 5},
  ];
  final events = <Map<String, dynamic>>[];
  bool subscribed = false;
  String? stageRun;
  int runs = 0;
  Completer<Map<String, dynamic>>? approval;
  bool stopRequested = false;
  bool alwaysAllowed = false;

  /// Requests and sources (Istilam), and the MIMAR plan (Al-Mukhattit).
  late final requests = FakeRequests(emit: emit, record: record, cloud: () => _cloud)..seed();
  late final planning =
      FakePlanning(
          emit: emit,
          record: record,
          requestStatus: (id) => requests.tasks.where((t) => t['id'] == id).firstOrNull?['status'] as String?,
        )
        ..stepDelay = const Duration(milliseconds: 700)
        ..seed()
        ..questions['REQ-0002'] = [
          {
            'id': 'Q1',
            'text': 'Should the fix also cover the sign-up page?',
            'why': 'It adds a story',
            'default': 'Only the login page',
          },
          {
            'id': 'Q2',
            'text': 'Is there a test for the login copy?',
            'why': 'It decides whether a test brick is needed',
            'default': 'No: add one',
          },
        ];

  /// MIMAR+ over that plan (Al-Muwazzi).
  late final assigning = FakeAssigning(emit: emit, record: record, planning: planning)
    ..stepDelay = const Duration(milliseconds: 600)
    ..seed();

  /// The environment over that MIMAR+ (Al-Muassis).
  late final environment =
      FakeEnvironment(
          emit: emit,
          record: record,
          assigning: assigning,
          hasSecret: (id) => _savedConnections.containsKey(id),
        )
        ..family = Platform.isWindows ? 'windows' : 'linux'
        ..stepDelay = const Duration(milliseconds: 500)
        ..docker = Platform.environment['FAKE_NASAQ_NO_DOCKER'] != '1'
        ..planRaises = Platform.environment['FAKE_NASAQ_CONTAINER'] == '1'
        ..installed.addAll([if (Platform.environment['FAKE_NASAQ_RUST'] == '1') 'rust']);

  /// Reconcile, the fast lane, impact, flows, adoption and history over all of that (case B and C).
  late final existing =
      FakeExisting(
          emit: emit,
          record: record,
          requests: requests,
          planning: planning,
          assigning: assigning,
          environment: environment,
        )
        ..stepDelay = const Duration(milliseconds: 600)
        ..adopted = Platform.environment['FAKE_NASAQ_ADOPT'] != '1'
        ..changeAfterDiscover = Platform.environment['FAKE_NASAQ_ADOPT_CONFLICT'] == '1'
        ..seed();

  /// One brick at a time, built and verified (M8).
  late final execution = FakeExecution(emit: emit, record: record)
    ..stepDelay = const Duration(milliseconds: 700)
    ..singleModel = Platform.environment['FAKE_NASAQ_ONE_MODEL'] == '1'
    ..github = Platform.environment['FAKE_NASAQ_NO_GH'] != '1'
    ..deliveryConflict = Platform.environment['FAKE_NASAQ_DELIVERY_CONFLICT'] == '1' ? 'src/shared.rs' : null
    ..tier = Platform.environment['FAKE_NASAQ_TIER'] ?? 'host'
    ..reviewDay = Platform.environment['FAKE_NASAQ_REVIEW_DAY'] == '1'
    ..notify = _defaults['notify'] ?? 'on'
    ..os = Platform.environment['NASAQ_NOTIFY'] == 'off' ? 'off' : 'available'
    ..coordinator.dayAfter = const Duration(seconds: 8)
    ..approveAfter.addAll([if (Platform.environment['FAKE_NASAQ_APPROVE_AFTER'] == '1') '0.1.1.1']);

  static String _newId() {
    final r = DateTime.now().microsecondsSinceEpoch.toRadixString(16);
    return '${r.substring(r.length - 8, r.length - 4)}-${r.substring(r.length - 4)}';
  }

  void emit(Map<String, dynamic> m) => stdout.writeln(jsonEncode(m));

  void record(String kind, Map<String, dynamic> payload) {
    final e = {
      'seq': events.length + 1,
      'ts_ms': DateTime.now().millisecondsSinceEpoch,
      'schema': 1,
      'kind': kind,
      'project': 'fake',
      'payload': {...payload, 'conversation': conversation},
    };
    events.add(e);
    if (subscribed) emit({'type': 'event', 'item': e});
  }

  void state() => emit({
    'type': 'state',
    'provider': provider,
    'model': model,
    'mode': mode,
    'conversation': conversation,
    'busy': busy,
  });

  Future<void> run() async {
    final disconnected =
        Platform.environment['FAKE_NASAQ_DISCONNECTED'] == '1' && !File('${_home.path}/connected').existsSync();
    if (disconnected) provider = model = null;
    _touch(cwd);
    stderr.writeln('fake nasaq: serving $cwd');
    emit({
      'type': 'ready',
      'protocol': 1,
      'version': '0.0.0-fake',
      'cwd': cwd,
      'project': 'fake-${_slug(cwd.split(RegExp(r'[\\/]')).last)}',
      'provider': provider,
      'model': model,
      'mode': mode,
      'modes': ['plan', 'ask', 'auto', 'bypass'],
      'conversation': conversation,
      'connected': !disconnected,
    });
    await for (final line in stdin.transform(utf8.decoder).transform(const LineSplitter())) {
      if (line.trim().isEmpty) continue;
      Map<String, dynamic> c;
      try {
        c = (jsonDecode(line) as Map).cast<String, dynamic>();
      } on Object {
        emit({'type': 'error', 'message': 'not JSON: $line'});
        continue;
      }
      if (!handle(c)) break;
    }
    stderr.writeln('fake nasaq: bye');
    exit(0);
  }

  /// Handles one command; false to exit.
  bool handle(Map<String, dynamic> c) {
    final req = c['req'];
    void ok() => emit({'type': 'ok', 'req': ?req});
    void err(String m, [String code = 'failed']) => emit({'type': 'error', 'req': ?req, 'code': code, 'message': m});
    switch (c['cmd']) {
      case 'send':
        queue.add('${c['text']}');
        if (!busy) _drain();
      case 'stop':
        stopRequested = true;
        approval?.complete({'decision': 'deny'});
      case 'approve':
        if (approval == null || approval!.isCompleted) return true;
        approval!.complete(c);
      case 'set_mode':
        if (!['plan', 'ask', 'auto', 'bypass'].contains(c['mode'])) {
          err('unknown mode ${c['mode']}');
        } else {
          mode = c['mode'] as String;
          ok();
          state();
        }
      case 'set_model':
        model = '${c['model']}';
        if (c['provider'] != null) provider = '${c['provider']}';
        ok();
        state();
      case 'new_conversation':
        conversation = _newId();
        inTokens = outTokens = 0;
        ok();
        state();
      case 'list_conversations':
        emit({'type': 'conversations', 'req': ?req, 'items': convs});
      case 'resume':
        final id = '${c['id']}';
        conversation = id;
        emit({
          'type': 'history',
          'conversation': id,
          'messages': [
            {'role': 'user', 'text': 'add a README', 'tools': []},
            {
              'role': 'assistant',
              'text': 'Created **README.md** with a short description and how to run the tests.',
              'tools': [
                {'tool': 'fs_read', 'subject': 'Cargo.toml', 'ok': true},
                {'tool': 'fs_write', 'subject': 'README.md', 'ok': true},
              ],
            },
          ],
        });
        state();
      case 'list_providers':
        final def = _defaults['provider'] ?? provider;
        emit({
          'type': 'providers',
          'req': ?req,
          'items': provider == null && _defaults['provider'] == null
              ? []
              : [
                  for (final p in _providers)
                    {
                      'name': p,
                      'kind': p,
                      'default_model': _defaults['model:$p'] ?? (p == 'openai' ? 'gpt-5' : 'claude-sonnet-5-5'),
                      'is_default': p == def,
                    },
                ],
        });
      case 'list_models':
        emit({
          'type': 'models',
          'req': ?req,
          'provider': c['provider'] ?? provider ?? 'anthropic',
          'items': c['provider'] == 'openai'
              ? ['gpt-5', 'gpt-5-mini']
              : ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-haiku-5', 'claude-fable-1'],
        });
      case 'add_provider':
        final key = '${c['key'] ?? ''}';
        if (key.length < 8) {
          err('That key was refused by the provider: too short.');
        } else {
          provider = 'anthropic';
          model = 'claude-sonnet-5-5';
          _home.createSync(recursive: true);
          File('${_home.path}/connected').writeAsStringSync('1');
          ok();
          state();
        }
      case 'list_skills':
        emit({
          'type': 'skills',
          'req': ?req,
          'items': [
            {'name': 'rust-tests', 'hirfa': 'Rust', 'description': 'Run and fix cargo tests.', 'source': 'built-in'},
            {
              'name': 'readme',
              'hirfa': 'Docs',
              'description': 'Write a README for a project.',
              'source': '.nasaq/skills/readme.md',
            },
          ],
        });
      case 'events':
        final after = (c['after'] as num?)?.toInt() ?? 0;
        final limit = (c['limit'] as num?)?.toInt() ?? 200;
        emit({
          'type': 'events',
          'req': ?req,
          'items': events.where((e) => (e['seq'] as int) > after).take(limit).toList(),
        });
      case 'list_rules':
        emit({
          'type': 'rules',
          'req': ?req,
          'items': [
            for (final (kind, name) in _defaultRuleFiles) _ruleItem('default', kind, name),
            for (final (kind, name) in _ruleFiles) _ruleItem('project', kind, name),
          ],
        });
      case 'read_rule':
        final name = '${c['name']}';
        final scope = c['scope'] == 'default' ? 'default' : 'project';
        if (!_isRule(scope, name)) {
          err('$name is not a rule file');
          break;
        }
        final f = File(_rulePath(scope, name));
        emit({
          'type': 'rule',
          'req': ?req,
          'scope': scope,
          'name': name,
          'path': f.path,
          'text': f.existsSync() ? f.readAsStringSync() : '',
          'read_only': name == '.nasaq/project.toml',
        });
      case 'write_rule':
        final name = '${c['name']}';
        final scope = c['scope'] == 'default' ? 'default' : 'project';
        if (!_isRule(scope, name)) {
          err('$name is not a rule file');
          break;
        }
        if (name == '.nasaq/project.toml') {
          err('.nasaq/project.toml is managed by NASAQ');
          break;
        }
        final create = c['create'] == true;
        final path = _rulePath(scope, name);
        if (create && File(path).existsSync()) {
          err('$name already exists');
          break;
        }
        String text;
        if (create && c['from'] == 'default') {
          final base = File(_rulePath('default', name.endsWith('policy.toml') ? 'policy.toml' : name));
          if (!base.existsSync()) {
            err('you have no default ${name.split('/').last} yet');
            break;
          }
          text = base.readAsStringSync();
        } else {
          text = create ? (_starters[scope == 'default' ? 'default:$name' : name] ?? '') : '${c['text'] ?? ''}';
        }
        if (name.endsWith('policy.toml')) {
          final problem = _checkPolicy(text);
          if (problem != null) {
            err(problem);
            break;
          }
        }
        _writeAtomic(path, text);
        record('rule.written', {'name': name, 'scope': scope});
        ok();
      case 'delete_rule':
        final name = '${c['name']}';
        if (c['scope'] == 'default') {
          err("only a project's rule files can be removed");
          break;
        }
        if (name == '.nasaq/project.toml') {
          err("`.nasaq/project.toml` is managed by NASAQ and can't be removed here");
          break;
        }
        if (!_isRule('project', name)) {
          err('$name is not a rule file');
          break;
        }
        final f = File(_rulePath('project', name));
        if (f.existsSync()) f.deleteSync();
        record('rule.removed', {'name': name});
        ok();
      case 'get_settings':
        emit(_settings(req));
      case 'set_setting':
        final problem = _setSetting('${c['key']}', c['scope'] == 'project' ? 'project' : 'default', c['value']);
        if (problem == null) {
          emit({'type': 'ok', 'req': ?req, 'from': null});
        } else {
          err(problem);
        }
      case 'list_capabilities':
        emit({
          'type': 'capabilities',
          'req': ?req,
          'items': [for (final cap in _capabilityDefs) _capability(cap)],
        });
      case 'list_connections':
        emit({'type': 'connections', 'req': ?req, 'items': _connectionItems});
      case 'add_connection':
        final problem = _addConnection(
          '${c['id']}',
          c['values'] is Map ? (c['values'] as Map).cast<String, dynamic>() : {},
        );
        problem == null ? ok() : err(problem);
      case 'remove_connection':
        final id = '${c['id']}';
        if (_savedConnections.remove(id) == null) {
          err('`$id` isn\'t connected');
          break;
        }
        record('connection.removed', {'id': id});
        ok();
      case 'remove_provider':
        final name = '${c['name']}';
        if (!_providers.contains(name)) {
          err('no provider named `$name`');
          break;
        }
        _providers.remove(name);
        if (provider == name) provider = model = null;
        record('provider.removed', {'name': name});
        ok();
      case 'list_dir':
        final rel = '${c['path'] ?? ''}';
        final dir = _inside(rel);
        if (dir == null || !Directory(dir).existsSync()) {
          err(dir == null ? '`$rel` is outside the project' : '`$rel` is not a folder');
          break;
        }
        emit(_listDir(rel, dir, req));
      case 'read_file':
        final rel = '${c['path'] ?? ''}';
        final path = _inside(rel);
        if (path == null || !File(path).existsSync()) {
          err(path == null ? '`$rel` is outside the project' : '`$rel` is not a file');
          break;
        }
        emit(_readFile(rel, File(path), (c['max_bytes'] as num?)?.toInt(), req));
      case 'open_path':
        final rel = '${c['path'] ?? ''}';
        final path = _inside(rel);
        if (path == null || FileSystemEntity.typeSync(path) == FileSystemEntityType.notFound) {
          err('`$rel` doesn\'t exist');
          break;
        }
        stderr.writeln('fake nasaq: would ${c['reveal'] == true ? 'show in folder' : 'open'} $path');
        ok();
      case 'check_policy':
        final problem = _checkPolicy('${c['text'] ?? ''}');
        if (problem == null) {
          ok();
        } else {
          err(problem);
        }
      case 'subscribe_events':
        final after = (c['after'] as num?)?.toInt() ?? events.length;
        ok();
        for (final e in events.where((e) => (e['seq'] as int) > after)) {
          emit({'type': 'event', 'item': e});
        }
        subscribed = true;
      case 'unsubscribe_events':
        subscribed = false;
        ok();
      case 'list_stages':
        emit({'type': 'stages', 'req': ?req, 'items': _stages});
      case 'run_stage':
        final stage = '${c['stage']}';
        final known = _stages.where((s) => s['id'] == stage).firstOrNull;
        if (known == null) {
          err('unknown stage $stage');
          break;
        }
        if (known['available'] != true) {
          err('${known['title']} is not built yet');
          break;
        }
        if (stageRun != null) {
          err('a stage is already running', 'busy');
          break;
        }
        // Al-Banna runs as `run_start` does, on the brick in `input`.
        if (stage == 'build') {
          final input = c['input'] is Map ? (c['input'] as Map).cast<String, Object?>() : const <String, Object?>{};
          final r = execution.answer('run_start', input, req)!;
          emit({
            for (final e in r.entries)
              if (e.value != null || e.key != 'req') e.key: e.value,
          });
          break;
        }
        // Al-Muassis runs as `env_apply` does.
        if (stage == 'init') {
          final r = environment.answer('env_apply', const {}, req)!;
          emit({
            for (final e in r.entries)
              if (e.value != null || e.key != 'req') e.key: e.value,
          });
          break;
        }
        final run = 'run-${++runs}';
        stageRun = run;
        emit({'type': 'ok', 'req': ?req, 'run': run});
        _runStage(run, stage);
      case 'list_roles':
        emit({'type': 'roles', 'req': ?req, 'items': _roleItems()});
      case 'list_routes':
        emit({'type': 'routes', 'req': ?req, 'items': _routeItems()});
      case 'set_route_strategy':
        _routeStrategy = c['strategy'] as String? ?? 'quality';
        emit({'type': 'ok', 'req': ?req});
      case 'set_role' || 'set_route':
        final isRole = c['cmd'] == 'set_role';
        final name = '${c[isRole ? 'role' : 'route'] ?? ''}';
        final binding = c['binding'] as String?;
        final scope = c['scope'] == 'project' ? 'project' : 'global';
        if (isRole && !_roles.any((r) => r['id'] == name)) {
          err('no role named `$name`');
          break;
        }
        if (binding != null && (!binding.contains(':') || binding.endsWith(':'))) {
          err('`$binding`: use provider:model or route:<name>');
          break;
        }
        if (!isRole && binding != null && binding.startsWith('route:')) {
          err('a route has to point at a model (provider:model), not another route');
          break;
        }
        if (scope == 'project' && !_isProject) {
          err("this folder isn't a project yet: `nasaq project add .` first, or leave out --project");
          break;
        }
        final bindings = scope == 'project' ? projectBindings : _loadGlobal();
        final map = bindings[isRole ? 'roles' : 'routes']!;
        final from = map[name];
        if (binding == null) {
          map.remove(name);
        } else {
          map[name] = binding;
        }
        if (scope == 'global') _saveGlobal(bindings);
        record('${isRole ? 'role' : 'route'}.binding_changed', {
          isRole ? 'role' : 'route': name,
          'scope': scope,
          'from': from,
          'to': binding,
        });
        emit({'type': 'ok', 'req': ?req, 'from': from});
      case 'run_role':
        final role = _roles.where((r) => r['id'] == c['role']).firstOrNull;
        final input = '${c['input'] ?? ''}';
        if (role == null) {
          err('no role named `${c['role']}`');
          break;
        }
        if (role['available'] != true) {
          err("role `${c['role']}` can't run yet: its stage isn't built");
          break;
        }
        if (input.trim().isEmpty) {
          err('`run_role` needs `input` text');
          break;
        }
        if (roleRunning) {
          err('a role is already running', 'busy');
          break;
        }
        roleRunning = true;
        ok();
        _runRole(role, input, c['model'] as String?);
      case 'get_layout':
        final f = File('$cwd/.nasaq/canvas/layout.json');
        Object? layout;
        try {
          layout = f.existsSync() ? jsonDecode(f.readAsStringSync()) : null;
        } on FormatException {
          layout = null;
        }
        emit({
          'type': 'layout',
          'req': ?req,
          'layout':
              layout ??
              {
                'schema': 1,
                'nodes': {},
                'viewport': {'x': 0, 'y': 0, 'zoom': 1},
              },
        });
      case 'save_layout':
        if (c['layout'] is! Map) {
          err('layout must be an object');
          break;
        }
        _writeAtomic('$cwd/.nasaq/canvas/layout.json', jsonEncode(c['layout']));
        ok();
      case 'list_hiraf':
        emit({'type': 'hiraf', 'req': ?req, 'items': _hirafItems});
      case 'inspect_hirfa' || 'install_hirfa':
        final install = c['cmd'] == 'install_hirfa';
        final (preview, problem) = _inspect('${c['source'] ?? ''}', '${c['scope'] ?? ''}');
        if (preview == null) {
          err(problem!);
        } else if (!install) {
          emit({'type': 'hirfa_preview', 'req': ?req, 'hirfa': preview});
        } else if (preview['exists'] == true && c['replace'] != true) {
          err('${preview['id']} ${preview['version']} is already installed there; replace it to install again');
        } else {
          _install(preview, '${c['scope']}');
          emit({'type': 'hirfa_installed', 'req': ?req, 'hirfa': preview});
        }
      case 'set_hirfa_enabled':
        final id = '${c['id']}';
        if (_hirfa(id) == null) {
          err('no Hirfa `$id` here (see `nasaq hirfa list`)');
          break;
        }
        final on = c['enabled'] != false;
        if (c['scope'] == 'project') {
          _hirafProject[id] = on;
        } else {
          on ? _hirafOff.remove(id) : _hirafOff.add(id);
        }
        record(on ? 'hirfa.enabled' : 'hirfa.disabled', {'id': id, 'project': c['scope'] == 'project'});
        ok();
      case 'remove_hirfa':
        final h = _hirfa('${c['id']}');
        if (h == null || h['can_remove'] != true) {
          err('`${c['id']}` can\'t be removed here');
          break;
        }
        final version = c['version'] as String?;
        final versions = (h['versions'] as List).cast<String>();
        final removed = <String>[];
        if (version != null && versions.length > 1) {
          versions.remove(version);
          removed.add('$_fakeLibrary/${h['id']}/$version');
          if (h['version'] == version) {
            h
              ..['version'] = versions.first
              ..['dir'] = '$_fakeLibrary/${h['id']}/${versions.first}';
          }
        } else {
          _hiraf.remove(h);
          removed.add('${h['folder']}');
        }
        record('hirfa.removed', {'id': h['id'], 'version': version});
        emit({'type': 'ok', 'req': ?req, 'removed': removed});
      case 'pin_hirfa':
        final h = _hirfa('${c['id']}');
        if (h == null || h['can_pin'] != true) {
          err('only library Hiraf can be pinned');
          break;
        }
        final version = (c['version'] as String?) ?? (h['versions'] as List).first as String;
        if (!(h['versions'] as List).contains(version)) {
          err('${h['id']} $version isn\'t installed');
          break;
        }
        h
          ..['pinned'] = version
          ..['version'] = version
          ..['dir'] = '$_fakeLibrary/${h['id']}/$version';
        emit({
          'type': 'ok',
          'req': ?req,
          'pin': {'id': h['id'], 'version': version, 'sha256': '9f3c${version.hashCode.toRadixString(16)}'},
        });
      case 'unpin_hirfa':
        final h = _hirfa('${c['id']}');
        if (h != null) {
          final newest = (h['versions'] as List).first;
          h
            ..['pinned'] = null
            ..['version'] = newest
            ..['dir'] = '$_fakeLibrary/${h['id']}/$newest';
        }
        ok();
      case 'verify_hiraf':
        emit({
          'type': 'hiraf_verified',
          'req': ?req,
          'items': [
            for (final h in _hiraf.where((h) => h['pinned'] != null))
              {'id': h['id'], 'version': h['pinned'], 'state': 'ok', 'detail': 'matches the lock'},
          ],
        });
      case 'import_mcp':
        final (items, problem) = _importMcp('${c['text'] ?? ''}', '${c['scope'] ?? ''}');
        items == null ? err(problem!) : emit({'type': 'mcp_imported', 'req': ?req, 'items': items});
      case 'test_connection':
        final id = '${c['id']}';
        final conn = _connections.where((x) => x['id'] == id).firstOrNull;
        if (conn == null) {
          err('no connection `$id`');
        } else if (!_savedConnections.containsKey(id) && conn['kind'] != 'mcp') {
          err('`$id` isn\'t set up (`nasaq connect add $id`)');
        } else {
          // Answered after a moment, like a server starting.
          Future.delayed(const Duration(milliseconds: 800), () => emit(_tested(conn, req)));
        }
      case 'setup_status':
        emit({'type': 'setup_status', 'req': ?req, ..._setupStatus()});
      case 'prepare_hirfa_env':
        final id = c['id'] as String?;
        if (id != null && _hirfa(id) == null) {
          err('no Hirfa `$id` here (see `nasaq hirfa list`)');
          break;
        }
        // Takes a while, like installing packages; other commands are answered meanwhile.
        _prepare(id).then((items) => emit({'type': 'hirfa_env_prepared', 'req': ?req, 'items': items}));
      case 'shutdown':
        return false;
      default:
        final cmd = '${c['cmd']}';
        final fields = {...c}..remove('cmd');
        if (cmd == 'submit_task') {
          requests.beforeSubmit();
        }
        final reply =
            execution.answer(cmd, fields, req) ??
            existing.answer(cmd, fields, req) ??
            existing.decorate(
              requests.answer(cmd, fields, req) ??
                  environment.answer(cmd, fields, req) ??
                  assigning.answer(cmd, fields, req) ??
                  planning.answer(cmd, fields, req),
            );
        if (reply == null) {
          err('unknown command');
        } else {
          emit({
            for (final e in reply.entries)
              if (e.value != null || e.key != 'req') e.key: e.value,
          });
        }
    }
    return true;
  }

  /// Where a rule file lives: the project folder, or your defaults in FAKE_NASAQ_HOME/defaults.
  String _rulePath(String scope, String name) => scope == 'default' ? '${_home.path}/defaults/$name' : '$cwd/$name';

  bool _isRule(String scope, String name) =>
      (scope == 'default' ? _defaultRuleFiles : _ruleFiles).any((r) => r.$2 == name);

  Map<String, dynamic> _ruleItem(String scope, String kind, String name) {
    final f = File(_rulePath(scope, name));
    final exists = kind == 'project' ? true : f.existsSync();
    return {
      'scope': scope,
      'kind': kind,
      'name': name,
      'path': f.path,
      'exists': exists,
      'truncated': exists && f.existsSync() && f.lengthSync() > 20000,
      'starter': name == 'NASAQ.md' || kind == 'policy',
      if (scope == 'project' && kind == 'policy') 'inherit': _inheritRules,
    };
  }

  /// Connected providers (`remove_provider` takes them out for this run).
  final _providers = <String>['anthropic', 'openai'];

  /// This project's own settings; your defaults are in FAKE_NASAQ_HOME/settings.json.
  final _project = <String, String?>{};
  bool _inheritRules = true;

  File get _settingsFile => File('${_home.path}/settings.json');

  Map<String, String?> get _defaults {
    try {
      return (jsonDecode(_settingsFile.readAsStringSync()) as Map).cast<String, String?>();
    } on Object {
      return {};
    }
  }

  void _saveDefaults(Map<String, String?> d) {
    _home.createSync(recursive: true);
    _writeAtomic(_settingsFile.path, jsonEncode(d));
  }

  Map<String, dynamic> _settings(Object? req) {
    final d = _defaults;
    final p = d['provider'] ?? provider;
    String? modelOf(String? pr) => pr == null ? null : d['model:$pr'] ?? (pr == 'openai' ? 'gpt-5' : model);
    final ep = _project['provider'] ?? p;
    return {
      'type': 'settings',
      'req': ?req,
      'project': true,
      'items': [
        {
          'key': 'mode',
          'default': d['mode'],
          'project': _project['mode'],
          'effective': _project['mode'] ?? d['mode'] ?? 'ask',
          'error': null,
          'choices': ['plan', 'ask', 'auto', 'bypass'],
        },
        {'key': 'inherit_rules', 'default': true, 'project': _inheritRules, 'effective': _inheritRules},
        {'key': 'provider', 'default': p, 'project': _project['provider'], 'effective': ep, 'choices': _providers},
        {
          'key': 'model',
          'default': modelOf(p),
          'project': _project['model'],
          'effective': _project['model'] ?? modelOf(ep),
        },
        {
          'key': 'cloud',
          'default': _capDefault['cloud'] ?? 'ask',
          'project': _capProject['cloud'],
          'effective': _cloud,
          'choices': ['never', 'ask', 'allow'],
        },
        {
          'key': 'notify',
          'default': d['notify'],
          'project': _project['notify'],
          'effective': _project['notify'] ?? d['notify'] ?? 'on',
          'choices': ['on', 'off', ...fakeNoticeKinds],
          'os': execution.os,
          'os_reason': execution.osReason,
        },
        for (final k in {..._capDefault.keys, ..._capProject.keys}.where((k) => k != 'cloud').toList()..sort())
          {
            'key': k,
            'default': _capDefault[k],
            'project': _capProject[k],
            'effective': _capProject[k] ?? _capDefault[k],
          },
      ],
      'files': {
        'default_instructions': _rulePath('default', 'NASAQ.md'),
        'default_policy': _rulePath('default', 'policy.toml'),
        'project': _rulePath('project', '.nasaq/project.toml'),
        'project_policy': _rulePath('project', '.nasaq/policy.toml'),
      },
    };
  }

  /// Changes one setting like the engine does; the problem, or null.
  String? _setSetting(String key, String scope, Object? raw) {
    final v = raw == null || '$raw'.trim().isEmpty ? null : '$raw'.trim();
    final d = _defaults;
    switch ((key, scope)) {
      case ('mode', _):
        if (v != null && !['plan', 'ask', 'auto', 'bypass'].contains(v)) {
          return 'unknown mode `$v` (plan, ask, auto or bypass)';
        }
        if (scope == 'default') {
          _saveDefaults({...d, 'mode': v});
        } else {
          _project['mode'] = v;
        }
      case ('inherit_rules', 'project'):
        if (v != null && v != 'true' && v != 'false') return '`inherit_rules` is true or false, not `$v`';
        _inheritRules = v != 'false';
      case ('inherit_rules', _):
        return '`inherit_rules` is a project setting';
      case ('provider', _):
        if (v != null && !_providers.contains(v)) return 'no provider named `$v`';
        if (scope == 'default') {
          if (v == null) return "the default provider can't be empty";
          _saveDefaults({...d, 'provider': v});
        } else {
          _project['provider'] = v;
        }
      case ('model', _):
        if (scope == 'default') {
          if (v == null) return "the default model can't be empty";
          final p = d['provider'] ?? provider;
          if (p == null) return 'connect a provider first';
          _saveDefaults({...d, 'model:$p': v});
        } else {
          _project['model'] = v;
        }
      case ('notify', _):
        final problem = fakeNotifyProblem(v);
        if (problem != null) return problem;
        if (scope == 'default') {
          _saveDefaults({...d, 'notify': v});
        } else {
          _project['notify'] = v;
        }
        execution.notify = _project['notify'] ?? _defaults['notify'] ?? 'on';
      case _ when key == 'cloud' || key.startsWith('pin.') || key.startsWith('model.'):
        if (v != null) {
          if (key == 'cloud' && !['never', 'ask', 'allow'].contains(v)) {
            return '`cloud` is never, ask or allow, not `$v`';
          }
          if (key.startsWith('pin.')) {
            final cap = _capabilityDefs.where((c) => c['id'] == key.substring(4)).firstOrNull;
            if (cap == null) return 'no installed capability `${key.substring(4)}`';
            final m = (cap['methods'] as List).cast<Map<String, dynamic>>().where((m) => m['id'] == v).firstOrNull;
            if (m == null) return '`${cap['id']}` has no method `$v`';
            if (m['chain_only'] == true) return '`$v` only runs inside a chain of `${cap['id']}`';
          }
          if (key.startsWith('model.')) {
            if (!['text', 'vision', 'image', 'embed'].contains(key.substring(6))) {
              return '`$key`: the model capabilities are text, vision, image, embed';
            }
            if (!v.contains(':')) return 'write the model as provider:model';
            if (!_providers.contains(v.split(':').first)) return 'no provider named `${v.split(':').first}`';
          }
        }
        final m = scope == 'default' ? _capDefault : _capProject;
        if (v == null) {
          m.remove(key);
        } else {
          m[key] = v;
        }
      default:
        return 'unknown setting `$key` (mode, inherit_rules, provider, model, cloud, notify, pin.<capability> or model.<ability>)';
    }
    record('setting.changed', {'key': key, 'scope': scope, 'to': v});
    return null;
  }

  /// Capability settings in each layer (`cloud`, `pin.<capability>`, `model.<ability>`).
  final _capDefault = <String, String>{}, _capProject = <String, String>{};
  String get _cloud => _capProject['cloud'] ?? _capDefault['cloud'] ?? 'ask';

  /// Saved connections: plain values by id; secrets are only remembered as set.
  final _savedConnections = <String, Map<String, String>>{};
  final _secretsSet = <String>{};

  static const _capabilityDefs = <Map<String, dynamic>>[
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
          'good_for': ['scans', 'photos'],
        },
      ],
    },
    {
      'id': 'web.search',
      'tool': 'web_search',
      'summary': 'Search the web and return links with snippets.',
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

  /// The connections the Hiraf define: the two search services, then imported MCP servers.
  late final _connections = <Map<String, dynamic>>[..._connectionDefs];

  static const _connectionDefs = <Map<String, dynamic>>[
    {
      'id': 'searxng',
      'name': 'SearXNG',
      'docs': 'A search server you run, such as `docker run -p 8888:8080 searxng/searxng`.',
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
    {
      'id': 'supabase',
      'name': 'Supabase',
      'docs': 'The project URL and a service key from the Supabase dashboard.',
      'hirfa': 'web-dev',
      'kind': 'service',
      'fields': [
        {'name': 'url', 'label': 'Project URL', 'secret': false, 'default': null},
        {'name': 'service_key', 'label': 'Service key', 'secret': true, 'default': null},
      ],
    },
  ];

  String? _cantRun(Map<String, dynamic> cap, Map<String, dynamic> m) {
    if (m['run'] == 'cloud' && _cloud == 'never') return 'it runs in the cloud and this project says `cloud = never`';
    final conn = m['connection'] as String?;
    if (conn != null && !_savedConnections.containsKey(conn)) {
      return '$conn isn\'t connected (`nasaq connect add $conn`)';
    }
    for (final step in (m['steps'] as List?)?.cast<String>() ?? const <String>[]) {
      final why = _cantRun(
        cap,
        (cap['methods'] as List).cast<Map<String, dynamic>>().firstWhere((x) => x['id'] == step),
      );
      if (why != null) return 'step $step: $why';
    }
    return null;
  }

  Map<String, dynamic> _capability(Map<String, dynamic> cap) {
    final methods = (cap['methods'] as List).cast<Map<String, dynamic>>();
    final pin = _capProject['pin.${cap['id']}'] ?? _capDefault['pin.${cap['id']}'];
    Map<String, dynamic>? picked;
    final skipped = <Map<String, String>>[];
    for (final m in [...methods.where((m) => m['id'] == pin), ...methods.where((m) => m['id'] != pin)]) {
      if (m['chain_only'] == true) continue;
      final why = _cantRun(cap, m);
      if (why != null) {
        skipped.add({'method': '${m['id']}', 'reason': why});
      } else if (picked == null) {
        final steps = m['kind'] == 'chain' ? (m['steps'] as List).cast<String>() : ['${m['id']}'];
        picked = {
          'method': m['id'],
          'steps': steps,
          'runs': [for (final st in steps) methods.firstWhere((x) => x['id'] == st)['run']],
        };
      } else {
        skipped.add({'method': '${m['id']}', 'reason': 'a method earlier in the order can run'});
      }
    }
    return {
      ...cap,
      'methods': [
        for (final m in methods)
          {'connection': null, 'needs': null, 'chain_only': false, 'steps': [], 'good_for': [], ...m},
      ],
      'picked': picked,
      'skipped': skipped,
    };
  }

  List<Map<String, dynamic>> get _connectionItems => [
    for (final c in _connections)
      {
        ...c,
        'connected': _savedConnections.containsKey(c['id']),
        'fields': [
          for (final f in (c['fields'] as List).cast<Map<String, dynamic>>())
            {
              ...f,
              'value': f['secret'] == true ? null : _savedConnections[c['id']]?[f['name']],
              'set': f['secret'] == true
                  ? _secretsSet.contains('${c['id']}/${f['name']}')
                  : _savedConnections[c['id']]?.containsKey(f['name']) == true,
            },
        ],
      },
  ];

  /// Saves a connection like the engine: plain fields take their default, a secret is required.
  String? _addConnection(String id, Map<String, dynamic> given) {
    final def = _connections.where((c) => c['id'] == id).firstOrNull;
    if (def == null) return 'no installed Hirfa defines the connection `$id`';
    final fields = (def['fields'] as List).cast<Map<String, dynamic>>();
    for (final k in given.keys) {
      if (!fields.any((f) => f['name'] == k)) return '`$id` has no field `$k`';
    }
    final values = <String, String>{}, secrets = <String>[];
    for (final f in fields) {
      final raw = '${given[f['name']] ?? ''}'.trim();
      final v = raw.isEmpty ? f['default'] as String? : raw;
      if (v == null) return '`$id` needs ${f['label']}';
      if (f['secret'] == true) {
        secrets.add('$id/${f['name']}');
      } else {
        values['${f['name']}'] = v;
      }
    }
    _savedConnections[id] = values;
    _secretsSet.addAll(secrets);
    record('connection.added', {'id': id});
    return null;
  }

  // ---- Hiraf, packages and the getting-started checklist ----

  static const _fakeLibrary = '~/.local/share/nasaq/hiraf';

  /// The installed Hiraf (before on/off is applied): a library Hirfa with two versions whose
  /// packages aren't prepared, and one from `NASAQ_HIRAF` whose packages are, with one that failed.
  final _hiraf = <Map<String, dynamic>>[
    {
      'id': 'media',
      'name': 'Media',
      'version': '1.2.0',
      'description': 'Read documents, search the web and make images.',
      'source': 'library',
      'dir': '$_fakeLibrary/media/1.2.0',
      'folder': '$_fakeLibrary/media',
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
      'id': 'dev-kit',
      'name': 'Dev kit',
      'version': '0.0.1',
      'description': 'Tools for working on NASAQ itself.',
      'source': 'env',
      'dir': '/work/hiraf/dev-kit',
      'folder': '/work/hiraf/dev-kit',
      'can_pin': false,
      'can_remove': false,
      'versions': ['0.0.1'],
      'pinned': null,
      'note': null,
      'skills': ['release-notes'],
      'capabilities': <String>[],
      'connections': <String>[],
      'env': {
        'state': 'ready',
        'packages': ['weasyprint', 'markdown'],
        'failed': ['weasyprint'],
        'python': '~/.local/share/nasaq/envs/py-1a2b/bin/python',
      },
    },
  ];

  /// Hiraf turned off for every project, and this project's own choices.
  final _hirafOff = <String>{};
  final _hirafProject = <String, bool>{};

  Map<String, dynamic>? _hirfa(String id) => _hiraf.where((h) => h['id'] == id).firstOrNull;

  bool _hirfaOn(String id) => _hirafProject[id] ?? !_hirafOff.contains(id);

  List<Map<String, dynamic>> get _hirafItems => [
    for (final h in _hiraf)
      {
        ...h,
        'enabled': _hirfaOn('${h['id']}'),
        'disabled_everywhere': _hirafOff.contains(h['id']),
        'project_enabled': _hirafProject[h['id']],
        if (!_hirfaOn('${h['id']}')) ...{'skills': <String>[], 'capabilities': <String>[], 'connections': <String>[]},
      },
  ];

  /// What a source would install: its id from the folder, file or repository name, version 1.0.0.
  /// A source containing `fail` can't be read.
  (Map<String, dynamic>?, String?) _inspect(String source, String scope) {
    final name = source.split(RegExp(r'[\\/:]')).lastWhere((p) => p.isNotEmpty, orElse: () => '');
    final base = name.replaceAll(RegExp(r'\.(zip|git)$'), '');
    final id = _slug(base);
    if (id.isEmpty || source.contains('fail')) {
      return (null, "`$source` isn't a folder, a .zip file or a Git URL (https://, ssh:// or git@)");
    }
    final project = scope == 'project';
    final have = _hirfa(id);
    return (
      {
        'id': id,
        'name': base,
        'version': '1.0.0',
        'description': 'Installed from $source.',
        'skills': ['$id-skill'],
        'capabilities': <Map<String, dynamic>>[],
        'connections': <String>[],
        'needs': ['python>=3.11'],
        'imported': true,
        'uses_cloud': false,
        'destination': project ? '$cwd/.nasaq/hiraf/$id' : '$_fakeLibrary/$id/1.0.0',
        'exists': have != null,
      },
      null,
    );
  }

  void _install(Map<String, dynamic> p, String scope) {
    final project = scope == 'project';
    _hiraf.removeWhere((h) => h['id'] == p['id']);
    _hiraf.add({
      'id': p['id'],
      'name': p['name'],
      'version': p['version'],
      'description': p['description'],
      'source': project ? 'project' : 'library',
      'dir': p['destination'],
      'folder': project ? p['destination'] : '$_fakeLibrary/${p['id']}',
      'can_pin': !project,
      'can_remove': true,
      'versions': project ? <String>[] : [p['version']],
      'pinned': null,
      'note': null,
      'skills': p['skills'],
      'capabilities': <String>[],
      'connections': <String>[],
      'env': {
        'state': 'missing',
        'packages': ['requests'],
        'failed': <String>[],
        'python': null,
      },
    });
    record('hirfa.installed', {'id': p['id'], 'version': p['version']});
  }

  /// Imports each server of an MCP config as `mcp-<id>` with a connection; a header or env value
  /// written as `${input:…}` makes it not connected, with that field missing.
  (List<Map<String, dynamic>>?, String?) _importMcp(String text, String scope) {
    Object? j;
    try {
      j = jsonDecode(text);
    } on FormatException catch (e) {
      return (null, 'not JSON: ${e.message}');
    }
    if (j is! Map) return (null, 'expected a JSON object with `mcpServers` or `servers`');
    final servers = j['mcpServers'] ?? j['servers'] ?? (j['mcp'] is Map ? (j['mcp'] as Map)['servers'] : null);
    if (servers is! Map || servers.isEmpty) return (null, 'no `mcpServers` or `servers` in this config');
    final out = <Map<String, dynamic>>[];
    for (final e in servers.entries) {
      final id = _slug('${e.key}');
      final v = e.value is Map ? (e.value as Map).cast<String, dynamic>() : <String, dynamic>{};
      final values = <String, dynamic>{...?(v['env'] as Map?), ...?(v['headers'] as Map?)};
      final missing = [
        for (final f in values.entries)
          if ('${f.value}'.contains(r'${input:')) f.key.toLowerCase(),
      ];
      final secrets = [
        for (final f in values.entries)
          if (!'${f.value}'.contains(r'${input:') &&
              RegExp('key|token|secret|auth', caseSensitive: false).hasMatch(f.key))
            f.key.toLowerCase(),
      ];
      _connections.removeWhere((c) => c['id'] == id);
      _connections.add({
        'id': id,
        'name': e.key,
        'docs': 'Imported MCP server.',
        'hirfa': 'mcp-$id',
        'kind': 'mcp',
        'fields': [
          for (final f in [...missing, ...secrets]) {'name': f, 'label': f, 'secret': true, 'default': null},
        ],
      });
      if (missing.isEmpty) _savedConnections[id] = {};
      _hiraf.removeWhere((h) => h['id'] == 'mcp-$id');
      _hiraf.add({
        'id': 'mcp-$id',
        'name': '${e.key} (MCP)',
        'version': '1.0.0',
        'description': 'Imported MCP server.',
        'source': scope == 'project' ? 'project' : 'library',
        'dir': '$_fakeLibrary/mcp-$id/1.0.0',
        'folder': '$_fakeLibrary/mcp-$id',
        'can_pin': scope != 'project',
        'can_remove': true,
        'versions': ['1.0.0'],
        'pinned': null,
        'note': null,
        'skills': <String>[],
        'capabilities': ['mcp.$id'],
        'connections': [id],
        'env': {'state': 'none', 'packages': <String>[]},
      });
      out.add({
        'id': id,
        'name': e.key,
        'hirfa': 'mcp-$id',
        'capability': 'mcp.$id',
        'transport': v.containsKey('url') ? 'http' : 'stdio',
        'connected': missing.isEmpty,
        'missing': missing,
        'secrets': secrets,
        'notes': [if (v['type'] == 'sse') 'SSE servers are reached over streamable HTTP.'],
      });
    }
    record('mcp.imported', {'count': out.length});
    return (out, null);
  }

  Map<String, dynamic> _tested(Map<String, dynamic> conn, Object? req) => {
    'type': 'connection_tested',
    'req': ?req,
    'result': conn['kind'] == 'mcp'
        ? {
            'id': conn['id'],
            'ok': true,
            'kind': 'mcp',
            'server': {'name': '${conn['name']}', 'version': '0.3.1', 'protocol': '2025-06-18'},
            'tools': [
              {'name': 'search', 'description': 'Search ${conn['name']}.'},
              {'name': 'read', 'description': 'Read one item.'},
            ],
            'summary_updated': true,
          }
        : {'id': conn['id'], 'ok': true, 'kind': 'service', 'detail': 'answered a test search'},
  };

  /// Prepares the packages of [id] (every enabled Hirfa with packages when null), two seconds each.
  Future<List<Map<String, dynamic>>> _prepare(String? id) async {
    final out = <Map<String, dynamic>>[];
    // A snapshot: an install or import may change the list while this waits.
    final todo = _hiraf.where((h) => _hirfaOn('${h['id']}') && (id == null || h['id'] == id)).toList();
    for (final h in todo) {
      final env = (h['env'] as Map).cast<String, dynamic>();
      if (env['state'] == 'none') continue;
      await Future<void>.delayed(const Duration(seconds: 2));
      h['env'] = {...env, 'state': 'ready', 'python': '~/.local/share/nasaq/envs/py-1a2b/bin/python'};
      final item = {
        'id': h['id'],
        'kind': 'python',
        'ok': true,
        'dir': '~/.local/share/nasaq/envs/py-1a2b',
        'failed': env['failed'] ?? <String>[],
        'tool': 'uv',
        'secs': 2,
      };
      record('hirfa.env.prepared', item);
      out.add(item);
    }
    return out;
  }

  /// The getting-started checklist, worked out like `nasaq setup --json`.
  Map<String, dynamic> _setupStatus() {
    Map<String, dynamic> item(String id, String title, bool ok, String detail, Map<String, dynamic>? fix, bool req) => {
      'id': id,
      'title': title,
      'ok': ok,
      'detail': detail,
      'fix': ok ? null : fix,
      'required': req,
    };
    final connected = provider != null;
    final missing = [
      for (final h in _hiraf)
        if (_hirfaOn('${h['id']}') && (h['env'] as Map)['state'] == 'missing') '${h['id']}',
    ];
    final search = _savedConnections.keys.where((k) => const ['searxng', 'brave-search'].contains(k)).toList();
    final projects = _loadProjects().length;
    final items = [
      item(
        'provider',
        'Connect a model',
        connected,
        connected ? 'Connected: ${_providers.join(', ')}' : 'No model provider yet. Paste any API key (Anthropic, OpenAI, OpenRouter, Gemini, Groq…) or use a local Ollama.',
        {'label': 'Paste an API key', 'command': 'nasaq provider add', 'view': 'settings'},
        true,
      ),
      item(
        'roles',
        'Choose a model for each role',
        connected,
        connected
            ? 'Every role has a model it can reach. Change any of them whenever you like.'
            : 'Needs a model provider first.',
        {'label': 'Open roles', 'command': 'nasaq role list', 'view': 'roles'},
        false,
      ),
      item(
        'skills',
        'Prepare skill packages',
        missing.isEmpty,
        missing.isEmpty
            ? '${_hiraf.length} skill packages ready; their libraries are installed once for every project.'
            : "Not prepared yet: ${missing.join(', ')}. They get prepared the first time they're needed, or now in a minute or two.",
        {
          'label': 'Prepare now',
          'command': 'nasaq hirfa env',
          'action': {'cmd': 'prepare_hirfa_env'},
        },
        false,
      ),
      item(
        'search',
        'Connect web search',
        search.isNotEmpty,
        search.isEmpty
            ? 'Agents can still read Stack Overflow and fetch pages. For general web search connect one: LangSearch (free), Brave Search, Tavily or your own SearXNG.'
            : 'Using: ${search.join(', ')}',
        {'label': 'Add a search key', 'command': 'nasaq connect add langsearch', 'view': 'capabilities'},
        false,
      ),
      item(
        'tools',
        'Tools on this computer',
        false,
        'Missing: node (web apps, Cloudflare and Supabase). NASAQ can install them for you (per user) when a task needs them.',
        null,
        false,
      ),
      item(
        'project',
        'Open or create a project',
        projects > 0,
        projects > 0 ? '$projects project(s) registered.' : 'No projects yet.',
        {'label': 'Create a project', 'command': 'nasaq project new "My app"', 'view': 'projects'},
        false,
      ),
    ];
    return {
      'items': items,
      'done': items.where((i) => i['ok'] == true).length,
      'total': items.length,
      'ready': items.every((i) => i['ok'] == true || i['required'] != true),
    };
  }

  /// [rel] inside the project folder, or null when it leaves it.
  String? _inside(String rel) {
    final parts = rel.split(RegExp(r'[\\/]')).where((p) => p.isNotEmpty && p != '.').toList();
    if (parts.contains('..') || rel.startsWith('/') || rel.contains(':')) return null;
    return parts.isEmpty ? cwd : '$cwd/${parts.join('/')}';
  }

  /// Names in the folder's .gitignore (plain names and `name/` only, enough for the fake).
  Set<String> get _ignoredNames {
    final f = File('$cwd/.gitignore');
    if (!f.existsSync()) return const {};
    return {
      for (final l in f.readAsLinesSync())
        if (l.trim().isNotEmpty && !l.trim().startsWith('#')) l.trim().replaceAll(RegExp(r'^/|/$'), ''),
    };
  }

  static bool _secret(String name) =>
      name == '.env' || name.startsWith('.env.') || name.endsWith('.pem') || name.endsWith('.key');

  Map<String, dynamic> _listDir(String rel, String dir, Object? req) {
    final ignored = _ignoredNames;
    final entries = Directory(dir)
        .listSync(followLinks: false)
        .where((e) => !e.path.endsWith('${Platform.pathSeparator}.git'))
        .toList();
    String nameOf(FileSystemEntity e) => e.path.split(RegExp(r'[\\/]')).last;
    bool isDir(FileSystemEntity e) => e is Directory || (e is Link && FileSystemEntity.isDirectorySync(e.path));
    entries.sort((a, b) {
      if (isDir(a) != isDir(b)) return isDir(a) ? -1 : 1;
      return nameOf(a).toLowerCase().compareTo(nameOf(b).toLowerCase());
    });
    final prefix = rel.isEmpty ? '' : '${rel.replaceAll('\\', '/')}/';
    return {
      'type': 'dir',
      'req': ?req,
      'path': rel,
      'items': [
        for (final e in entries.take(2000))
          {
            'name': nameOf(e),
            'path': '$prefix${nameOf(e)}',
            'kind': isDir(e) ? 'dir' : 'file',
            'size': isDir(e) ? null : (e is File ? e.lengthSync() : null),
            'ignored': ignored.contains(nameOf(e)) || ignored.contains('$prefix${nameOf(e)}'),
            'secret': !isDir(e) && _secret(nameOf(e)),
            'link': e is Link,
          },
      ],
      'truncated': entries.length > 2000,
    };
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
    'ts': 'typescript',
    'py': 'python',
    'html': 'html',
    'css': 'css',
    'sh': 'bash',
    'ps1': 'powershell',
    'csv': 'csv',
    'xml': 'xml',
    'svg': 'svg',
  };

  Map<String, dynamic> _readFile(String rel, File f, int? maxBytes, Object? req) {
    final name = rel.split(RegExp(r'[\\/]')).last;
    final size = f.lengthSync();
    final out = <String, dynamic>{'type': 'file', 'req': ?req, 'path': rel, 'name': name, 'size': size};
    final ext = name.contains('.') ? name.split('.').last.toLowerCase() : '';
    if (_secret(name)) return {...out, 'kind': 'secret'};
    const media = {
      'png': 'image/png',
      'jpg': 'image/jpeg',
      'jpeg': 'image/jpeg',
      'gif': 'image/gif',
      'webp': 'image/webp',
      'svg': 'image/svg+xml',
      'pdf': 'application/pdf',
    };
    if (media.containsKey(ext)) {
      if (size > 20 * 1024 * 1024) return {...out, 'kind': 'too_large'};
      final bytes = f.readAsBytesSync();
      return {
        ...out,
        'kind': ext == 'pdf' ? 'pdf' : 'image',
        'media_type': media[ext],
        'data': base64Encode(bytes),
        if (ext == 'svg') 'text': utf8.decode(bytes, allowMalformed: true),
        if (ext == 'svg') 'language': 'svg',
      };
    }
    final limit = (maxBytes ?? 512 * 1024).clamp(1024, 4 * 1024 * 1024);
    final raf = f.openSync();
    final head = raf.readSync(limit);
    raf.closeSync();
    if (head.take(8000).contains(0)) return {...out, 'kind': 'binary'};
    final text = utf8.decode(head, allowMalformed: true);
    return {
      ...out,
      'kind': 'text',
      'language': _languages[ext] ?? 'text',
      'lines': '\n'.allMatches(text).length + (text.isEmpty || text.endsWith('\n') ? 0 : 1),
      'truncated': size > head.length,
      'text': text,
    };
  }

  void _writeAtomic(String path, String text) {
    final f = File(path);
    f.parent.createSync(recursive: true);
    final tmp = File('$path.tmp')..writeAsStringSync(text, flush: true);
    tmp.renameSync(path);
  }

  /// Project role and route bindings (kept in memory); global ones live in FAKE_NASAQ_HOME.
  final projectBindings = <String, Map<String, dynamic>>{'roles': {}, 'routes': {}};
  bool roleRunning = false;

  bool get _isProject =>
      File('$cwd/.nasaq/project.toml').existsSync() ||
      _loadProjects().any((p) => p['path'] == Directory(cwd).absolute.path);

  File get _globalFile => File('${_home.path}/bindings.json');

  Map<String, Map<String, dynamic>> _loadGlobal() {
    final empty = <String, Map<String, dynamic>>{'roles': {}, 'routes': {}};
    if (!_globalFile.existsSync()) return empty;
    final j = (jsonDecode(_globalFile.readAsStringSync()) as Map).cast<String, dynamic>();
    return {
      for (final k in ['roles', 'routes']) k: ((j[k] as Map?) ?? {}).cast<String, dynamic>(),
    };
  }

  void _saveGlobal(Map<String, Map<String, dynamic>> b) {
    _home.createSync(recursive: true);
    _writeAtomic(_globalFile.path, jsonEncode(b));
  }

  /// A binding and where it is set: the project, then the global config.
  (String?, String) _lookup(String kind, String name) {
    final p = projectBindings[kind]![name] as String?;
    if (p != null) return (p, 'project');
    final g = _loadGlobal()[kind]![name] as String?;
    if (g != null) return (g, 'global');
    return (null, kind == 'roles' ? 'default' : 'unset');
  }

  static const _connected = {'anthropic', 'openai'};

  /// The model a role uses now, like the engine: its binding, then its fallbacks; routes that
  /// aren't set and providers that aren't connected are skipped; last, the default provider.
  Map<String, dynamic> _resolve(Map<String, dynamic> role, {String? request}) {
    final (set, setSource) = _lookup('roles', role['id'] as String);
    final first = request ?? set ?? role['default'] as String;
    final chain = [first, ...(role['fallback'] as List).cast<String>()];
    final skipped = <String>[];
    for (final (i, b) in chain.indexed) {
      var model = b;
      String? route;
      if (b.startsWith('route:')) {
        route = b.substring(6);
        final (m, _) = _lookup('routes', route);
        if (m == null) {
          skipped.add("$b: the route isn't set (`nasaq route set $route`)");
          continue;
        }
        model = m;
      }
      final p = model.split(':').first;
      if (!_connected.contains(p)) {
        skipped.add("$b: $p isn't connected (`nasaq provider add $p`)");
        continue;
      }
      return {
        'provider': p,
        'model': model.substring(p.length + 1),
        'binding': b,
        'source': i > 0 ? 'default' : (request != null ? 'request' : (set != null ? setSource : 'default')),
        'route': route,
        'skipped': skipped,
      };
    }
    if (provider == null) return {'error': 'no provider is connected (`nasaq provider add`)'};
    return {
      'provider': provider,
      'model': model,
      'binding': '$provider:$model',
      'source': 'fallback',
      'route': null,
      'skipped': skipped,
    };
  }

  List<Map<String, dynamic>> _roleItems() => [
    for (final r in _roles)
      {
        ...r,
        'binding': _lookup('roles', r['id'] as String).$1 ?? r['default'],
        'source': _lookup('roles', r['id'] as String).$2,
        'resolved': _resolve(r),
      },
  ];

  String _routeStrategy = 'quality';

  List<Map<String, dynamic>> _routeItems() {
    final names = ['fast', 'balanced', 'smart'];
    for (final m in [projectBindings['routes']!, _loadGlobal()['routes']!]) {
      for (final k in m.keys) {
        if (!names.contains(k)) names.add(k);
      }
    }
    return [
      for (final n in names)
        {'route': n, 'model': _lookup('routes', n).$1, 'source': _lookup('routes', n).$2, 'strategy': _routeStrategy},
    ];
  }

  /// Streams a role run: the first answer misses fields and is rejected, the second passes. Input
  /// containing "fail" is rejected three times and fails.
  Future<void> _runRole(Map<String, dynamic> role, String input, String? model) async {
    final id = role['id'] as String;
    final r = _resolve(role, request: model);
    emit({'type': 'role_started', 'role': id});
    record('role.started', {'role': id, 'provider': r['provider'], 'model': r['model'], 'source': r['source']});
    final finished = <String, dynamic>{
      'type': 'role_finished',
      'role': id,
      'provider': r['provider'],
      'model': r['model'],
      'source': r['source'],
      'skipped': r['skipped'] ?? [],
    };
    if (r['error'] != null) {
      emit({'type': 'role_finished', 'role': id, 'outcome': 'failed', 'error': r['error']});
      record('role.finished', {'role': id, 'outcome': 'failed'});
      roleRunning = false;
      return;
    }
    final fail = input.contains('fail');
    const max = 3;
    var attempt = 0;
    for (attempt = 1; attempt <= max; attempt++) {
      emit({'type': 'role_attempt', 'role': id, 'attempt': attempt, 'max': max});
      await _pause(700);
      if (!fail && attempt == 2) break;
      emit({
        'type': 'role_rejected',
        'role': id,
        'attempt': attempt,
        'errors': ['"language" is a required property', '"words" is a required property'],
      });
    }
    final words = RegExp(r'\S+').allMatches(input).length;
    final arabic = RegExp('[\u0600-\u06FF]').hasMatch(input);
    final used = fail ? max : attempt;
    emit({
      ...finished,
      'outcome': fail ? 'failed' : 'done',
      if (!fail)
        'output': {
          'summary': arabic ? 'نص قصير من $words كلمات.' : 'A short text of $words words.',
          'language': arabic ? 'ar' : 'en',
          'words': words,
        },
      if (!fail) 'attempts': used,
      if (fail) 'error': "the answer didn't match the role's schema after $max attempts",
      'input_tokens': 180 * used,
      'output_tokens': 24 * used,
    });
    record('role.finished', {'role': id, 'outcome': fail ? 'failed' : 'done', 'attempts': used});
    roleRunning = false;
  }

  Future<void> _runStage(String run, String stage) async {
    const steps = ['Reading the request', 'Checking the folder', 'Writing the artifact', 'Recording the run'];
    final outcome = Platform.environment['FAKE_NASAQ_STAGE_OUTCOME'] ?? 'done';
    emit({'type': 'stage_started', 'run': run, 'stage': stage});
    record('stage.started', {'run': run, 'stage': stage});
    for (var i = 0; i < steps.length; i++) {
      await _pause(700);
      emit({
        'type': 'stage_progress',
        'run': run,
        'stage': stage,
        'step': i + 1,
        'total': steps.length,
        'message': steps[i],
      });
      record('stage.progress', {'run': run, 'stage': stage, 'step': i + 1, 'total': steps.length});
    }
    await _pause(500);
    final artifact = '.nasaq/runs/$run/dummy.json';
    if (outcome == 'done') _writeAtomic('$cwd/$artifact', jsonEncode({'run': run, 'stage': stage, 'ok': true}));
    emit({
      'type': 'stage_finished',
      'run': run,
      'stage': stage,
      'outcome': outcome,
      'artifacts': outcome == 'done' ? [artifact] : [],
      'questions': outcome == 'needs_input' ? ['Which folder should the test stage read?'] : [],
      if (outcome == 'failed') 'error': 'dummy stage failed on purpose (FAKE_NASAQ_STAGE_OUTCOME)',
    });
    record('stage.finished', {'run': run, 'stage': stage, 'outcome': outcome});
    stageRun = null;
  }

  Future<void> _drain() async {
    while (queue.isNotEmpty) {
      await _request(queue.removeAt(0));
    }
  }

  Future<void> _pause(int ms) => Future<void>.delayed(Duration(milliseconds: ms));

  Future<void> _stream(String text, int ms) async {
    for (final w in RegExp(r'\S+\s*|\s+').allMatches(text)) {
      if (stopRequested) return;
      emit({'type': 'text', 'text': w.group(0)});
      outTokens += 1;
      await _pause(ms);
    }
  }

  Future<void> _request(String text) async {
    busy = true;
    stopRequested = false;
    final started = DateTime.now();
    emit({'type': 'request_started', 'conversation': conversation, 'text': text});
    state();
    record('request.started', {'text': text});
    inTokens += 2400;
    final slow = text.contains('slow') ? 220 : 45;
    String outcome = 'completed';
    String? error;

    if (text.contains('retry')) {
      emit({'type': 'retry', 'attempt': 1, 'wait_secs': 2, 'error': 'rate limited (429)'});
      record('request.retry', {'attempt': 1, 'wait_secs': 2});
      await _pause(2000);
    }

    if (text.contains('fail')) {
      await _stream("I'll try that. ", slow);
      outcome = 'failed';
      error = 'provider error: 500 Internal Server Error';
    } else {
      await _stream("I'll look at the project first, then make the change.\n\n", slow);
      emit({
        'type': 'todos',
        'todos': [
          {'content': 'Read the project layout', 'status': 'in_progress'},
          {'content': 'Write README.md', 'status': 'pending'},
          {'content': 'Run the tests', 'status': 'pending'},
        ],
      });
      emit({'type': 'tool_start', 'id': 'toolu_01', 'tool': 'search_glob', 'subject': '**/*.rs'});
      record('tool.started', {'tool': 'search_glob', 'subject': '**/*.rs'});
      await _pause(400);
      emit({
        'type': 'tool_end',
        'id': 'toolu_01',
        'tool': 'search_glob',
        'ok': true,
        'output': 'src/main.rs\nsrc/lib.rs\nsrc/auth/session.rs\ntests/session.rs',
      });
      record('tool.finished', {'tool': 'search_glob', 'ok': true, 'lines': 4});
      emit({
        'type': 'todos',
        'todos': [
          {'content': 'Read the project layout', 'status': 'completed'},
          {'content': 'Write README.md', 'status': 'in_progress'},
          {'content': 'Run the tests', 'status': 'pending'},
        ],
      });

      var write = true;
      if (mode == 'plan') {
        write = false;
        await _stream('Plan mode is on, so I will only describe the change.\n\n', slow);
      } else if (mode == 'ask' && !alwaysAllowed) {
        approval = Completer();
        emit({'type': 'approval', 'id': 'a1', 'tool': 'fs_write', 'subject': 'README.md', 'reason': 'writes a file'});
        state();
        final answer = await approval!.future;
        approval = null;
        final decision = answer['decision'];
        record('approval.decided', {'tool': 'fs_write', 'subject': 'README.md', 'decision': decision});
        if (decision == 'always') alwaysAllowed = true;
        if (decision == 'deny') {
          write = false;
          final fb = answer['feedback'];
          if (!stopRequested) {
            await _stream(
              fb == null ? 'Understood, I will not write the file.\n\n' : 'Understood: "$fb". Changing course.\n\n',
              slow,
            );
          }
        }
      }
      if (stopRequested) {
        outcome = 'stopped';
      } else {
        if (write) {
          emit({'type': 'tool_start', 'id': 'toolu_02', 'tool': 'fs_write', 'subject': 'README.md'});
          await _pause(300);
          emit({
            'type': 'tool_end',
            'id': 'toolu_02',
            'tool': 'fs_write',
            'ok': true,
            'output': 'Created README.md (12 lines)',
          });
          record('tool.finished', {'tool': 'fs_write', 'ok': true, 'lines': 1});
        }
        emit({'type': 'tool_start', 'id': 'toolu_03', 'tool': 'shell_run', 'subject': 'cargo test'});
        await _pause(700);
        emit({
          'type': 'tool_end',
          'id': 'toolu_03',
          'tool': 'shell_run',
          'ok': false,
          'output': 'running 42 tests\n...\ntest auth::session::expires ... FAILED\n\nfailures:\n    auth::session::expires\n\ntest result: FAILED. 41 passed; 1 failed',
        });
        record('tool.finished', {'tool': 'shell_run', 'ok': false, 'lines': 8});
        emit({
          'type': 'todos',
          'todos': [
            {'content': 'Read the project layout', 'status': 'completed'},
            {'content': 'Write README.md', 'status': write ? 'completed' : 'pending'},
            {'content': 'Run the tests', 'status': 'completed'},
          ],
        });
        await _stream(
          '${write ? 'Created `README.md`' : 'Left `README.md` alone'}. Tests: **41 passed, 1 failed** in `src/auth/session.rs`.\n\n'
          'Next steps:\n\n- Fix `expires` in the session test\n- Run `cargo test` again\n\n'
          '```bash\ncargo test auth::session\n```\n',
          slow,
        );
        if (stopRequested) outcome = 'stopped';
      }
    }

    emit({
      'type': 'request_finished',
      'outcome': outcome,
      'error': ?error,
      'input_tokens': 2400,
      'output_tokens': outTokens,
      'ms': DateTime.now().difference(started).inMilliseconds,
    });
    record('request.finished', {'outcome': outcome});
    emit({'type': 'usage', 'input_tokens': inTokens, 'output_tokens': outTokens});
    final existing = convs.where((c) => c['id'] == conversation).firstOrNull;
    if (existing == null) {
      convs.insert(0, {'id': conversation, 'title': text, 'updated_unix': _now(), 'requests': 1});
    } else {
      existing['requests'] = (existing['requests'] as int) + 1;
    }
    busy = false;
    state();
  }
}

const _ruleFiles = [
  ('instructions', 'NASAQ.md'),
  ('instructions', 'AGENTS.md'),
  ('instructions', 'CLAUDE.md'),
  ('policy', '.nasaq/policy.toml'),
  ('project', '.nasaq/project.toml'),
];

const _defaultRuleFiles = [('instructions', 'NASAQ.md'), ('policy', 'policy.toml')];

const _starters = {
  'default:NASAQ.md': '''# My rules for every project

NASAQ reads this before each project's own NASAQ.md. Put what is true everywhere.

- Language:
- Style:
''',
  'default:policy.toml': '''# Permission rules for every project. A project's own rules add to these.

# [[deny]]
# tool = "shell.run"
# match = ["rm -rf*"]
''',
  'NASAQ.md': '''# Rules for NASAQ in this project

NASAQ reads this file at the start of every request in this folder. Keep it short and specific.

## What this project is
-

## How to work here
- Build:
- Test:
- Style:

## Never
-
''',
  '.nasaq/policy.toml': '''# Permission rules for this project. Built-in rules always apply first.

[defaults]
mode = "ask"   # plan, ask, auto or bypass

# [[allow]]
# tool = "shell.run"
# match = ["npm test*"]
''',
};

/// A rough stand-in for the engine's policy check: known tables, `key = value` lines, a known mode.
String? _checkPolicy(String text) {
  final lines = text.split('\n');
  for (var i = 0; i < lines.length; i++) {
    final l = lines[i].split('#').first.trim();
    if (l.isEmpty) continue;
    if (l.startsWith('[')) {
      if (!['[defaults]', '[[allow]]', '[[ask]]', '[[deny]]'].contains(l)) return 'line ${i + 1}: unknown table $l';
      continue;
    }
    if (!l.contains('=')) return 'line ${i + 1}: expected key = value';
    final (k, v) = (l.split('=').first.trim(), l.split('=').sublist(1).join('=').trim());
    if (k == 'mode' && !['"plan"', '"ask"', '"auto"', '"bypass"'].contains(v)) {
      return 'line ${i + 1}: mode must be "plan", "ask", "auto" or "bypass"';
    }
  }
  return null;
}

const _stages = [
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
    'title': 'Istilam (intake)',
    'consumes': ['request', 'sources'],
    'produces': ['request.yaml', 'snapshot'],
    'gate': null,
    'available': false,
  },
  {
    'id': 'plan',
    'title': 'Al-Mukhattit (plan)',
    'consumes': ['request.yaml', 'snapshot'],
    'produces': ['mimar.yaml'],
    'gate': 'G1',
    'available': false,
  },
  {
    'id': 'assign',
    'title': 'Al-Muwazzi (assign)',
    'consumes': ['mimar.yaml'],
    'produces': ['mimar-plus.yaml'],
    'gate': 'G2',
    'available': true,
  },
  {
    'id': 'init',
    'title': 'Al-Muassis (init)',
    'consumes': ['mimar-plus.yaml'],
    'produces': ['env.toml', 'env.lock'],
    'gate': 'G3',
    'available': true,
  },
  {
    'id': 'build',
    'title': 'Al-Banna (build)',
    'consumes': ['mimar-plus.yaml', 'env.lock'],
    'produces': ['evidence.yaml'],
    'gate': null,
    'available': true,
  },
];

/// The built-in roles, as `nasaq-roles` defines them (crates/nasaq-roles/roles/*.yaml).
const _roles = <Map<String, dynamic>>[
  {
    'id': 'mukhattit',
    'display': {'en': 'Al-Mukhattit', 'ar': 'المخطِّط'},
    'purpose': 'Turn a task and its sources into a validated MIMAR plan.',
    'available': false,
    'default': 'route:smart',
    'fallback': ['route:balanced'],
  },
  {
    'id': 'muwazzi',
    'display': {'en': 'Al-Muwazzi', 'ar': 'الموزِّع'},
    'purpose': 'Assign each brick in the MIMAR plan a model, tools and a wave, within the pool and budget.',
    'available': false,
    'default': 'route:balanced',
    'fallback': ['route:smart'],
  },
  {
    'id': 'muassis',
    'display': {'en': 'Al-Muassis', 'ar': 'المؤسِّس'},
    'purpose': "Plan and set up the project's environment, diagnosing failures along the way.",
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

Future<void> main(List<String> args) async {
  if (args.isEmpty || args.contains('--help') && args.length == 1) {
    stdout.writeln('fake nasaq (protocol 1): project list|new|add|remove --json, serve --stdio -C <dir>');
    return;
  }
  switch (args.first) {
    case 'project':
      _projectCommand(args.sublist(1));
    case 'serve':
      final i = args.indexOf('-C');
      final cwd = i >= 0 && i + 1 < args.length ? args[i + 1] : Directory.current.path;
      await FakeServer(Directory(cwd).absolute.path).run();
    default:
      _fail('unknown command ${args.first}');
  }
}
