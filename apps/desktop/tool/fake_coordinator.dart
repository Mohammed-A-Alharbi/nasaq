// The coordinator side of the fake engine (execution.md §3.1, M9): a waves run of the whole fake
// plan, played by Al-Munassiq as `nasaq serve --stdio` would play it (engine-protocol.md § "Waves
// and the coordinator"). Every live message carries `live_seq` and is kept, so `attach_run` with
// `after` replays what a detached window missed. The story, in four waves on two lanes:
//
// - W1 (parallel): 0.1.1.1 and 0.1.1.2 build side by side. 0.1.1.2 merges first; 0.1.1.1 then
//   conflicts in `src/shared.rs`, the coordinator model picks *rebase and resolve*, and its second
//   attempt rebases onto the run branch and merges.
// - W2 (serial): 1.1.1.1's first model is gone (HTTP 404), so it falls back to the next model in
//   its assignment and merges. The budget reaches 80 % of its $2.00 cap: no new brick starts until
//   you resume (`run_resume`) or decide (`decide_run_budget`).
// - W3 (parallel): 1.1.1.2 and 1.1.2.1 start; the engine is killed and another takes the run over
//   (`run_recovered`: both attempts start again from their checkpoints, 1.1.1.1's merge is
//   confirmed in Git). 1.1.1.2 fails verification three times (the coordinator escalates it once),
//   is blocked and sent back to the planner as proposal P-0004. 1.1.2.1 (high risk) waits for your
//   review; approving it merges it.
// - W4 (serial): 1.2.1.1 depends on 1.1.1.2, so it can't start: the run ends `blocked`.
//
// Only 1.1.2.1 has a B-gate here, so the run waits for you once. With a lower
// [FakeExecution.wavesCap] the run also reaches 100 % and waits for `decide_run_budget`.
//
// M11: the run has a `cycle` (day 1). With [FakeExecution.reviewDay] 1.1.2.1's review doesn't fit
// what is left of today, so it is held; once 1.1.1.2 is sent back nothing can start and the run
// waits for the next UTC day (`next_day`, a `review_day` notice). [FakeCoordinator.turnDay] (or
// [FakeCoordinator.dayAfter]) starts the next day as the engine service would: `new_day`, day 2,
// and 1.1.2.1 is built. Each attempt sends `brick_isolation`; notices go in the live log.

part of 'fake_execution.dart';

/// The waves of the fake plan, in order.
const _fakeWaves = [
  {
    'id': 'W1',
    'kind': 'parallel',
    'bricks': ['0.1.1.1', '0.1.1.2'],
  },
  {
    'id': 'W2',
    'kind': 'serial',
    'bricks': ['1.1.1.1'],
  },
  {
    'id': 'W3',
    'kind': 'parallel',
    'bricks': ['1.1.1.2', '1.1.2.1'],
  },
  {
    'id': 'W4',
    'kind': 'serial',
    'bricks': ['1.2.1.1'],
  },
];

/// The model the fake 1.1.1.1 starts on, which its provider no longer has.
const fakeGoneModel = 'openrouter:qwen/qwen-3-coder';

/// The coordinator's model in the fake.
const fakeCoordinatorModel = 'anthropic:claude-sonnet-5-5';

/// A waves run of the fake plan.
class FakeCoordinator {
  FakeCoordinator(this._ex);
  final FakeExecution _ex;

  /// The waves run being played, its live log and journal.
  Map<String, dynamic>? run;
  final live = <Map<String, dynamic>>[];
  final journal = <Map<String, dynamic>>[];

  /// Whether a front end is attached (detached: live messages are only logged).
  bool attached = false;

  int _seq = 0, _pid = 5012, _attempts = 0;
  Completer<void>? _resume, _dayTurn;

  /// How long a run waits for the next day before it starts on its own (null: until [turnDay]).
  Duration? dayAfter;

  /// The next UTC day starts now, as the engine service's minute check finds it in the real engine.
  void turnDay() {
    final c = _dayTurn;
    _dayTurn = null;
    c?.complete();
  }

  final _gates = <String, Completer<String>>{};
  bool _stop = false;

  static bool _finished(Map<String, dynamic> r) => const {'done', 'blocked', 'stopped', 'failed'}.contains(r['status']);

