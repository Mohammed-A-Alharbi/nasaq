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

import 'dart:async';
import 'dart:convert';
import 'dart:io';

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
  Completer<Map<String, dynamic>>? approval;
  bool stopRequested = false;
  bool alwaysAllowed = false;

  static String _newId() {
    final r = DateTime.now().microsecondsSinceEpoch.toRadixString(16);
    return '${r.substring(r.length - 8, r.length - 4)}-${r.substring(r.length - 4)}';
  }

  void emit(Map<String, dynamic> m) => stdout.writeln(jsonEncode(m));

  void record(String kind, Map<String, dynamic> payload) => events.add({
    'seq': events.length + 1,
    'ts_ms': DateTime.now().millisecondsSinceEpoch,
    'schema': 1,
    'kind': kind,
    'project': 'fake',
    'payload': {...payload, 'conversation': conversation},
  });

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
    void err(String m) => emit({'type': 'error', 'req': ?req, 'message': m});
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
        emit({
          'type': 'providers',
          'req': ?req,
          'items': provider == null
              ? []
              : [
                  {'name': provider, 'kind': 'anthropic', 'default_model': 'claude-sonnet-5-5', 'is_default': true},
                  {'name': 'openai', 'kind': 'openai', 'default_model': 'gpt-5', 'is_default': false},
                ],
        });
      case 'list_models':
        emit({
          'type': 'models',
          'req': ?req,
          'provider': c['provider'] ?? provider ?? 'anthropic',
          'items': ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-haiku-5', 'claude-fable-1'],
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
      case 'shutdown':
        return false;
      default:
        err('unknown command');
    }
    return true;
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
