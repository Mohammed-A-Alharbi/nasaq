// The execution side of the fake engine (execution.md §3–§4, M8): one brick at a time, built by
// Al-Banna and verified by Al-Mudaqqiq, answered like `nasaq serve --stdio` answers it
// (engine-protocol.md § Execution). Shared by `tool/fake_engine.dart` and the desktop tests
// (`test/fake_execution.dart`), so it uses only `dart:` libraries and speaks JSON.
//
// The bricks are those of tool/fake_planning.dart's plan, each with its own story:
//
// - 0.1.1.1 *Write NASAQ.md*: builds, passes every check and the review, and waits at its `review`
//   gate; approving it merges it into the run branch.
// - 1.1.1.1 *Caps table and migration*: the first attempt adds `#[ignore]` to a test, which the
//   false-fix check catches (rework); the second passes and waits for review. Sending it back
//   starts a third attempt with the note.
// - 1.2.1.1 *Warning email*: the first attempt fails its acceptance check (rework), the second
//   adds a key-shaped literal and the secret scan blocks it; a retry passes, and with no gate it is
//   merged at once.
// - 1.1.2.1 *Billing sync* (high risk): waits at `approve_before`; once approved it builds at
//   autonomy 2, where the builder's `shell_run` waits for `approve_build_step`.
// - 1.1.1.2 depends on 1.1.1.1, so it can't start until that is done.
//
// With [FakeExecution.singleModel] only one model is connected: every review runs on the
// builder's model and each brick's `review` gate is raised (`source: same_model`). The end of a
// run (M10: `approve_after`, review minutes, the report and G4 Delivery) is tool/fake_delivery.dart.
//
// M11: each attempt sends `brick_isolation` for [FakeExecution.tier] (`host`, `container`, or
// `fallback`: the project wants a container and no runtime answers). 1.1.1.1's first attempt has
// the guard deny `rm -rf ../shared` and its second compacts old tool output; 1.2.1.1's second has a
// secret hidden from the model. The guard's records go in the evidence (`guard`), the builders'
// prompt-cache use in each brick's `used.cache`, and the run's `costs` are recomputed on every
// push. A run that needs a person sends `run_notice`, its `os` from [FakeExecution.notify] (the
// fake never shows an OS notification: `shown` only says it would have).

import 'dart:async';

import 'fake_planning.dart';

part 'fake_coordinator.dart';
part 'fake_delivery.dart';

Map<String, dynamic> _error(Object? req, String message, [String code = 'failed']) => {
  'type': 'error',
  'req': req,
  'code': code,
  'message': message,
};

int _now() => DateTime.now().millisecondsSinceEpoch ~/ 1000;

/// The kinds of `run_notice` the `notify` setting can pick (M11).
const fakeNoticeKinds = [
  'gate',
  'review',
  'approval',
  'budget',
  'blocked',
  'paused',
  'review_day',
  'delivery',
  'finished',
  'failed',
];

/// What is wrong with a `notify` value (`on`, `off`, or kinds separated by commas), or null.
String? fakeNotifyProblem(String? v) {
  if (v == null || v == 'on' || v == 'off') return null;
  final kinds = [for (final k in v.split(',')) k.trim()];
  final bad = kinds.where((k) => !fakeNoticeKinds.contains(k)).toList();
  if (kinds.isEmpty || bad.isNotEmpty) {
    return '`notify` is on, off or kinds separated by commas (${fakeNoticeKinds.join(', ')}), not `${bad.isEmpty ? v : bad.first}`';
  }
  return null;
}

/// The commit the fake run branch starts at.
const fakeRunBase = '4be1c2d9a0f1e2d3c4b5a6978877665544332211';

/// The note a single-model review gives.
const fakeSameModelReason =
    "Only one model is connected: the review ran on the builder's model, so a person reviews it";

/// Every brick of the fake plan, by code.
Map<String, Map<String, dynamic>> _planBricks() {
  final out = <String, Map<String, dynamic>>{};
  void walk(List list) {
    for (final n in list.cast<Map<String, dynamic>>()) {
      if (n['type'] == 'brick') out['${n['id']}'] = n;
      walk(n['children'] as List? ?? const []);
    }
  }

  walk(fakePlanJson(rev: 2)['tree'] as List);
  return out;
}

/// The execution commands of the fake engine.
class FakeExecution {
  FakeExecution({required this.emit, required this.record});

  /// Where messages and events go.
  FakeEmit emit;
  FakeRecord record;

  /// Only one model is connected: reviews run on the builder's model and raise the gate.
  bool singleModel = false;

  /// The pause between a build's steps (none in tests).
  Duration stepDelay = Duration.zero;

  /// The cap of a waves run of the whole plan (tool/fake_coordinator.dart).
  double wavesCap = 2.0;

  /// Waves runs of the whole plan, by Al-Munassiq (M9).
  late final coordinator = FakeCoordinator(this);

  /// Review minutes, run reports and G4 Delivery (M10).
  late final delivery = FakeDelivery(this);

  /// Bricks that wait at `approve_after` once merged into the run branch (M10).
  final approveAfter = <String>{};

  /// `origin` is on GitHub and `gh` is signed in: G4 offers a pull request first.
  bool github = true;

  /// A file that conflicts with the target the first time a run is delivered (null: none).
  String? deliveryConflict;

  /// `[review] minutes_per_day`.
  int minutesPerDay = 90;

  /// The tier each attempt runs in (M11): `host`, `container`, or `fallback`.
  String tier = 'host';

  /// The `notify` setting in force: `on`, `off`, or kinds separated by commas.
  String notify = 'on';

  /// Whether this computer could show an OS notification (the `notify` item's `os`): `available`,
  /// `unavailable` (with [osReason]) or `off` (`NASAQ_NOTIFY=off`).
  String os = 'available';
  String? osReason;

  /// In a waves run, 1.1.2.1's review doesn't fit today: the run waits for the next UTC day
  /// (tool/fake_coordinator.dart).
  bool reviewDay = false;

  /// The runs, newest first, as `run.yaml` has them.
  final runs = <Map<String, dynamic>>[];

  /// Each brick's evidence pack and patch.
  final packs = <String, Map<String, dynamic>>{};
  final patches = <String, String>{};

  /// Bricks done in runs before this engine started (their dependants can start).
  final done = <String>{};

  /// What was last sent with each command.
  final last = <String, Map<String, Object?>>{};

  final _bricks = _planBricks();

  /// The guard's records of each brick in each run, by `run/brick` (the evidence's `guard`).
  final _guards = <String, List<Map<String, dynamic>>>{};
  final _approvals = <String, Completer<String>>{};
  bool _running = false, _stop = false;
  int _sha = 0;

  /// The newest run that has [brick].
  Map<String, dynamic>? _runWith(String brick, [Object? id]) => runs
      .where((r) => (id == null || r['id'] == id) && (r['bricks'] as List).any((b) => (b as Map)['brick'] == brick))
      .firstOrNull;

  Map<String, dynamic>? _runById(Object? id) =>
      id == null ? runs.firstOrNull : runs.where((r) => r['id'] == id).firstOrNull;

  Map<String, dynamic> _brickRun(Map<String, dynamic> run, String brick) =>
      (run['bricks'] as List).cast<Map<String, dynamic>>().firstWhere((b) => b['brick'] == brick);

