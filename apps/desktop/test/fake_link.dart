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
      default:
        return OkMessage(req);
    }
  }

  /// Commands sent without waiting whose replies the engine still sends.
  static const _answered = {'list_stages', 'get_layout', 'save_layout', 'unsubscribe_events'};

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