  /// The reply to a waves command, or null when [cmd] isn't one (or isn't for the waves run).
  Map<String, dynamic>? answer(String cmd, Map<String, Object?> f, Object? req) {
    switch (cmd) {
      case 'run_start':
        final list = f['bricks'];
        if (f['plan'] != true && !(list is List && list.length > 1)) return null;
        _ex.last[cmd] = f;
        return _start(f, req);
      case 'run_pause':
        _ex.last[cmd] = f;
        final r = _target(f, req);
        if (r is! Map<String, dynamic>) return r as Map<String, dynamic>?;
        if (r['status'] != 'running' && r['status'] != 'waiting') {
          return _error(req, '${r['id']} is ${r['status']}: only a running run can be paused', 'conflict');
        }
        _pauseRun(r, {
          'reason': 'person',
          'by': '${f['by'] ?? 'user:local'}',
          'note': '${f['note'] ?? 'Paused by you'}',
          'options': ['resume', 'stop'],
          'unix': _now(),
        });
        return {'type': 'ok', 'req': req, 'run': r['id']};
      case 'run_resume':
        _ex.last[cmd] = f;
        final r = _target(f, req);
        if (r is! Map<String, dynamic>) return r as Map<String, dynamic>?;
        final pause = r['pause'] as Map?;
        if (r['status'] == 'stopped') return _error(req, 'The fake engine doesn\'t reopen a stopped run');
        if (r['status'] != 'paused') return _error(req, '${r['id']} is ${r['status']}, not paused', 'conflict');
        if (pause?['reason'] == 'budget_100') {
          return _error(req, 'The cap is spent: raise it, continue only cheap bricks or stop', 'conflict');
        }
        if (pause?['reason'] == 'budget_80') (r['budget'] as Map)['acknowledged'] = true;
        if ((r['budget'] as Map)['state'] == 'paused') (r['budget'] as Map)['state'] = 'ok';
        final reply = {'type': 'ok', 'req': req, 'run': r['id'], 'host': _host(r)};
        scheduleMicrotask(() => _continue(r, 'resumed'));
        return reply;
      case 'decide_run_budget':
        _ex.last[cmd] = f;
        final r = _target(f, req);
        if (r is! Map<String, dynamic>) return r as Map<String, dynamic>?;
        final by = '${f['by'] ?? 'user:local'}';
        if (!by.startsWith('user:')) return _error(req, 'only a person decides the budget', 'not_allowed');
        final pause = r['pause'] as Map?;
        if (pause == null || !'${pause['reason']}'.startsWith('budget_')) {
          return _error(req, '${r['id']} isn\'t paused at a budget threshold', 'conflict');
        }
        return _decideBudget(r, '${f['option']}', f['cap_usd'], by, req);
      case 'run_stop':
        final r = _target(f, req, quiet: true);
        if (r is! Map<String, dynamic>) return null;
        final running = r['status'] == 'running' || r['status'] == 'waiting' || r['status'] == 'paused';
        if (running) {
          _stop = true;
          scheduleMicrotask(() => _stopRun(r));
        }
        return {'type': 'ok', 'req': req, 'stopping': running};
      case 'attach_run':
        _ex.last[cmd] = f;
        final r = _target(f, req);
        if (r is! Map<String, dynamic>) return r as Map<String, dynamic>?;
        final after = f['after'] is num ? (f['after'] as num).toInt() : null;
        final replay = after == null
            ? const <Map<String, dynamic>>[]
            : live.where((m) => (m['live_seq'] as int) > after).toList();
        attached = true;
        final reply = {
          'type': 'run_attached',
          'req': req,
          'run': r,
          'host': _host(r),
          'live_seq': _seq,
          'replayed': replay.length,
        };
        scheduleMicrotask(() {
          for (final m in replay) {
            _ex.emit(m);
          }
        });
        return reply;
      case 'detach_run':
        _ex.last[cmd] = f;
        if (run == null) return null;
        attached = false;
        return {'type': 'ok', 'req': req};
      case 'get_run_journal':
        final r = _target(f, req);
        if (r is! Map<String, dynamic>) return r as Map<String, dynamic>?;
        final after = f['after'] is num ? (f['after'] as num).toInt() : 0;
        final limit = f['limit'] is num ? (f['limit'] as num).toInt() : 200;
        return {
          'type': 'run_journal',
          'req': req,
          'run': r['id'],
          'items': journal.skip(after).take(limit).toList(),
          'total': journal.length,
        };
      case 'get_run_graph':
        final r = _target(f, req);
        if (r is! Map<String, dynamic>) return r as Map<String, dynamic>?;
        return _graph(r, req);
      case 'decide_brick_gate' || 'send_back_brick' || 'retry_brick' || 'skip_brick' || 'approve_build_step':
        final brick = '${f['brick']}';
        final r = run;
        if (r == null || !(r['bricks'] as List).any((b) => (b as Map)['brick'] == brick)) return null;
        if (f['run'] != null && f['run'] != r['id']) return null;
        _ex.last[cmd] = f;
        return _queue(cmd, r, brick, f, req);
      default:
        return null;
    }
  }

  /// The run [f] names (the waves run by default), or the error to reply with.
  Object? _target(Map<String, Object?> f, Object? req, {bool quiet = false}) {
    final r = run;
    if (r == null || (f['run'] != null && f['run'] != r['id'])) {
      return quiet ? null : _error(req, 'no waves run ${f['run'] ?? ''}'.trim());
    }
    return r;
  }

  // ---- Starting ----

  Map<String, dynamic> _brickPlan(String code) => _ex._bricks[code]!;

  List<String> _codes() => [for (final w in _fakeWaves) ...(w['bricks'] as List).cast<String>()];

  Map<String, dynamic> _builder(String code) => {
    ..._ex._builder(code),
    if (code == '1.1.1.1') 'model': fakeGoneModel,
    'autonomy': 3,
    'mode': 'auto',
  };

  double _estimate(String code) => code.startsWith('0.') ? 0.1 : 0.3;

  Map<String, dynamic> _start(Map<String, Object?> f, Object? req) {
    final by = '${f['by'] ?? 'user:local'}';
    final parallel = f['max_parallel'] is num ? (f['max_parallel'] as num).toInt().clamp(1, 16) : 2;
    final open = run != null && !_finished(run!);
    final number = (_ex.runs.length + 1).toString().padLeft(4, '0');
    final cap = _ex.wavesCap;
    if (f['dry_run'] == true) {
      return {
        'type': 'run_preflight',
        'req': req,
        'ok': !open,
        'mode': 'waves',
        'brick': null,
        'problems': [if (open) '${run!['id']} is still running: one waves run at a time'],
        'warnings': ["2 uncommitted changes in your branch aren't in the run"],
        'run_branch': 'nasaq/run-$number',
        'max_parallel': parallel,
        'waves': [
          for (final w in _fakeWaves) {...w},
        ],
        'bricks': [
          for (final w in _fakeWaves)
            for (final code in (w['bricks'] as List).cast<String>())
              {
                'brick': code,
                'title': _brickPlan(code)['title'],
                'wave': w['id'],
                'ok': true,
                'problems': const <String>[],
                'builder': _builder(code),
                'verifier': _ex._verifier(code),
                'gates': [
                  if (code == '1.1.2.1')
                    {'gate': 'review', 'status': 'pending', 'source': 'risk', 'reason': null, 'decisions': const []},
                ],
                'limits': _ex._limits(code),
                'estimate_usd': _estimate(code),
              },
        ],
        'excluded': const <Map<String, dynamic>>[],
        'coordinator': {
          'route': 'balanced',
          'model': fakeCoordinatorModel,
          'reason': 'Asked only for judgement calls: conflicts, escalation and send-backs',
        },
        'budget': {
          'cap_usd': cap,
          'estimated_usd': _codes().fold<double>(0, (a, c) => a + _estimate(c)),
          'pause_at_usd': FakeExecution._round(cap * 0.8),
          'stop_at_usd': cap,
        },
        'review': {'minutes_per_day': 90},
      };
    }
    if (!by.startsWith('user:')) return _error(req, 'only a person starts a run here', 'not_allowed');
    if (open) return _error(req, '${run!['id']} is still running: one waves run at a time', 'busy');
    final r = _newRun('RUN-$number', by, parallel, cap);
    _ex.runs.insert(0, r);
    run = r;
    live.clear();
    journal.clear();
    _seq = 0;
    _attempts = 0;
    _stop = false;
    attached = true;
    _journal('run', 'start', key: 'run:${r['id']}', detail: {'bricks': _codes().length});
    _journal('host', 'start', detail: {'kind': 'engine', 'pid': _pid});
    _ex.record('run.started', {
      'run': r['id'],
      'bricks': _codes(),
      'branch': r['snapshot']['branch'],
      'base': fakeRunBase,
    });
    // The reply goes first, then `run_attached`, then the live messages.
    Future<void>(() async {
      _ex.emit({'type': 'run_attached', 'req': req, 'run': r, 'host': _host(r), 'live_seq': _seq, 'replayed': 0});
      await _play(r);
    });
    return {'type': 'ok', 'req': req, 'run': r['id'], 'mode': 'waves', 'host': _host(r)};
  }