  /// The brick's state in its newest run, or its plan status.
  String _state(String brick) {
    final r = _runWith(brick);
    if (r == null && done.contains(brick)) return 'done';
    return r == null ? '${_bricks[brick]?['status'] ?? 'draft'}' : '${_brickRun(r, brick)['state']}';
  }

  String _nextSha() {
    _sha++;
    final h = (0x9f3e1a27 + _sha * 0x1013).toRadixString(16).padLeft(8, '0');
    return '$h${'0' * 32}';
  }

  // ---- What each brick is ----

  List<String> _gatesOf(Map<String, dynamic> b) {
    final hg = b['human_gate'];
    final gates = hg is List ? [for (final g in hg) '$g'] : ['$hg'];
    final risk = '${b['risk']}';
    return [
      if (gates.contains('approve_before') || risk == 'high' || risk == 'critical') 'approve_before',
      if (gates.contains('review') || risk != 'low' || singleModel) 'review',
      if (gates.contains('approve_after') || risk == 'critical' || approveAfter.contains('${b['id']}')) 'approve_after',
    ];
  }

  String _gateSource(Map<String, dynamic> b, String gate) {
    final hg = b['human_gate'];
    final planned = hg is List ? hg.contains(gate) : hg == gate;
    if (planned || (gate == 'approve_after' && approveAfter.contains('${b['id']}'))) return 'plan';
    final risk = '${b['risk']}';
    if (risk != 'low') return 'risk';
    return 'same_model';
  }

  Map<String, dynamic> _builder(String brick) {
    final b = _bricks[brick]!;
    final ask = b['risk'] == 'high' || b['risk'] == 'critical';
    final route = brick.startsWith('0.') ? 'fast' : 'balanced';
    return {
      'model': route == 'fast' ? 'groq:llama-4-scout' : 'anthropic:claude-sonnet-5-5',
      'route': route,
      'autonomy': ask ? 2 : 3,
      'mode': ask ? 'ask' : 'auto',
    };
  }

  Map<String, dynamic> _verifier(String brick) {
    final builder = '${_builder(brick)['model']}';
    if (singleModel) return {'model': builder, 'same_model': true, 'reason': fakeSameModelReason};
    return {
      'model': builder == 'anthropic:claude-sonnet-5-5' ? 'anthropic:claude-opus-5-5' : 'anthropic:claude-sonnet-5-5',
      'same_model': false,
      'reason': null,
    };
  }

  Map<String, dynamic> _limits(String brick) {
    final turns = (((_bricks[brick]!['estimate'] as Map)['ai_turns'] as num).toInt() * 1.5 + 5).round().clamp(10, 150);
    return {'turns': turns, 'cost_usd': 3.0, 'minutes': 30};
  }

  List<Map<String, dynamic>> _plannedChecks(String brick) {
    final b = _bricks[brick]!;
    final acc = (b['acceptance'] as List).cast<Map>();
    return [
      for (var i = 0; i < acc.length; i++)
        if (acc[i]['check'] != null) {'id': 'acceptance:${i + 1}', 'kind': 'acceptance', 'command': acc[i]['check']},
      {'id': 'project:1', 'kind': 'project', 'command': 'cargo test --workspace'},
      for (final k in ['touch_set', 'forbidden_paths', 'secret_scan', 'false_fix', 'diff_size'])
        {'id': k, 'kind': k, 'command': null},
    ];
  }

  /// Why [brick] can't start now (empty: it can).
  List<String> _problems(String brick) {
    final b = _bricks[brick];
    if (b == null) return ['no brick $brick in the live plan'];
    if (b['status'] == 'superseded') return ['$brick is superseded'];
    final state = _state(brick);
    final problems = <String>[
      if (state != 'ready' && state != 'rework' && state != 'skipped') '$brick is $state, not ready',
    ];
    for (final d in (b['depends_on'] as List? ?? const [])) {
      if (_state('$d') != 'done') problems.add('$brick depends on $d, which is not done yet');
    }
    return problems;
  }

  // ---- Commands ----

  /// The reply to an execution command, or null when [cmd] isn't one.
  Map<String, dynamic>? answer(String cmd, Map<String, Object?> f, Object? req) {
    final waves = coordinator.answer(cmd, f, req);
    if (waves != null) return waves;
    final end = delivery.answer(cmd, f, req);
    if (end != null) return end;
    switch (cmd) {
      case 'run_start':
        last[cmd] = f;
        final list = f['bricks'];
        final brick = '${f['brick'] ?? (list is List && list.isNotEmpty ? list.first : '')}';
        if (brick.isEmpty) return _error(req, '`run_start` needs `brick`');
        if (list is List && list.length > 1) return _error(req, 'M8 runs one brick at a time');
        final by = '${f['by'] ?? 'user:local'}';
        final problems = _problems(brick);
        if (f['dry_run'] == true) return _preflight(brick, problems, req);
        if (problems.isNotEmpty) return _error(req, problems.join('; '));
        if (!by.startsWith('user:')) return _error(req, 'only a person starts a run here', 'not_allowed');
        if (_running) return _error(req, 'a brick is already running in this engine', 'busy');
        final waiting = _runWith(brick);
        if (waiting != null && _brickRun(waiting, brick)['state'] == 'rework' && waiting['status'] != 'done') {
          scheduleMicrotask(() => _attempt(waiting, brick, note: null));
          return {'type': 'ok', 'req': req, 'run': waiting['id']};
        }
        final run = _newRun(brick, by);
        scheduleMicrotask(() => _begin(run, brick));
        return {'type': 'ok', 'req': req, 'run': run['id']};
      case 'get_run' || 'run_status':
        final run = _runById(f['run']);
        if (run != null) run['wait'] = waitOf(run);
        return {'type': 'run', 'req': req, 'run': run};
      case 'list_runs':
        return {
          'type': 'runs',
          'req': req,
          'items': [
            for (final r in runs)
              {
                'id': r['id'],
                'mode': r['mode'],
                'status': r['status'],
                'bricks': [for (final b in r['bricks'] as List) (b as Map)['brick']],
                'cost_usd': r['cost_usd'],
                'started_unix': r['started_unix'],
                'finished_unix': r['finished_unix'],
              },
          ],
        };
      case 'run_stop':
        final r = _runById(f['run']);
        if (r == null) return _error(req, 'no run to stop');
        final stopping = _running && r['status'] == 'running';
        if (stopping) _stop = true;
        return {'type': 'ok', 'req': req, 'stopping': stopping};
      case 'get_brick_run':
        final brick = '${f['brick']}';
        final r = _runWith(brick, f['run']);
        if (r == null) return _error(req, '$brick has not been in a run');
        final pack = packs[brick];
        return {
          'type': 'brick_run',
          'req': req,
          'run': r['id'],
          'brick': _brickRun(r, brick),
          'contract': _bricks[brick],
          'assignment': null,
          'checks': pack?['checks'] ?? const [],
          'review': pack?['review'],
          'report': pack?['report'],
          'commits': pack?['commits'] ?? {'base': fakeRunBase, 'head': null, 'list': const []},
          'context': pack?['context'] ?? _context(brick),
        };
      case 'decide_brick_gate':
        last[cmd] = f;
        return _decide(f, req);
      case 'send_back_brick':
        last[cmd] = f;
        final brick = '${f['brick']}';
        final note = '${f['note'] ?? ''}'.trim();
        if (note.isEmpty) return _error(req, '`send_back_brick` needs a note');
        final r = _runWith(brick, f['run']);
        if (r == null) return _error(req, '$brick has not been in a run');
        final b = _brickRun(r, brick);
        if (b['state'] != 'in_review' && b['state'] != 'blocked') {
          return _error(req, '$brick is ${b['state']}: only a brick in review or blocked can be sent back', 'conflict');
        }
        if (_running) return _error(req, 'a brick is already running in this engine', 'busy');
        final gate = _gate(b, 'review');
        if (gate != null && gate['status'] == 'awaiting') _decideGate(r, brick, gate, 'send_back', note, 'user:local');
        _move(r, brick, 'rework', reason: note);
        if (f['continue'] != false) scheduleMicrotask(() => _attempt(r, brick, note: note));
        return {'type': 'ok', 'req': req};
      case 'retry_brick':
        last[cmd] = f;
        final brick = '${f['brick']}';
        final r = _runWith(brick, f['run']);
        if (r == null) return _error(req, '$brick has not been in a run');
        final b = _brickRun(r, brick);
        if (b['state'] != 'blocked' && b['state'] != 'rework') {
          return _error(
            req,
            '$brick is ${b['state']}: only a blocked brick or one in rework can be retried',
            'conflict',
          );
        }
        if (_running) return _error(req, 'a brick is already running in this engine', 'busy');
        // Attempts are counted again from this one.
        b['max_attempts'] = (b['attempt'] as int) + 3;
        scheduleMicrotask(() => _attempt(r, brick, note: f['note'] as String?));
        return {'type': 'ok', 'req': req};
      case 'skip_brick':
        last[cmd] = f;
        final brick = '${f['brick']}';
        final reason = '${f['reason'] ?? ''}'.trim();
        if (reason.isEmpty) return _error(req, '`skip_brick` needs a reason');
        final r = _runWith(brick, f['run']);
        if (r == null) return _error(req, '$brick has not been in a run');
        final b = _brickRun(r, brick);
        if (!{'ready', 'rework', 'blocked', 'in_review'}.contains(b['state'])) {
          return _error(req, '$brick is ${b['state']}: it can\'t be skipped now', 'conflict');
        }
        if (_gate(b, 'approve_after')?['status'] == 'awaiting') {
          return _error(req, '$brick is in the run branch already: approve it or send it back', 'conflict');
        }
        for (final g in (b['gates'] as List).cast<Map<String, dynamic>>()) {
          if (g['status'] == 'awaiting' || g['status'] == 'pending') g['status'] = 'cancelled';
        }
        _move(r, brick, 'skipped', reason: reason);
        _finishRun(r, 'done');
        return {'type': 'ok', 'req': req};
      case 'approve_build_step':
        last[cmd] = f;
        final c = _approvals.remove('${f['id']}');
        if (c == null) return _error(req, 'no approval ${f['id']} is waiting', 'conflict');
        c.complete('${f['decision'] ?? 'once'}');
        return {'type': 'ok', 'req': req};
      case 'get_evidence':
        final brick = '${f['brick']}';
        final pack = packs[brick];
        return {
          'type': 'evidence',
          'req': req,
          'brick': brick,
          'path': '.nasaq/evidence/$brick/',
          'evidence': pack,
          'files': pack == null ? const <String>[] : ['evidence.yaml', 'diff.patch', 'README.md'],
          if (f['diff'] == true) 'diff': patches[brick] ?? '',
        };
      case 'list_review_queue':
        return {'type': 'review_queue', 'req': req, 'items': _queue(), 'capacity': delivery.capacity()};
      default:
        return null;
    }
  }

  Map<String, dynamic> _preflight(String brick, List<String> problems, Object? req) {
    final b = _bricks[brick];
    return {
      'type': 'run_preflight',
      'req': req,
      'ok': problems.isEmpty && !_running,
      'problems': [...problems, if (_running) 'a brick is already running in this engine'],
      'warnings': ["2 uncommitted changes in your branch aren't in the run"],
      'brick': brick,
      'builder': b == null ? null : _builder(brick),
      'verifier': b == null ? null : _verifier(brick),
      'gates': b == null
          ? const []
          : [
              for (final g in _gatesOf(b))
                {'gate': g, 'status': 'pending', 'source': _gateSource(b, g), 'reason': null, 'decisions': const []},
            ],
      'limits': b == null ? null : _limits(brick),
      'checks': b == null ? const [] : _plannedChecks(brick),
      'run_branch': 'nasaq/run-${(runs.length + 1).toString().padLeft(4, '0')}',
    };
  }

  List<Map<String, dynamic>> _queue() {
    final items = <Map<String, dynamic>>[];
    for (final r in runs.reversed) {
      for (final b in (r['bricks'] as List).cast<Map<String, dynamic>>()) {
        for (final g in (b['gates'] as List).cast<Map<String, dynamic>>()) {
          if (g['status'] != 'awaiting') continue;
          final plan = _bricks[b['brick']]!;
          final opened = (g['opened_unix'] ?? g['since_unix'] ?? r['updated_unix']) as int;
          final est = g['gate'] == 'approve_before' ? 0 : ((plan['estimate'] as Map)['review_min'] as num).toInt();
          items.add({
            'run': r['id'],
            'brick': b['brick'],
            'title': b['title'],
            'gate': g['gate'],
            'since_unix': opened,
            'same_model': (b['verifier'] as Map)['same_model'] == true,
            'risk': plan['risk'],
            'review_min': est,
            'evidence': b['evidence'],
            'opened_unix': opened,
            'waiting_secs': _now() - opened,
            'merge': g['gate'] == 'approve_after' ? b['merge'] : null,
            'estimate_min': est,
            'builder': b['builder'],
            'verifier': b['verifier'],
            'attempt': b['attempt'],
            'cost_usd': (b['used'] as Map)['cost_usd'],
          });
        }
      }
    }
    // Each fits what is left of today after the items before it.
    var left = (minutesPerDay - delivery.capacity0()).clamp(0, minutesPerDay);
    for (final i in items) {
      final m = i['estimate_min'] as int;
      i['fits_today'] = m <= left;
      if (m <= left) left -= m;
    }
    return items;
  }

  Map<String, dynamic>? _gate(Map<String, dynamic> b, String gate) =>
      (b['gates'] as List).cast<Map<String, dynamic>>().where((g) => g['gate'] == gate).firstOrNull;