  Map<String, dynamic> _host(Map<String, dynamic> r) => {...(r['host'] as Map).cast<String, dynamic>()};

  Map<String, dynamic> _newRun(String id, String by, int parallel, double cap) {
    final now = _now();
    final branch = 'nasaq/run-${id.substring(4)}';
    return {
      'run_state': 1,
      'id': id,
      'mode': 'waves',
      'status': 'running',
      'snapshot': {
        'request': 'REQ-0001',
        'plan_rev': 2,
        'assign_rev': 3,
        'env_plan': 1,
        'env_lock': 'sha256:7e1f0c2a',
        'target': 'main',
        'base': fakeRunBase,
        'branch': branch,
      },
      'bricks': <Map<String, dynamic>>[
        for (final w in _fakeWaves)
          for (final code in (w['bricks'] as List).cast<String>())
            {
              'brick': code,
              'title': _brickPlan(code)['title'],
              'state': 'ready',
              'attempt': 0,
              'max_attempts': 3,
              'branch': '$branch-$code',
              'base': fakeRunBase,
              'head': null,
              'merge': null,
              'builder': _builder(code),
              'verifier': _ex._verifier(code),
              'gates': <Map<String, dynamic>>[
                if (code == '1.1.2.1')
                  {
                    'gate': 'review',
                    'status': 'pending',
                    'source': 'risk',
                    'reason': 'Risk high needs a person',
                    'decisions': <Map<String, dynamic>>[],
                  },
              ],
              'limits': _ex._limits(code),
              'used': _ex._zeroUsed(),
              'outcome': null,
              'reason': null,
              'history': <Map<String, dynamic>>[
                {'state': 'ready', 'attempt': 0, 'unix': now, 'note': ''},
              ],
              'evidence': '.nasaq/evidence/$code/',
              'wave': w['id'],
              'lane': null,
              'kind': 'plan',
              'integrates': null,
              'integration': null,
              'rebase': null,
              'models_tried': [_builder(code)['model']],
              'failures': <Map<String, dynamic>>[],
              'escalated': null,
              'sent_back': null,
              'verified': false,
              'commits': <Map<String, dynamic>>[],
            },
      ],
      'waiting': <Map<String, dynamic>>[],
      'cost_usd': 0.0,
      'cap_usd': cap,
      'unpriced': false,
      'warnings': ["2 uncommitted changes in your branch aren't in the run"],
      'by': by,
      'started_unix': now,
      'updated_unix': now,
      'finished_unix': null,
      'error': null,
      'pause': null,
      'max_parallel': parallel,
      'waves': [
        for (final w in _fakeWaves) {...w, 'status': 'pending'},
      ],
      'lanes': [
        for (var i = 1; i <= parallel; i++) <String, dynamic>{'lane': i, 'brick': null, 'since_unix': null},
      ],
      'budget': {
        'cap_usd': cap,
        'spent_usd': 0.0,
        'live_usd': 0.0,
        'ratio': 0.0,
        'pause_at': 0.8,
        'stop_at': 1.0,
        'state': 'ok',
        'acknowledged': false,
        'cheap_only': false,
        'raised': <Map<String, dynamic>>[],
      },
      'review': {'minutes_per_day': 90, 'reviewed_today_min': 10, 'waiting_min': 0, 'held': <String>[]},
      'coordinator': {'route': 'balanced', 'model': fakeCoordinatorModel, 'calls': 0, 'cost_usd': 0.0},
      'host': {'kind': 'engine', 'pid': _pid, 'since_unix': now, 'alive': true},
      'integration': {'merging': null, 'queue': <String>[], 'merged': 0, 'conflicts': 0},
      'excluded': const <Map<String, dynamic>>[],
      'send_backs': <Map<String, dynamic>>[],
      'journal': {'records': 0, 'recoveries': 0},
      'cycle': {
        'state': 'active',
        'day': _utcDay(now),
        'days': 1,
        'resume_unix': null,
        'held': <String>[],
        'since_unix': now,
      },
    };
  }

  static String _utcDay(int unix) {
    final d = DateTime.fromMillisecondsSinceEpoch(unix * 1000, isUtc: true);
    String two(int v) => v.toString().padLeft(2, '0');
    return '${d.year}-${two(d.month)}-${two(d.day)}';
  }

  /// [code] is held: its review wouldn't fit what is left of today's review minutes.
  void _holdForDay(Map<String, dynamic> r, String code) {
    final review = r['review'] as Map<String, dynamic>;
    review['held'] = [...(review['held'] as List).cast<String>(), code];
    _push(r, 'updated');
  }

  /// Nothing can start and the held bricks wait only for review time: the run waits for the next
  /// UTC day, then turns it and goes on. False once it was stopped meanwhile.
  Future<bool> _nextDay(Map<String, dynamic> r) async {
    final review = r['review'] as Map<String, dynamic>;
    final cycle = r['cycle'] as Map<String, dynamic>;
    final held = [...(review['held'] as List).cast<String>()];
    final now = DateTime.now().toUtc();
    final resume = DateTime.utc(now.year, now.month, now.day + 1).millisecondsSinceEpoch ~/ 1000;
    cycle
      ..['state'] = 'next_day'
      ..['resume_unix'] = resume
      ..['held'] = held
      ..['since_unix'] = _now();
    r['status'] = 'waiting';
    _journal('cycle', 'end', detail: {'state': 'next_day', 'day': cycle['day'], 'resume_unix': resume, 'ok': true});
    _ex.record('run.next_day', {'run': r['id'], 'resume_unix': resume, 'held': held});
    _push(r, 'next_day');
    final n = held.length;
    _live(
      _ex.noticeAt(
        _seq,
        r['id'] as String,
        null,
        'review_day',
        '${r['id']} goes on tomorrow',
        "Today's ${review['minutes_per_day']} review minutes are used: $n ${n == 1 ? 'brick waits' : 'bricks wait'} for ${_utcDay(resume)} 00:00 UTC.",
      ),
    );
    final c = _dayTurn = Completer<void>();
    if (dayAfter != null) Future<void>.delayed(dayAfter!, turnDay);
    await c.future;
    if (_stop) return false;
    cycle
      ..['state'] = 'active'
      ..['day'] = _utcDay(resume)
      ..['days'] = (cycle['days'] as int) + 1
      ..['resume_unix'] = null
      ..['held'] = <String>[]
      ..['since_unix'] = _now();
    review
      ..['held'] = <String>[]
      ..['reviewed_today_min'] = 0;
    r['status'] = 'running';
    _journal('cycle', 'end', detail: {'state': 'active', 'day': cycle['day'], 'ok': true});
    _ex.record('run.new_day', {'run': r['id'], 'day': cycle['day'], 'days': cycle['days']});
    _push(r, 'new_day');
    return true;
  }