  Map<String, dynamic> _decide(Map<String, Object?> f, Object? req) {
    final brick = '${f['brick']}';
    final gateKind = '${f['gate']}';
    final decision = '${f['decision']}';
    final by = '${f['by'] ?? 'user:local'}';
    if (!by.startsWith('user:')) return _error(req, 'only a person decides a B-gate', 'not_allowed');
    if (!{'approve', 'send_back', 'cancel'}.contains(decision)) return _error(req, 'unknown decision $decision');
    final r = _runWith(brick, f['run']);
    if (r == null) return _error(req, '$brick has not been in a run');
    final b = _brickRun(r, brick);
    final g = _gate(b, gateKind);
    if (g == null || g['status'] != 'awaiting') {
      return _error(req, 'the $gateKind gate of $brick is ${g?['status'] ?? 'not there'}, not awaiting', 'conflict');
    }
    final comment = '${f['comment'] ?? ''}'.trim();
    if (decision == 'send_back' && comment.isEmpty) return _error(req, 'sending back needs a comment');
    final carryOn = f['continue'] != false;
    if (gateKind == 'approve_after' && decision == 'cancel') {
      return _error(req, '$brick is in the run branch already: approve it or send it back', 'conflict');
    }
    if (carryOn && decision != 'cancel' && !(gateKind == 'approve_after' && decision == 'approve') && _running) {
      return _error(req, 'a brick is already running in this engine', 'busy');
    }
    final reply = _decideGate(r, brick, g, decision, comment, by, req: req, minutes: f['minutes']);
    switch (decision) {
      case 'approve' when gateKind == 'approve_after':
        scheduleMicrotask(() async {
          await _pause();
          _move(r, brick, 'done');
          _finishRun(r, 'done');
        });
      case 'approve' when gateKind == 'approve_before':
        if (carryOn) scheduleMicrotask(() => _attempt(r, brick, note: null));
      case 'approve':
        scheduleMicrotask(() => _merge(r, brick));
      case 'send_back':
        _move(r, brick, 'rework', reason: comment);
        if (carryOn) scheduleMicrotask(() => _attempt(r, brick, note: comment));
      case 'cancel':
        _move(r, brick, 'skipped', reason: comment.isEmpty ? 'cancelled at the $gateKind gate' : comment);
        _finishRun(r, 'done');
    }
    return reply;
  }

  /// Records [decision] on gate [g] and returns its `brick_gate` reply.
  Map<String, dynamic> _decideGate(
    Map<String, dynamic> r,
    String brick,
    Map<String, dynamic> g,
    String decision,
    String comment,
    String by, {
    Object? req,
    Object? minutes,
  }) {
    g['status'] = switch (decision) {
      'approve' => 'approved',
      'send_back' => 'sent_back',
      _ => 'cancelled',
    };
    final review = delivery.minutesOf('${r['id']}', brick, '${g['gate']}', minutes);
    (g['decisions'] as List).add({
      'decision': decision,
      'by': by,
      'comment': comment,
      'unix': _now(),
      'minutes': review['minutes'],
    });
    delivery.record(r, brick, g, decision, by, review);
    r['waiting'] = <Map<String, dynamic>>[
      for (final w in (r['waiting'] as List).cast<Map<String, dynamic>>())
        if (w['brick'] != brick || w['gate'] != g['gate']) w,
    ];
    record('gate.decided', {
      'gate': 'B',
      'kind': g['gate'],
      'run': r['id'],
      'brick': brick,
      'decision': decision,
      'by': by,
      'comment': comment,
    });
    final msg = {
      'type': 'brick_gate',
      'req': req,
      'run': r['id'],
      'brick': brick,
      'gate': _gateJson(g),
      'review': review,
    };
    if (req == null) emit(msg);
    return msg;
  }

  Map<String, dynamic> _gateJson(Map<String, dynamic> g) => {
    for (final e in g.entries)
      if (e.key != 'since_unix') e.key: e.value,
  };

  // ---- The run ----

  Map<String, dynamic> _newRun(String brick, String by) {
    final id = 'RUN-${(runs.length + 1).toString().padLeft(4, '0')}';
    final b = _bricks[brick]!;
    final now = _now();
    final run = <String, dynamic>{
      'run_state': 1,
      'id': id,
      'mode': 'single',
      'status': 'running',
      'snapshot': {
        'request': 'REQ-0001',
        'plan_rev': 2,
        'assign_rev': 3,
        'env_plan': 1,
        'env_lock': 'sha256:7e1f0c2a',
        'target': 'main',
        'base': fakeRunBase,
        'branch': 'nasaq/run-${id.substring(4)}',
      },
      'bricks': <Map<String, dynamic>>[
        {
          'brick': brick,
          'title': b['title'],
          'state': 'ready',
          'attempt': 0,
          'max_attempts': 3,
          'branch': 'nasaq/run-${id.substring(4)}-$brick',
          'base': fakeRunBase,
          'head': null,
          'merge': null,
          'builder': _builder(brick),
          'verifier': _verifier(brick),
          'gates': <Map<String, dynamic>>[
            for (final g in _gatesOf(b))
              {
                'gate': g,
                'status': 'pending',
                'source': _gateSource(b, g),
                'reason': _gateReason(b, g),
                'decisions': <Map<String, dynamic>>[],
              },
          ],
          'limits': _limits(brick),
          'used': _zeroUsed(),
          'outcome': null,
          'reason': null,
          'history': <Map<String, dynamic>>[
            {'state': 'ready', 'attempt': 0, 'unix': now, 'note': ''},
          ],
          'evidence': '.nasaq/evidence/$brick/',
        },
      ],
      'waiting': <Map<String, dynamic>>[],
      'cost_usd': 0.0,
      'cap_usd': 20,
      'unpriced': false,
      'warnings': ["2 uncommitted changes in your branch aren't in the run"],
      'by': by,
      'started_unix': now,
      'updated_unix': now,
      'finished_unix': null,
      'error': null,
    };
    runs.insert(0, run);
    return run;
  }

  String? _gateReason(Map<String, dynamic> b, String g) => _gateSource(b, g) == 'same_model'
      ? fakeSameModelReason
      : _gateSource(b, g) == 'risk'
      ? 'Risk ${b['risk']} needs a person'
      : null;

  Map<String, dynamic> _zeroUsed() => {
    'turns': 0,
    'input_tokens': 0,
    'output_tokens': 0,
    'builder_usd': 0.0,
    'verifier_usd': 0.0,
    'cost_usd': 0.0,
    'secs': 0,
  };

  void _pushRun(Map<String, dynamic> r, String change) {
    r['updated_unix'] = _now();
    r['costs'] = costsOf(r);
    r['wait'] = waitOf(r);
    emit({'type': 'run', 'change': change, 'run': r});
  }

  // ---- M11: the tier, notices and costs ----

  /// What a `run_notice` of [kind] says of the OS notification, by [notify].
  String notifyOs(String kind) {
    if (notify == 'off' || os == 'off') return 'off';
    if (os == 'unavailable') return 'unavailable';
    if (notify == 'on') return 'shown';
    return notify.split(',').map((k) => k.trim()).contains(kind) ? 'shown' : 'off';
  }

  /// A `run_notice` of [kind] for [brick] in run [run]; its `id` ends in [n] (the `live_seq` of
  /// the message that caused it in a waves run, else the time), and [source] is that message's
  /// type (by default the one that raises [kind]).
  Map<String, dynamic> notice(
    String run,
    String? brick,
    String kind,
    String title,
    String body, {
    int? n,
    String? source,
  }) {
    final os = notifyOs(kind);
    final id = '$run:$kind:${brick ?? '-'}:${n ?? _now()}';
    record('run.notice', {'id': id, 'run': run, 'brick': brick, 'kind': kind, 'os': os});
    return {
      'type': 'run_notice',
      'id': id,
      'source':
          source ??
          switch (kind) {
            'gate' || 'review' => 'brick_gate',
            'approval' => 'build_step',
            'budget' => 'run_budget',
            'blocked' => 'brick_state',
            'delivery' => 'delivery',
            _ => 'run',
          },
      'run': run,
      'brick': brick,
      'kind': kind,
      'title': 'NASAQ · $title',
      'body': body,
      'unix': _now(),
      'os': os,
    };
  }

  /// [notice] in a waves run, caused by the live message [n].
  Map<String, dynamic> noticeAt(int n, String run, String? brick, String kind, String title, String body) =>
      notice(run, brick, kind, title, body, n: n);

  /// What a run waits for (`wait`): a person, the next UTC day, or nothing.
  static String? waitOf(Map<String, dynamic> r) =>
      r['status'] != 'waiting' ? null : ((r['cycle'] as Map?)?['state'] == 'next_day' ? 'next_day' : 'person');

  /// Where attempt [attempt] of [brick] runs, by [tier].
  Map<String, dynamic> isolationOf(String brick, int attempt) {
    final secrets = brick == '1.1.2.1' ? ['SUPABASE_KEY', 'SUPABASE_URL'] : const <String>[];
    return switch (tier) {
      'container' => {
        'tier': 'container',
        'wanted': 'container',
        'engine': 'docker',
        'image': 'mcr.microsoft.com/devcontainers/rust:1',
        'workspace': '/workspace',
        'egress': {
          'wanted': 'allow',
          'applied': 'none',
          'allow': ['crates.io', 'static.crates.io'],
          'reason': "docker can't filter by host name: the network is off; set egress = \"open\" to allow it",
        },
        'secrets': secrets,
        'fallback': null,
        'attempt': attempt,
        'unix': _now(),
      },
      'fallback' => {
        'tier': 'host',
        'wanted': 'container',
        'engine': null,
        'image': null,
        'workspace': null,
        'egress': {
          'wanted': 'allow',
          'applied': 'open',
          'allow': const <String>[],
          'reason': "the host tier doesn't limit the network",
        },
        'secrets': const <String>[],
        'fallback': 'no container runtime answers (docker, podman)',
        'attempt': attempt,
        'unix': _now(),
      },
      _ => {
        'tier': 'host',
        'wanted': 'host',
        'engine': null,
        'image': null,
        'workspace': null,
        'egress': {
          'wanted': 'open',
          'applied': 'open',
          'allow': const <String>[],
          'reason': "the host tier doesn't limit the network",
        },
        'secrets': const <String>[],
        'fallback': null,
        'attempt': attempt,
        'unix': _now(),
      },
    };
  }

  /// Adds one call's prompt-cache use to [used]: [input] tokens, 80 % read from the cache.
  static void addCache(Map<String, dynamic> used, int input, {int calls = 1}) {
    if (input <= 0) return;
    final c =
        (used['cache'] as Map<String, dynamic>?) ??
        <String, dynamic>{'input_tokens': 0, 'read_tokens': 0, 'write_tokens': 0, 'calls': 0};
    c['input_tokens'] = (c['input_tokens'] as int) + input;
    c['read_tokens'] = (c['read_tokens'] as int) + (input * 4) ~/ 5;
    c['write_tokens'] = (c['write_tokens'] as int) + input ~/ 10;
    c['calls'] = (c['calls'] as int) + calls;
    used['cache'] = c;
  }

  /// The run's `costs`, as the engine recomputes them on every save.
  static Map<String, dynamic> costsOf(Map<String, dynamic> r) {
    var done = 0, input = 0, output = 0, cIn = 0, cRead = 0, cWrite = 0, calls = 0;
    var doneUsd = 0.0;
    var cached = false;
    for (final b in (r['bricks'] as List).cast<Map<String, dynamic>>()) {
      final used = b['used'] as Map<String, dynamic>;
      input += used['input_tokens'] as int;
      output += used['output_tokens'] as int;
      if (used['cache'] case final Map c) {
        cached = true;
        cIn += c['input_tokens'] as int;
        cRead += c['read_tokens'] as int;
        cWrite += c['write_tokens'] as int;
        calls += c['calls'] as int;
      }
      if (b['state'] == 'done' || (b['state'] == 'integrating' && b['verified'] == true)) {
        done++;
        doneUsd += (used['cost_usd'] as num).toDouble();
      }
    }
    final total = (r['cost_usd'] as num).toDouble();
    return {
      'done_bricks': done,
      'total_usd': _round(total),
      'done_usd': _round(doneUsd),
      'per_done_brick_usd': done == 0 ? null : _round(total / done),
      'input_tokens': input,
      'output_tokens': output,
      if (cached) 'cache': {'input_tokens': cIn, 'read_tokens': cRead, 'write_tokens': cWrite, 'calls': calls},
      if (cached && cIn > 0) 'cache_hit_ratio': double.parse((cRead / cIn).toStringAsFixed(4)),
      'unpriced': r['unpriced'] == true,
    };
  }

  /// A guard record for the evidence and its event.
  void _guard(Map<String, dynamic> r, String brick, Map<String, dynamic> step) {
    final b = _brickRun(r, brick);
    _step(r, brick, step);
    final list = _guards.putIfAbsent('${r['id']}/$brick', () => <Map<String, dynamic>>[]);
    list.add({
      'attempt': b['attempt'],
      'guard': step['guard'],
      'tool': step['tool'] ?? '',
      'subject': step['subject'] ?? '',
      'detail': step['detail'] ?? '',
    });
    record('brick.guard', {'run': r['id'], 'brick': brick, 'guard': step['guard'], 'tool': step['tool']});
  }

  void _move(Map<String, dynamic> r, String brick, String to, {String? reason}) {
    final b = _brickRun(r, brick);
    final from = '${b['state']}';
    final now = _now();
    b['state'] = to;
    if (to == 'rework' || to == 'blocked') b['reason'] = reason;
    if (to == 'dispatched' || to == 'done') b['reason'] = null;
    (b['history'] as List).add({'state': to, 'attempt': b['attempt'], 'unix': now, 'note': reason ?? ''});
    emit({
      'type': 'brick_state',
      'run': r['id'],
      'brick': brick,
      'from': from,
      'to': to,
      'attempt': b['attempt'],
      'reason': ?reason,
      'unix': now,
    });
    record('brick.$to', {'run': r['id'], 'brick': brick, 'attempt': b['attempt'], 'reason': reason});
  }

  void _finishRun(Map<String, dynamic> r, String status) {
    r['status'] = status;
    r['finished_unix'] = _now();
    record('run.finished', {'run': r['id'], 'status': status, 'cost_usd': r['cost_usd']});
    delivery.finished(r);
    // A single run's G4 opens before its `finished` message, which then carries the delivery.
    delivery.announce(r);
    _pushRun(r, 'finished');
    final id = r['id'] as String;
    if (status == 'done') {
      emit(notice(id, null, 'finished', '$id is done', 'Every brick is merged into ${r['snapshot']['branch']}.'));
      if (r['delivery'] is Map) {
        emit(
          notice(
            id,
            null,
            'delivery',
            '$id is ready to deliver',
            'Merge it into ${r['snapshot']['target']} or open a pull request.',
          ),
        );
      }
    } else {
      emit(notice(id, null, 'failed', '$id ended $status', 'The run ended $status: open it to see why.'));
    }
  }