  // ---- Live messages ----

  /// Sends [m] as the run's next live message (kept for a reattach; not sent while detached).
  void _live(Map<String, dynamic> m) {
    final msg = {...m, 'run': m['run'] ?? run!['id'], 'live_seq': ++_seq};
    if (msg['type'] == 'run') msg['run'] = run;
    live.add(msg);
    if (attached) _ex.emit(msg);
  }

  void _journal(String activity, String phase, {String? brick, String? key, Map<String, dynamic>? detail}) {
    journal.add({
      'n': journal.length + 1,
      'journal': 1,
      'unix': _now(),
      'activity': activity,
      'phase': phase,
      'brick': brick,
      'key': key,
      'detail': detail ?? const <String, dynamic>{},
    });
    final r = run;
    if (r != null) (r['journal'] as Map)['records'] = journal.length;
  }

  void _push(Map<String, dynamic> r, String change) {
    r['updated_unix'] = _now();
    r['costs'] = FakeExecution.costsOf(r);
    r['wait'] = FakeExecution.waitOf(r);
    _live({'type': 'run', 'change': change});
  }

  Map<String, dynamic> _b(Map<String, dynamic> r, String code) => _ex._brickRun(r, code);

  void _move(Map<String, dynamic> r, String code, String to, {String? reason}) {
    final b = _b(r, code);
    final from = '${b['state']}';
    final now = _now();
    b['state'] = to;
    if (to == 'rework' || to == 'blocked') b['reason'] = reason;
    if (to == 'dispatched' || to == 'done') b['reason'] = null;
    (b['history'] as List).add({'state': to, 'attempt': b['attempt'], 'unix': now, 'note': reason ?? ''});
    _journal('transition', 'end', brick: code, detail: {'from': from, 'to': to, 'ok': true});
    _live({
      'type': 'brick_state',
      'brick': code,
      'from': from,
      'to': to,
      'attempt': b['attempt'],
      'reason': ?reason,
      'unix': now,
    });
    _ex.record('brick.$to', {'run': r['id'], 'brick': code, 'attempt': b['attempt'], 'reason': reason});
  }

  void _wave(Map<String, dynamic> r, String id, String status) {
    final w = (r['waves'] as List).cast<Map<String, dynamic>>().firstWhere((w) => w['id'] == id);
    w['status'] = status;
    _live({'type': 'run_wave', 'wave': w});
  }

  void _lane(Map<String, dynamic> r, String code, {required bool take}) {
    final lanes = (r['lanes'] as List).cast<Map<String, dynamic>>();
    final b = _b(r, code);
    if (take) {
      final free = lanes.firstWhere((l) => l['brick'] == null);
      free['brick'] = code;
      free['since_unix'] = _now();
      b['lane'] = free['lane'];
    } else {
      for (final l in lanes.where((l) => l['brick'] == code)) {
        l['brick'] = null;
        l['since_unix'] = null;
      }
      b['lane'] = null;
    }
    _live({'type': 'run_lanes', 'max_parallel': r['max_parallel'], 'lanes': lanes});
  }

  Map<String, dynamic> get _budget => run!['budget'] as Map<String, dynamic>;

  /// What attempt [n] of the run costs: the first four are dear, the rest cheap.
  double _cost(int n) => n <= 4 ? 0.40 : 0.05;

  /// Meters one attempt of [code] against the brick's limits and the run's cap.
  void _spend(Map<String, dynamic> r, String code, double usd) {
    final b = _b(r, code);
    final used = b['used'] as Map<String, dynamic>;
    final builder = FakeExecution._round(usd * 0.9), verifier = FakeExecution._round(usd * 0.1);
    used['turns'] = (used['turns'] as int) + 6;
    used['input_tokens'] = (used['input_tokens'] as int) + 25200;
    used['output_tokens'] = (used['output_tokens'] as int) + 1680;
    FakeExecution.addCache(used, 25200, calls: 6);
    used['builder_usd'] = FakeExecution._round((used['builder_usd'] as num).toDouble() + builder);
    used['verifier_usd'] = FakeExecution._round((used['verifier_usd'] as num).toDouble() + verifier);
    used['cost_usd'] = FakeExecution._round((used['builder_usd'] as double) + (used['verifier_usd'] as double));
    used['secs'] = (used['secs'] as int) + 48;
    r['cost_usd'] = FakeExecution._round((r['cost_usd'] as num).toDouble() + usd);
    final budget = _budget;
    budget['spent_usd'] = r['cost_usd'];
    budget['ratio'] = FakeExecution._round((r['cost_usd'] as double) / (budget['cap_usd'] as num).toDouble());
    _journal('budget', 'end', brick: code, detail: {'usd': usd, 'spent_usd': r['cost_usd'], 'ok': true});
    final limits = b['limits'] as Map;
    _live({
      'type': 'budget',
      'brick': code,
      'attempt': b['attempt'],
      'turns': used['turns'],
      'max_turns': limits['turns'],
      'brick_usd': used['cost_usd'],
      'brick_cap_usd': limits['cost_usd'],
      'run_usd': r['cost_usd'],
      'run_cap_usd': budget['cap_usd'],
      'secs': used['secs'],
      'max_secs': (limits['minutes'] as int) * 60,
      'unpriced': false,
    });
  }

  // ---- The story ----

  Future<void> _pause() => _ex._pause();