  Future<void> _begin(Map<String, dynamic> r, String brick) async {
    record('run.started', {
      'run': r['id'],
      'bricks': [brick],
      'branch': r['snapshot']['branch'],
      'base': fakeRunBase,
    });
    _pushRun(r, 'started');
    final b = _brickRun(r, brick);
    final before = _gate(b, 'approve_before');
    if (before != null) {
      _openGate(r, brick, before);
      return;
    }
    await _attempt(r, brick, note: null);
  }

  void _openGate(Map<String, dynamic> r, String brick, Map<String, dynamic> g) {
    g['status'] = 'awaiting';
    g['since_unix'] = _now();
    g['opened_unix'] = _now();
    (r['waiting'] as List).add({'brick': brick, 'gate': g['gate']});
    r['status'] = 'waiting';
    record('gate.opened', {'gate': 'B', 'kind': g['gate'], 'run': r['id'], 'brick': brick});
    emit({'type': 'brick_gate', 'run': r['id'], 'brick': brick, 'gate': _gateJson(g)});
    _pushRun(r, 'waiting');
    final title = '${_brickRun(r, brick)['title']}';
    emit(
      g['gate'] == 'review'
          ? notice(
              r['id'] as String,
              brick,
              'review',
              '${r['id']} needs a review',
              '$brick $title waits for your review.',
            )
          : notice(
              r['id'] as String,
              brick,
              'gate',
              '${r['id']} waits at a gate',
              '$brick $title waits at ${g['gate']}.',
            ),
    );
  }

  Future<void> _pause() => Future<void>.delayed(stepDelay);

  /// Plays attempts of [brick] until it waits for a person, is merged, or is blocked.
  Future<void> _attempt(Map<String, dynamic> r, String brick, {String? note}) async {
    _running = true;
    _stop = false;
    r['status'] = 'running';
    r['finished_unix'] = null;
    _pushRun(r, 'updated');
    try {
      var reworkNote = note;
      while (true) {
        final next = await _onePass(r, brick, reworkNote);
        if (next == null) break;
        reworkNote = next;
        await _pause();
      }
    } finally {
      _running = false;
    }
  }

  void _step(Map<String, dynamic> r, String brick, Map<String, dynamic> step) {
    final b = _brickRun(r, brick);
    emit({'type': 'build_step', 'run': r['id'], 'brick': brick, 'attempt': b['attempt'], 'step': step});
  }

  void _budget(Map<String, dynamic> r, String brick, {double builder = 0, double verifier = 0, int turns = 0}) {
    final b = _brickRun(r, brick);
    final used = b['used'] as Map<String, dynamic>;
    used['turns'] = (used['turns'] as int) + turns;
    used['input_tokens'] = (used['input_tokens'] as int) + turns * 4200;
    used['output_tokens'] = (used['output_tokens'] as int) + turns * 280;
    addCache(used, turns * 4200, calls: turns);
    used['builder_usd'] = _round((used['builder_usd'] as num).toDouble() + builder);
    used['verifier_usd'] = _round((used['verifier_usd'] as num).toDouble() + verifier);
    used['cost_usd'] = _round((used['builder_usd'] as double) + (used['verifier_usd'] as double));
    used['secs'] = (used['secs'] as int) + turns * 7 + (verifier > 0 ? 4 : 0);
    r['cost_usd'] = _round((r['cost_usd'] as num).toDouble() + builder + verifier);
    final limits = b['limits'] as Map;
    emit({
      'type': 'budget',
      'run': r['id'],
      'brick': brick,
      'attempt': b['attempt'],
      'turns': used['turns'],
      'max_turns': limits['turns'],
      'brick_usd': used['cost_usd'],
      'brick_cap_usd': limits['cost_usd'],
      'run_usd': r['cost_usd'],
      'run_cap_usd': r['cap_usd'],
      'secs': used['secs'],
      'max_secs': (limits['minutes'] as int) * 60,
      'unpriced': false,
    });
  }

  static double _round(double v) => double.parse(v.toStringAsFixed(4));

  /// The files a brick's attempt changes.
  List<Map<String, dynamic>> _diffFiles(String brick, int attempt) => switch (brick) {
    '0.1.1.1' => [
      {'path': 'NASAQ.md', 'status': 'added', 'added': 64, 'removed': 0},
    ],
    '1.1.1.1' => [
      {'path': 'migrations/0007_caps.sql', 'status': 'added', 'added': 18, 'removed': 0},
      {'path': 'src/caps/table.rs', 'status': 'added', 'added': 52, 'removed': 0},
      {'path': 'tests/caps.rs', 'status': 'modified', 'added': attempt == 1 ? 2 : 24, 'removed': attempt == 1 ? 0 : 1},
    ],
    '1.2.1.1' => [
      {'path': 'src/warn/email.rs', 'status': 'added', 'added': 40, 'removed': 0},
      {'path': 'tests/warn.rs', 'status': 'added', 'added': 21, 'removed': 0},
    ],
    _ => [
      {'path': 'src/billing/sync.rs', 'status': 'added', 'added': 77, 'removed': 0},
      {'path': 'Cargo.toml', 'status': 'modified', 'added': 1, 'removed': 0},
    ],
  };

  Map<String, dynamic> _context(String brick) => {
    'files': ['src/lib.rs'],
    'sources': ['SRC1'],
    'chars': 9120,
    'cut': const <String>[],
  };

  /// One attempt; returns the note for the next one when it goes to rework and attempts are left,
  /// else null.
  Future<String?> _onePass(Map<String, dynamic> r, String brick, String? note) async {
    final b = _brickRun(r, brick);
    b['attempt'] = (b['attempt'] as int) + 1;
    final attempt = b['attempt'] as int;
    final started = _now();
    _move(r, brick, 'dispatched', reason: note);
    final iso = isolationOf(brick, attempt);
    b['isolation'] = iso;
    emit({'type': 'brick_isolation', 'run': r['id'], 'brick': brick, 'attempt': attempt, 'isolation': iso});
    record('brick.isolation', {
      'run': r['id'],
      'brick': brick,
      'attempt': attempt,
      'tier': iso['tier'],
      'wanted': iso['wanted'],
      'egress': (iso['egress'] as Map)['applied'],
      'fallback': iso['fallback'],
    });
    await _pause();
    _move(r, brick, 'building');
    final files = _diffFiles(brick, attempt);
    final mode = (b['builder'] as Map)['mode'];
    _step(r, brick, {
      'kind': 'text',
      'text': note == null
          ? 'I read the contract and ${files.first['path']}; the change goes in its own module.'
          : 'Picking up from the last checkpoint. The note says: $note',
    });
    await _pause();
    _budget(r, brick, builder: 0.004, turns: 2);
    if (mode == 'ask') {
      const id = 'a1';
      final c = Completer<String>();
      _approvals[id] = c;
      _step(r, brick, {
        'kind': 'approval',
        'id': id,
        'tool': 'shell_run',
        'subject': 'cargo add governor',
        'reason': 'runs a command',
      });
      emit(
        notice(
          r['id'] as String,
          brick,
          'approval',
          '$brick asks before a command',
          'shell_run cargo add governor waits for your answer.',
        ),
      );
      final decision = await c.future;
      _step(r, brick, {
        'kind': 'approval_decided',
        'id': id,
        'tool': 'shell_run',
        'subject': 'cargo add governor',
        'decision': decision,
      });
      _step(r, brick, {
        'kind': 'tool',
        'id': id,
        'tool': 'shell_run',
        'subject': 'cargo add governor',
        'phase': 'end',
        'ok': decision != 'deny',
        'output': decision == 'deny' ? 'Denied by you' : 'Adding governor v0.6 to dependencies',
      });
    }
    var n = 0;
    for (final f in files) {
      final id = 't${++n}';
      final tool = f['status'] == 'added' ? 'fs_write' : 'fs_edit';
      _step(r, brick, {'kind': 'tool', 'id': id, 'tool': tool, 'subject': f['path'], 'phase': 'start'});
      await _pause();
      _step(r, brick, {
        'kind': 'tool',
        'id': id,
        'tool': tool,
        'subject': f['path'],
        'phase': 'end',
        'ok': true,
        'output': '${tool == 'fs_write' ? 'Created' : 'Edited'} ${f['path']} (+${f['added']} −${f['removed']})',
      });
      _budget(r, brick, builder: 0.003, turns: 1);
      if (_stop) return _stopped(r, brick);
    }
    if (brick == '1.1.1.1' && attempt == 1) {
      _guard(r, brick, {
        'kind': 'guard',
        'guard': 'denied',
        'tool': 'shell_run',
        'subject': 'rm -rf ../shared',
        'detail': 'it deletes `../shared`, outside the workspace',
      });
    }
    if (brick == '1.1.1.1' && attempt == 2) {
      _step(r, brick, {
        'kind': 'compacted',
        'detail': 'cut 12 earlier parts (48210 characters): about 81000 → 40000 tokens',
      });
    }
    if (brick == '1.2.1.1' && attempt == 2) {
      _guard(r, brick, {
        'kind': 'guard',
        'guard': 'redacted',
        'tool': 'fs_read',
        'subject': 'config/mail.toml',
        'detail': 'a key-shaped value was hidden from the model',
      });
    }
    if (brick == '1.1.1.1' && attempt == 1) {
      _step(r, brick, {
        'kind': 'refused',
        'tool': 'fs_write',
        'subject': 'src/billing/caps.rs',
        'reason': "outside the brick's touch set",
      });
    }
    final sha = _nextSha();
    b['head'] = sha;
    final message = 'nasaq($brick): ${(b['title'] as String).toLowerCase()}';
    _step(r, brick, {
      'kind': 'commit',
      'sha': sha,
      'message': message,
      'files': [for (final f in files) f['path']],
    });
    final report = {
      'summary': 'Did ${(b['title'] as String).toLowerCase()} as the contract asks',
      'changes': [
        for (final f in files) {'path': f['path'], 'why': 'part of ${b['title']}'},
      ],
      'acceptance': [
        {'item': 1, 'how': 'covered by ${files.last['path']}'},
      ],
      'checks_run': ['cargo test'],
      'risks': [if (brick == '1.1.1.1') 'the migration locks the keys table for a moment'],
      'follow_ups': const <String>[],
      'asas': const <String>[],
    };
    _step(r, brick, {'kind': 'report', 'report': report});
    _check(r, brick, 'self', {
      'id': 'acceptance:1',
      'kind': 'acceptance',
      'text': ((_bricks[brick]!['acceptance'] as List).first as Map)['text'],
      'command': ((_bricks[brick]!['acceptance'] as List).first as Map)['check'],
      'ok': true,
      'severity': 'error',
      'exit_code': 0,
      'timed_out': false,
      'ms': 2100,
      'output_tail': 'test result: ok. 3 passed',
      'findings': const [],
    });
    b['outcome'] = 'handed_over';
    final built = _now();
    _move(r, brick, 'verifying');
    await _pause();
    final checks = _layer1(brick, attempt);
    for (final c in checks) {
      _check(r, brick, 1, c);
      await _pause();
    }
    final failed = checks.where((c) => c['ok'] != true && c['severity'] == 'error').toList();
    final verified = _now();
    Map<String, dynamic> review;
    String next;
    if (failed.isNotEmpty) {
      review = {
        'verdict': 'rework',
        'acceptance': const [],
        'risks': const [],
        'missing_tests': const [],
        'false_fix': {'suspected': false, 'why': ''},
        'reasons': const [],
        'model': (b['verifier'] as Map)['model'],
        'same_model': (b['verifier'] as Map)['same_model'],
        'cost_usd': 0.0,
        'skipped': 'layer 1 failed',
      };
      final blocks = failed.any((c) => {'touch_set', 'forbidden_paths', 'secret_scan'}.contains(c['kind']));
      next = blocks || attempt >= (b['max_attempts'] as int) ? 'blocked' : 'rework';
    } else {
      _budget(r, brick, verifier: 0.011);
      review = _review(b, files);
      next = _gate(b, 'review') != null ? 'in_review' : 'done';
    }
    final reason = failed.isEmpty
        ? null
        : failed
              .map(
                (c) =>
                    '${c['id']}: ${(c['findings'] as List).isEmpty ? c['text'] : ((c['findings'] as List).first as Map)['message']}',
              )
              .join('; ');
    emit({
      'type': 'verdict',
      'run': r['id'],
      'brick': brick,
      'attempt': attempt,
      'ok': failed.isEmpty && review['verdict'] == 'pass',
      'review': review,
      'next': next,
    });
    record('brick.verdict', {
      'run': r['id'],
      'brick': brick,
      'verdict': review['verdict'],
      'model': review['model'],
      'same_model': review['same_model'],
      'cost_usd': review['cost_usd'],
    });
    _writePack(
      r,
      brick,
      attempt,
      files,
      checks,
      review,
      report,
      started,
      built,
      verified,
      failed.isEmpty ? 'passed' : (next == 'blocked' ? 'blocked' : 'failed'),
      reason,
    );
    switch (next) {
      case 'in_review':
        _move(r, brick, 'in_review');
        _openGate(r, brick, _gate(b, 'review')!);
        return null;
      case 'done':
        await _merge(r, brick, inLoop: true);
        return null;
      case 'blocked':
        _move(r, brick, 'blocked', reason: reason);
        emit(notice(r['id'] as String, brick, 'blocked', '$brick is blocked', reason ?? 'Its attempts are used up.'));
        _finishRun(r, 'blocked');
        return null;
      default:
        _move(r, brick, 'rework', reason: reason);
        return reason;
    }
  }

  String? _stopped(Map<String, dynamic> r, String brick) {
    _brickRun(r, brick)['outcome'] = 'stopped';
    _move(r, brick, 'blocked', reason: 'stopped by you');
    record('run.stopped', {'run': r['id']});
    r['status'] = 'stopped';
    r['finished_unix'] = _now();
    _pushRun(r, 'stopped');
    return null;
  }