  /// Plays the run from the start.
  Future<void> _play(Map<String, dynamic> r) async {
    _push(r, 'started');
    // W1: two bricks side by side.
    _wave(r, 'W1', 'active');
    await Future.wait([
      _pulse(r, '0.1.1.1', conflictOnce: true),
      () async {
        await _pause();
        await _pulse(r, '0.1.1.2');
      }(),
    ]);
    if (_stop) return;
    _wave(r, 'W1', 'done');
    // W2: a model that is gone, then its fallback.
    if (!await _mayDispatch(r)) return;
    _wave(r, 'W2', 'active');
    await _pulse(r, '1.1.1.1', providerGone: true);
    if (_stop) return;
    _wave(r, 'W2', 'done');
    if (!await _mayDispatch(r)) return;
    // W3: two bricks, an engine killed and recovered, a send-back and a review.
    _wave(r, 'W3', 'active');
    final restart = Completer<void>();
    final a = _pulse(r, '1.1.1.2', failVerification: true, beforeBuild: restart.future);
    final held = _ex.reviewDay;
    if (held) _holdForDay(r, '1.1.2.1');
    final b = held ? Future<void>.value() : _pulse(r, '1.1.2.1', beforeBuild: restart.future);
    await _pause();
    await _pause();
    _recover(r);
    restart.complete();
    await Future.wait([a, b]);
    if (_stop) return;
    if (held) {
      // M11: 1.1.2.1 waits only for review time, so the run goes on the next UTC day.
      if (!await _nextDay(r)) return;
      await _pulse(r, '1.1.2.1');
      if (_stop) return;
    }
    // W4 waits on 1.1.1.2, which was sent back: nothing is left to run.
    r['status'] = 'blocked';
    r['finished_unix'] = _now();
    _journal('run', 'end', key: 'run:${r['id']}', detail: {'status': 'blocked', 'ok': true});
    _ex.record('run.finished', {'run': r['id'], 'status': 'blocked', 'cost_usd': r['cost_usd']});
    _ex.delivery.finished(r);
    _push(r, 'finished');
    _live(
      _ex.noticeAt(
        _seq,
        r['id'] as String,
        null,
        'failed',
        '${r['id']} ended blocked',
        '1.2.1.1 depends on 1.1.1.2, which went back to the planner.',
      ),
    );
  }

  /// Waits while the run is paused (by a person or the budget); false once it was stopped.
  Future<bool> _mayDispatch(Map<String, dynamic> r) async {
    final budget = _budget;
    final ratio = (budget['ratio'] as num).toDouble();
    if (ratio >= 1.0 && budget['state'] != 'exhausted') {
      budget['state'] = 'exhausted';
      _thresholdPause(r, 'budget_100', 'stop_100', ['raise_cap', 'cheap_only', 'stop']);
    } else if (ratio >= 0.8 && budget['acknowledged'] != true && budget['state'] == 'ok') {
      budget['state'] = 'paused';
      _thresholdPause(r, 'budget_80', 'pause_80', ['resume', 'raise_cap', 'stop']);
    }
    while (r['status'] == 'paused') {
      _resume ??= Completer<void>();
      await _resume!.future;
    }
    return !_stop;
  }

  void _thresholdPause(Map<String, dynamic> r, String reason, String threshold, List<String> options) {
    final budget = _budget;
    final cap = (budget['cap_usd'] as num).toDouble();
    final pct = reason == 'budget_80' ? 80 : 100;
    _live({'type': 'run_budget', 'budget': budget, 'threshold': threshold, 'options': options, 'by': 'code'});
    _ex.record('run.budget', {
      'run': r['id'],
      'threshold': threshold,
      'spent_usd': budget['spent_usd'],
      'cap_usd': cap,
    });
    _pauseRun(r, {
      'reason': reason,
      'by': 'code',
      'note':
          '$pct % of the \$${cap.toStringAsFixed(2)} cap is spent (\$${(budget['spent_usd'] as num).toStringAsFixed(2)})',
      'options': options,
      'unix': _now(),
    });
    _live(
      _ex.noticeAt(
        _seq,
        r['id'] as String,
        null,
        'budget',
        '${r['id']} reached $pct % of its budget',
        '\$${(budget['spent_usd'] as num).toStringAsFixed(2)} of \$${cap.toStringAsFixed(2)} is spent: no new brick starts until you decide.',
      ),
    );
  }

  void _pauseRun(Map<String, dynamic> r, Map<String, dynamic> pause) {
    r['status'] = 'paused';
    r['pause'] = pause;
    _journal('pause', 'end', detail: {...pause, 'ok': true});
    _ex.record('run.paused', {'run': r['id'], 'reason': pause['reason']});
    _push(r, 'paused');
  }

  void _continue(Map<String, dynamic> r, String change) {
    r['status'] = (r['waiting'] as List).isEmpty ? 'running' : 'waiting';
    r['pause'] = null;
    _journal('resume', 'end', detail: {'ok': true});
    _ex.record('run.resumed', {'run': r['id']});
    _push(r, change);
    final c = _resume;
    _resume = null;
    c?.complete();
  }

  Map<String, dynamic> _decideBudget(Map<String, dynamic> r, String option, Object? capUsd, String by, Object? req) {
    final budget = _budget;
    final cap = (budget['cap_usd'] as num).toDouble();
    final spent = (budget['spent_usd'] as num).toDouble();
    switch (option) {
      case 'raise_cap':
        final to = capUsd is num ? capUsd.toDouble() : null;
        if (to == null || to <= spent) return _error(req, 'The new cap must be above what is spent (\$$spent)');
        (budget['raised'] as List).add({'from': cap, 'to': to, 'by': by, 'unix': _now()});
        budget['cap_usd'] = to;
        r['cap_usd'] = to;
        budget['ratio'] = FakeExecution._round(spent / to);
        budget['state'] = 'ok';
        budget['acknowledged'] = (budget['ratio'] as double) >= 0.8;
        scheduleMicrotask(() {
          _live({'type': 'run_budget', 'budget': budget, 'threshold': 'raised', 'options': const [], 'by': by});
          _continue(r, 'budget');
        });
      case 'cheap_only':
        budget['cheap_only'] = true;
        budget['cap_usd'] = FakeExecution._round(cap + 0.1);
        r['cap_usd'] = budget['cap_usd'];
        budget['state'] = 'ok';
        budget['acknowledged'] = true;
        scheduleMicrotask(() {
          _live({'type': 'run_budget', 'budget': budget, 'threshold': 'cheap_only', 'options': const [], 'by': by});
          _continue(r, 'budget');
        });
      case 'stop':
        _stop = true;
        scheduleMicrotask(() {
          _live({'type': 'run_budget', 'budget': budget, 'threshold': 'stop', 'options': const [], 'by': by});
          _stopRun(r);
        });
      default:
        return _error(req, 'unknown option $option');
    }
    return {'type': 'ok', 'req': req, 'run': r['id']};
  }

  void _stopRun(Map<String, dynamic> r) {
    if (r['status'] == 'stopped') return;
    for (final b in (r['bricks'] as List).cast<Map<String, dynamic>>()) {
      if (const {'dispatched', 'building', 'verifying'}.contains(b['state'])) {
        b['outcome'] = 'stopped';
        _move(r, '${b['brick']}', 'blocked', reason: 'stopped by you');
        _lane(r, '${b['brick']}', take: false);
      }
    }
    r['status'] = 'stopped';
    r['pause'] = null;
    r['finished_unix'] = _now();
    _journal('stop', 'end', detail: {'ok': true});
    _ex.record('run.stopped', {'run': r['id']});
    _ex.delivery.finished(r);
    _push(r, 'stopped');
    final c = _resume;
    _resume = null;
    c?.complete();
    turnDay();
  }

  /// The engine hosting the run was killed and another took it over.
  void _recover(Map<String, dynamic> r) {
    _pid = 6230;
    r['host'] = {'kind': 'engine', 'pid': _pid, 'since_unix': _now(), 'alive': true};
    (r['journal'] as Map)['recoveries'] = ((r['journal'] as Map)['recoveries'] as int) + 1;
    final cut = [
      for (final b in (r['bricks'] as List).cast<Map<String, dynamic>>())
        if (const {'dispatched', 'building', 'verifying'}.contains(b['state']))
          {'brick': b['brick'], 'state': b['state'], 'attempt': b['attempt'], 'action': 'again'},
    ];
    _journal('recover', 'end', detail: {'interrupted': cut.length, 'ok': true});
    _ex.record('run.recovered', {'run': r['id'], 'host': r['host'], 'interrupted': cut});
    _live({
      'type': 'run_recovered',
      'host': r['host'],
      'interrupted': cut,
      'merges_confirmed': ['1.1.1.1'],
      'journal_records': journal.length,
    });
    _push(r, 'recovered');
  }

  void _commit(Map<String, dynamic> r, String code, String message, List<String> files) {
    final b = _b(r, code);
    final sha = _ex._nextSha();
    b['head'] = sha;
    (b['commits'] as List).add({'sha': sha, 'message': message, 'unix': _now()});
    _live({
      'type': 'build_step',
      'brick': code,
      'attempt': b['attempt'],
      'step': {'kind': 'commit', 'sha': sha, 'message': message, 'files': files},
    });
  }

  /// One brick from dispatch until it is merged, waits for a person, or is blocked.
  Future<void> _pulse(
    Map<String, dynamic> r,
    String code, {
    bool conflictOnce = false,
    bool providerGone = false,
    bool failVerification = false,
    Future<void>? beforeBuild,
  }) async {
    final b = _b(r, code);
    var conflicted = false;
    while (true) {
      if (_stop) return;
      b['attempt'] = (b['attempt'] as int) + 1;
      _journal('dispatch', 'start', brick: code, key: 'dispatch:$code#${b['attempt']}');
      _lane(r, code, take: true);
      _move(r, code, 'dispatched', reason: b['rebase'] == null ? null : 'rebase onto the run branch and resolve');
      final iso = _ex.isolationOf(code, b['attempt'] as int);
      b['isolation'] = iso;
      _live({'type': 'brick_isolation', 'brick': code, 'attempt': b['attempt'], 'isolation': iso});
      await _pause();
      _move(r, code, 'building');
      final attempt = b['attempt'] as int;
      final files = code == '0.1.1.1'
          ? ['NASAQ.md', 'src/shared.rs']
          : ['src/${code.replaceAll('.', '_')}.rs', 'src/shared.rs'];
      _live({
        'type': 'build_step',
        'brick': code,
        'attempt': attempt,
        'step': {
          'kind': 'text',
          'text': b['rebase'] != null
              ? 'Rebasing onto the run branch: resolving src/shared.rs by keeping both changes.'
              : 'I read the contract and ${files.first}; the change goes in its own module.',
        },
      });
      if (beforeBuild != null) {
        await beforeBuild;
        beforeBuild = null;
        // The new host starts the cut attempt again from its last checkpoint.
        _live({
          'type': 'build_step',
          'brick': code,
          'attempt': attempt,
          'step': {'kind': 'text', 'text': 'Picking up from the last checkpoint after the restart.'},
        });
      }
      await _pause();
      if (providerGone && attempt == 1 && (b['builder'] as Map)['model'] == fakeGoneModel) {
        const to = 'anthropic:claude-sonnet-5-5';
        final failure = {
          'attempt': attempt,
          'kind': 'provider',
          'model': fakeGoneModel,
          'error': 'provider error (HTTP 404): model not found',
          'action': 'fallback',
          'unix': _now(),
        };
        (b['failures'] as List).add(failure);
        (b['models_tried'] as List).add(to);
        (b['builder'] as Map)['model'] = to;
        _journal('failure', 'end', brick: code, detail: {...failure, 'ok': true});
        _ex.record('brick.fallback', {'run': r['id'], 'brick': code, 'from': fakeGoneModel, 'to': to});
        _live({
          'type': 'run_failure',
          'brick': code,
          'attempt': attempt,
          'kind': 'provider',
          'action': 'fallback',
          'from_model': fakeGoneModel,
          'to_model': to,
          'error': 'provider error (HTTP 404): model not found',
        });
        _push(r, 'updated');
        await _pause();
      }
      for (var i = 0; i < files.length; i++) {
        _live({
          'type': 'build_step',
          'brick': code,
          'attempt': attempt,
          'step': {
            'kind': 'tool',
            'id': 't${i + 1}',
            'tool': 'fs_edit',
            'subject': files[i],
            'phase': 'end',
            'ok': true,
            'output': 'Edited ${files[i]}',
          },
        });
      }
      _commit(r, code, 'nasaq($code): ${(b['title'] as String).toLowerCase()}', files);
      _spend(r, code, _cost(++_attempts));
      await _pause();
      if (_stop) return;
      _move(r, code, 'verifying');
      final fails = failVerification;
      _live({
        'type': 'check_result',
        'brick': code,
        'attempt': attempt,
        'layer': 1,
        'check': _ex._result(
          'acceptance:1',
          '${((_brickPlan(code)['acceptance'] as List).first as Map)['text']}',
          command: 'cargo test -p shop $code',
          ok: !fails,
          ms: 3800,
          tail: fails ? 'test result: FAILED. 2 passed; 1 failed' : 'test result: ok. 3 passed',
        ),
      });
      _live({
        'type': 'check_result',
        'brick': code,
        'attempt': attempt,
        'layer': 1,
        'check': _ex._result('conflict_markers', 'No conflict marker left in an added line', ms: 4),
      });
      await _pause();
      if (fails) {
        final more = await _failed(r, code, attempt);
        if (!more) return;
        continue;
      }
      b['verified'] = true;
      _live({
        'type': 'verdict',
        'brick': code,
        'attempt': attempt,
        'ok': true,
        'review': {
          'verdict': 'pass',
          'model': (b['verifier'] as Map)['model'],
          'same_model': false,
          'reasons': ['Every item is met'],
        },
        'next': _ex._gate(b, 'review') == null ? 'integrating' : 'in_review',
      });
      _lane(r, code, take: false);
      final review = _ex._gate(b, 'review');
      if (review != null && review['status'] != 'approved') {
        _move(r, code, 'in_review');
        review['status'] = 'awaiting';
        (r['waiting'] as List).add({'brick': code, 'gate': 'review'});
        (r['review'] as Map)['waiting_min'] = (_brickPlan(code)['estimate'] as Map)['review_min'];
        _ex.record('gate.opened', {'gate': 'B', 'kind': 'review', 'run': r['id'], 'brick': code});
        _live({'type': 'brick_gate', 'brick': code, 'gate': _ex._gateJson(review)});
        if (r['status'] == 'running') r['status'] = 'waiting';
        _push(r, 'waiting');
        _live(
          _ex.noticeAt(
            _seq,
            r['id'] as String,
            code,
            'review',
            '${r['id']} needs a review',
            '$code ${b['title']} waits for your review (about ${(_brickPlan(code)['estimate'] as Map)['review_min']} min).',
          ),
        );
        final c = _gates[code] = Completer<String>();
        final decision = await c.future;
        if (decision != 'approve') return;
        if (r['status'] == 'waiting') r['status'] = 'running';
        _push(r, 'updated');
      }
      final merged = await _integrate(r, code, conflict: conflictOnce && !conflicted);
      if (merged) return;
      conflicted = true;
    }
  }