  void _check(Map<String, dynamic> r, String brick, Object layer, Map<String, dynamic> check) {
    final b = _brickRun(r, brick);
    emit({
      'type': 'check_result',
      'run': r['id'],
      'brick': brick,
      'attempt': b['attempt'],
      'layer': layer,
      'check': check,
    });
    if (layer == 1) record('brick.check', {'run': r['id'], 'brick': brick, 'id': check['id'], 'ok': check['ok']});
  }

  Map<String, dynamic> _result(
    String id,
    String text, {
    String? command,
    bool ok = true,
    String severity = 'error',
    int? exit,
    int ms = 0,
    String tail = '',
    List<Map<String, dynamic>> findings = const [],
  }) => {
    'id': id,
    'kind': id.contains(':') ? id.substring(0, id.indexOf(':')) : id,
    'text': text,
    'command': command,
    'ok': ok,
    'severity': severity,
    'exit_code': command == null ? null : (exit ?? (ok ? 0 : 1)),
    'timed_out': false,
    'ms': ms,
    'output_tail': tail,
    'findings': findings,
  };

  /// Verification layer 1 of [brick]'s [attempt], with the failures each brick's story has.
  List<Map<String, dynamic>> _layer1(String brick, int attempt) {
    final acc = ((_bricks[brick]!['acceptance'] as List).first as Map);
    final accFails = brick == '1.2.1.1' && attempt == 1;
    final secret = brick == '1.2.1.1' && attempt == 2;
    final falseFix = brick == '1.1.1.1' && attempt == 1;
    final changed = _diffFiles(brick, attempt).fold<int>(0, (a, f) => a + (f['added'] as int) + (f['removed'] as int));
    return [
      _result(
        'acceptance:1',
        '${acc['text']}',
        command: '${acc['check'] ?? 'cargo test'}',
        ok: !accFails,
        ms: 4120,
        tail: accFails
            ? 'thread \'warn::at_80\' panicked: no email was sent\ntest result: FAILED. 1 passed; 1 failed'
            : 'test result: ok. 4 passed; 0 failed',
      ),
      _result(
        'project:1',
        'The project\'s tests',
        command: 'cargo test --workspace',
        ms: 18400,
        tail: 'test result: ok. 212 passed; 0 failed',
      ),
      _result('touch_set', 'Every changed path is in the brick\'s touch set', ms: 12),
      _result('forbidden_paths', 'Nothing under .git/, .nasaq/ or key files changed', ms: 8),
      _result(
        'secret_scan',
        'No added line looks like a secret',
        ok: !secret,
        ms: 31,
        findings: secret
            ? [
                {
                  'path': 'src/warn/email.rs',
                  'line': 12,
                  'rule': 'api_key',
                  'message': 'a long literal assigned to `api_key` (hidden)',
                },
              ]
            : const [],
      ),
      _result(
        'false_fix',
        'The diff doesn\'t weaken the tests',
        ok: !falseFix,
        ms: 20,
        findings: falseFix
            ? [
                {
                  'path': 'tests/caps.rs',
                  'line': 31,
                  'rule': 'skip_marker',
                  'message': '#[ignore] added to caps_stop_at_limit',
                },
              ]
            : const [],
      ),
      _result('diff_size', '$changed changed lines', ok: changed <= 400, severity: 'warning', ms: 3),
    ];
  }

  Map<String, dynamic> _review(Map<String, dynamic> b, List<Map<String, dynamic>> files) {
    final v = b['verifier'] as Map;
    return {
      'verdict': 'pass',
      'acceptance': [
        {'item': 1, 'verdict': 'met', 'evidence': '${files.last['path']}:14 checks it'},
      ],
      'risks': const <String>[],
      'missing_tests': [if (b['brick'] == '1.1.1.1') 'a test for a cap of 0'],
      'false_fix': {'suspected': false, 'why': ''},
      'reasons': ['Every item is met and tested'],
      'model': v['model'],
      'same_model': v['same_model'],
      'cost_usd': 0.011,
      'skipped': null,
    };
  }

  void _writePack(
    Map<String, dynamic> r,
    String brick,
    int attempt,
    List<Map<String, dynamic>> files,
    List<Map<String, dynamic>> checks,
    Map<String, dynamic> review,
    Map<String, dynamic> report,
    int started,
    int built,
    int verified,
    String outcome,
    String? reason,
  ) {
    final b = _brickRun(r, brick);
    final used = b['used'] as Map;
    final old = packs[brick];
    final attempts = [
      ...?(old?['attempts'] as List?),
      {'attempt': attempt, 'outcome': outcome, 'reason': reason, 'unix': verified},
    ];
    packs[brick] = {
      'evidence': 1,
      'brick': brick,
      'run': r['id'],
      'attempt': attempt,
      'outcome': outcome,
      'commits': {
        'base': fakeRunBase,
        'head': b['head'],
        'list': [
          {'sha': b['head'], 'message': 'nasaq($brick): ${(b['title'] as String).toLowerCase()}', 'unix': built},
        ],
      },
      'diff': {
        'files': files,
        'added': files.fold<int>(0, (a, f) => a + (f['added'] as int)),
        'removed': files.fold<int>(0, (a, f) => a + (f['removed'] as int)),
        'patch': 'diff.patch',
        'truncated': false,
      },
      'checks': checks,
      'review': review,
      'report': report,
      'context': _context(brick),
      'models': {
        'builder': (b['builder'] as Map)['model'],
        'verifier': (b['verifier'] as Map)['model'],
        'same_model': (b['verifier'] as Map)['same_model'],
      },
      'cost': {
        'builder_usd': used['builder_usd'],
        'verifier_usd': used['verifier_usd'],
        'total_usd': used['cost_usd'],
        'input_tokens': used['input_tokens'],
        'output_tokens': used['output_tokens'],
        'unpriced': false,
        'cache': ?used['cache'],
      },
      'timings': {
        'build_secs': (built - started).clamp(1, 1 << 30),
        'verify_secs': (verified - built).clamp(1, 1 << 30),
        'review_secs': review['skipped'] == null ? 4 : 0,
        'started_unix': started,
        'finished_unix': verified,
      },
      'attempts': attempts,
      'created_unix': verified,
      'guard': [...?_guards['${r['id']}/$brick']],
      'isolation': ?b['isolation'],
    };
    patches[brick] = [
      for (final f in files)
        'diff --git a/${f['path']} b/${f['path']}\n'
            '${f['status'] == 'added' ? '--- /dev/null' : '--- a/${f['path']}'}\n'
            '+++ b/${f['path']}\n'
            '@@ -0,0 +1,${f['added']} @@\n'
            '+// ${b['title']}\n',
    ].join();
  }

  /// Merges [brick] into the run branch → `done`, and the run ends.
  Future<void> _merge(Map<String, dynamic> r, String brick, {bool inLoop = false}) async {
    if (!inLoop) await _pause();
    final b = _brickRun(r, brick);
    b['merge'] = _nextSha();
    record('brick.merged', {'run': r['id'], 'brick': brick, 'merge': b['merge'], 'branch': r['snapshot']['branch']});
    // M10: a person approves the outcome after the merge, before the run can be delivered.
    final after = _gate(b, 'approve_after');
    if (after != null && after['status'] != 'approved') {
      _move(r, brick, 'in_review');
      _openGate(r, brick, after);
      return;
    }
    _move(r, brick, 'done');
    _finishRun(r, 'done');
  }
}