  /// A failed verification: another attempt, an escalation, or blocked and sent back to the planner.
  Future<bool> _failed(Map<String, dynamic> r, String code, int attempt) async {
    final b = _b(r, code);
    final model = '${(b['builder'] as Map)['model']}';
    _live({
      'type': 'verdict',
      'brick': code,
      'attempt': attempt,
      'ok': false,
      'review': {'verdict': 'rework', 'skipped': 'layer 1 failed'},
      'next': attempt >= (b['max_attempts'] as int) ? 'blocked' : 'rework',
    });
    _lane(r, code, take: false);
    void failure(String action, {String? to}) {
      final f = {
        'attempt': attempt,
        'kind': 'verification',
        'model': model,
        'error': 'acceptance:1 failed: 1 test failed',
        'action': action,
        'unix': _now(),
      };
      (b['failures'] as List).add(f);
      _journal('failure', 'end', brick: code, detail: {...f, 'ok': true});
      _live({
        'type': 'run_failure',
        'brick': code,
        'attempt': attempt,
        'kind': 'verification',
        'action': action,
        'from_model': model,
        'to_model': to ?? model,
        'error': 'acceptance:1 failed: 1 test failed',
      });
    }

    if (attempt == 1) {
      failure('again');
      _move(r, code, 'rework', reason: 'acceptance:1: 1 test failed');
      await _pause();
      return true;
    }
    if (attempt == 2) {
      _decision(
        r,
        code,
        'escalate',
        ['escalate', 'again'],
        'escalate',
        'Two attempts failed the same check on the fast route',
      );
      const to = 'anthropic:claude-opus-5-5';
      failure('escalate', to: to);
      b['escalated'] = {'from_route': 'balanced', 'to_route': 'smart', 'model': to, 'after_failures': 2};
      (b['builder'] as Map)['model'] = to;
      (b['builder'] as Map)['route'] = 'smart';
      (b['models_tried'] as List).add(to);
      _ex.record('brick.escalated', {'run': r['id'], 'brick': code, 'from_route': 'balanced', 'to_route': 'smart'});
      _move(r, code, 'rework', reason: 'acceptance:1: 1 test failed; escalated to the smart route');
      _push(r, 'updated');
      await _pause();
      return true;
    }
    failure('send_back');
    b['outcome'] = 'repeated_failure';
    _move(r, code, 'blocked', reason: 'every attempt failed verification');
    _live(
      _ex.noticeAt(_seq, r['id'] as String, code, 'blocked', '$code is blocked', 'Every attempt failed verification.'),
    );
    _decision(
      r,
      code,
      'send_back',
      ['send_back', 'again'],
      'send_back',
      'Three attempts failed acceptance:1: the contract needs the planner',
    );
    const proposal = 'P-0004';
    b['sent_back'] = {'proposal': proposal, 'unix': _now()};
    (r['send_backs'] as List).add({'brick': code, 'proposal': proposal, 'unix': _now()});
    _journal('send_back', 'end', brick: code, detail: {'proposal': proposal, 'ok': true});
    _ex.record('brick.sent_back', {'run': r['id'], 'brick': code, 'proposal': proposal});
    _live({
      'type': 'run_send_back',
      'brick': code,
      'proposal': proposal,
      'instruction':
          'Brick $code failed verification 3 times: acceptance:1 keeps failing. Revise its contract or split it.',
    });
    _push(r, 'updated');
    return false;
  }

  void _decision(
    Map<String, dynamic> r,
    String code,
    String question,
    List<String> options,
    String choice,
    String reason,
  ) {
    final coordinator = r['coordinator'] as Map;
    coordinator['calls'] = (coordinator['calls'] as int) + 1;
    coordinator['cost_usd'] = FakeExecution._round((coordinator['cost_usd'] as num).toDouble() + 0.002);
    r['cost_usd'] = FakeExecution._round((r['cost_usd'] as num).toDouble() + 0.002);
    _budget['spent_usd'] = r['cost_usd'];
    _journal('decision', 'end', brick: code, detail: {'question': question, 'choice': choice, 'ok': true});
    _ex.record('coordinator.decision', {'question': question, 'choice': choice, 'model': fakeCoordinatorModel});
    _live({
      'type': 'run_decision',
      'brick': code,
      'question': question,
      'options': options,
      'choice': choice,
      'by': 'coordinator',
      'model': fakeCoordinatorModel,
      'reason': reason,
      'cost_usd': 0.002,
    });
  }

  /// Merges [code] into the run branch; with [conflict] the merge doesn't apply and the brick goes
  /// back to its builder to rebase and resolve. Returns whether it merged.
  Future<bool> _integrate(Map<String, dynamic> r, String code, {bool conflict = false}) async {
    final b = _b(r, code);
    final into = '${r['snapshot']['branch']}';
    final integration = r['integration'] as Map<String, dynamic>;
    _move(r, code, 'integrating');
    b['integration'] = {
      'status': 'queued',
      'files': const <String>[],
      'conflicts': b['integration']?['conflicts'] ?? 0,
      'unix': _now(),
    };
    _live({'type': 'run_integration', 'brick': code, 'step': 'queued', 'into': into, 'by': 'code'});
    // One merge at a time.
    while (integration['merging'] != null) {
      await _pause();
    }
    integration['merging'] = code;
    b['integration']['status'] = 'merging';
    _journal(
      'merge',
      'start',
      brick: code,
      key: 'merge:$code@${_short(b['head'])}',
      detail: {'into': into, 'head': b['head']},
    );
    _live({'type': 'run_integration', 'brick': code, 'step': 'merging', 'into': into, 'by': 'code'});
    await _pause();
    integration['merging'] = null;
    if (conflict) {
      integration['conflicts'] = (integration['conflicts'] as int) + 1;
      b['integration'] = {
        'status': 'conflict',
        'files': ['src/shared.rs'],
        'conflicts': 1,
        'unix': _now(),
      };
      _journal(
        'conflict',
        'end',
        brick: code,
        detail: {
          'files': ['src/shared.rs'],
          'ok': true,
        },
      );
      _ex.record('brick.conflict', {
        'run': r['id'],
        'brick': code,
        'files': ['src/shared.rs'],
        'action': 'rebase',
      });
      _live({
        'type': 'run_integration',
        'brick': code,
        'step': 'conflict',
        'into': into,
        'files': ['src/shared.rs'],
        'by': 'code',
        'reason': 'first conflict: rebase and resolve',
      });
      _decision(
        r,
        code,
        'conflict',
        ['rebase', 'integration_brick'],
        'rebase',
        'The conflict is inside the brick\'s own touch set: its builder can resolve it',
      );
      _live({
        'type': 'run_integration',
        'brick': code,
        'step': 'rebase',
        'into': into,
        'files': ['src/shared.rs'],
        'by': 'coordinator',
      });
      b['rebase'] = {
        'from_base': fakeRunBase,
        'from_head': b['head'],
        'onto': _runHead(r),
        'files': ['src/shared.rs'],
      };
      b['verified'] = false;
      _move(r, code, 'rework', reason: 'merge conflict in src/shared.rs: rebase onto the run branch and resolve');
      await _pause();
      return false;
    }
    final sha = _ex._nextSha();
    b['merge'] = sha;
    b['integration'] = {
      'status': 'merged',
      'files': const <String>[],
      'conflicts': b['integration']?['conflicts'] ?? 0,
      'unix': _now(),
    };
    integration['merged'] = (integration['merged'] as int) + 1;
    _merges.add({
      'sha': sha,
      'brick': code,
      'parents': [_runHead(r), b['head']],
      'unix': _now(),
    });
    _journal('merge', 'end', brick: code, key: 'merge:$code@${_short(b['head'])}', detail: {'merge': sha, 'ok': true});
    _ex.record('brick.merged', {'run': r['id'], 'brick': code, 'merge': sha, 'branch': into});
    _live({'type': 'run_integration', 'brick': code, 'step': 'merged', 'into': into, 'merge': sha, 'by': 'code'});
    _move(r, code, 'done');
    return true;
  }

  final _merges = <Map<String, dynamic>>[];

  static String _short(Object? sha) => '$sha'.length > 8 ? '$sha'.substring(0, 8) : '$sha';

  String _runHead(Map<String, dynamic> r) => _merges.isEmpty ? fakeRunBase : '${_merges.last['sha']}';

  Map<String, dynamic> _graph(Map<String, dynamic> r, Object? req) => {
    'type': 'run_graph',
    'req': req,
    'run': r['id'],
    'branch': r['snapshot']['branch'],
    'base': fakeRunBase,
    'head': _runHead(r),
    'bricks': [
      for (final b in (r['bricks'] as List).cast<Map<String, dynamic>>())
        if ((b['commits'] as List).isNotEmpty)
          {
            'brick': b['brick'],
            'branch': b['branch'],
            'base': b['rebase']?['onto'] ?? b['base'],
            'head': b['head'],
            'state': b['state'],
            'merge': b['merge'],
            'commits': b['commits'],
          },
    ],
    'merges': _merges,
  };

  /// A command for the waves run goes to its host's inbox: `ok` with `queued`, then the host's
  /// answer as a live message with the same `req`.
  Map<String, dynamic> _queue(String cmd, Map<String, dynamic> r, String code, Map<String, Object?> f, Object? req) {
    final by = '${f['by'] ?? 'user:local'}';
    if (cmd == 'decide_brick_gate' && !by.startsWith('user:')) {
      return _error(req, 'only a person decides a B-gate', 'not_allowed');
    }
    scheduleMicrotask(() {
      final b = _b(r, code);
      switch (cmd) {
        case 'decide_brick_gate':
          final g = _ex._gate(b, '${f['gate']}');
          final c = _gates.remove(code);
          if (g == null || g['status'] != 'awaiting' || c == null) {
            _live({
              ..._error(
                req,
                'the ${f['gate']} gate of $code is ${g?['status'] ?? 'not there'}, not awaiting',
                'conflict',
              ),
            });
            return;
          }
          final decision = '${f['decision']}';
          g['status'] = switch (decision) {
            'approve' => 'approved',
            'send_back' => 'sent_back',
            _ => 'cancelled',
          };
          (g['decisions'] as List).add({
            'decision': decision,
            'by': by,
            'comment': '${f['comment'] ?? ''}',
            'unix': _now(),
          });
          r['waiting'] = <Map<String, dynamic>>[];
          (r['review'] as Map)['waiting_min'] = 0;
          (r['review'] as Map)['reviewed_today_min'] = ((r['review'] as Map)['reviewed_today_min'] as int) + 70;
          _ex.record('gate.decided', {
            'gate': 'B',
            'kind': g['gate'],
            'run': r['id'],
            'brick': code,
            'decision': decision,
            'by': by,
          });
          _live({'type': 'brick_gate', 'req': req, 'brick': code, 'gate': _ex._gateJson(g)});
          if (decision == 'cancel') _move(r, code, 'skipped', reason: 'cancelled at the review gate');
          c.complete(decision);
        default:
          _live({..._error(req, 'the fake engine doesn\'t $cmd in a waves run', 'conflict')});
      }
    });
    return {'type': 'ok', 'req': req, 'queued': true};
  }
}
