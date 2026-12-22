// The end of a run in the fake engine (M10): the `approve_after` gate, review minutes and the
// review queue's capacity, the run report and metrics, and G4 Delivery (merge locally or open a
// pull request), answered like `nasaq serve --stdio` answers them (engine-protocol.md § Delivery,
// review at scale and Reflection).
//
// - A brick in [FakeExecution.approveAfter] gets an `approve_after` gate: after its merge into the
//   run branch it waits `in_review` with its `merge` set; approving it ends the brick, sending it
//   back starts a follow-up attempt that is merged and waits again (an escape).
// - A decided B-gate records its minutes: `reported` when the decision has them, `measured` from
//   the first `get_review` of the gate, else the brick's `review_min` (`estimate`).
// - A run that ends `done` opens G4. With [FakeExecution.github] the options are `pr` (recommended)
//   and `merge`; without, only `merge`. With [FakeExecution.deliveryConflict] the first delivery
//   stops at `sync` with that file in conflict; the next one goes through.

part of 'fake_execution.dart';

/// The fake engine's review records, run reports and deliveries.
class FakeDelivery {
  FakeDelivery(this._ex);
  final FakeExecution _ex;

  /// Every B-gate decision with its minutes (`reviews.yaml`), oldest first.
  final reviews = <Map<String, dynamic>>[];

  /// When each gate's review was first opened (`get_review`), by `run/brick/gate`.
  final _opened = <String, int>{};

  /// Each run's metrics and report, by run.
  final metrics = <String, Map<String, dynamic>>{};
  final reports = <String, String>{};

  /// Deliveries that met their conflict once.
  final _conflicted = <String>{};

  static String _day([int? unix]) {
    final d = DateTime.fromMillisecondsSinceEpoch((unix ?? _now()) * 1000, isUtc: true);
    String two(int v) => v.toString().padLeft(2, '0');
    return '${d.year}-${two(d.month)}-${two(d.day)}';
  }

  int _estimate(String brick, String gate) =>
      gate == 'approve_before' ? 0 : (((_ex._bricks[brick]?['estimate'] as Map?)?['review_min'] as num?)?.toInt() ?? 0);

  /// The minutes reviewed today, across every run.
  int capacity0() {
    final today = _day();
    return reviews
        .where((r) => _day(r['decided_unix'] as int) == today)
        .fold<int>(0, (a, r) => a + (r['minutes'] as int));
  }

  /// Today's review capacity, across every run.
  /// An engine before M11 settled `capacity.day` leaves it out (the app then reads the run's cycle).
  bool dropCapacityDay = false;

  Map<String, dynamic> capacity() {
    final today = _day();
    final used = capacity0();
    final waiting = _ex._queue().fold<int>(0, (a, i) => a + ((i['review_min'] as num?)?.toInt() ?? 0));
    final perDay = _ex.minutesPerDay;
    final left = (perDay - used).clamp(0, perDay);
    return {
      if (!dropCapacityDay) 'day': today,
      'minutes_per_day': perDay,
      'reviewed_today_min': used,
      'waiting_min': waiting,
      'left_min': left,
      'over': waiting > left,
    };
  }

  /// The minutes of a decision on [gate] of [brick] in [run], first that applies: what the person
  /// said, the time since the review was first opened (last 3 hours), else the estimate.
  Map<String, dynamic> minutesOf(String run, String brick, String gate, Object? reported) {
    final est = _estimate(brick, gate);
    if (reported is num && reported >= 1 && reported <= 600) {
      return {'minutes': reported.toInt(), 'source': 'reported', 'estimate_min': est};
    }
    final opened = _opened['$run/$brick/$gate'];
    final now = _now();
    if (opened != null && now - opened <= 3 * 3600) {
      final m = ((now - opened) / 60).ceil().clamp(1, 120);
      return {'minutes': m, 'source': 'measured', 'estimate_min': est};
    }
    return {'minutes': est, 'source': 'estimate', 'estimate_min': est};
  }

  /// Records a decision on a B-gate.
  void record(Map<String, dynamic> r, String brick, Map<String, dynamic> g, String decision, String by, Map review) {
    final now = _now();
    final opened = g['opened_unix'] as int?;
    reviews.add({
      'run': r['id'],
      'brick': brick,
      'gate': g['gate'],
      'decision': decision,
      'by': by,
      'minutes': review['minutes'],
      'source': review['source'],
      'estimate_min': review['estimate_min'],
      'opened_unix': opened,
      'decided_unix': now,
      'waited_secs': opened == null ? null : now - opened,
    });
    _ex.record('review.recorded', {
      'run': r['id'],
      'brick': brick,
      'gate': g['gate'],
      'minutes': review['minutes'],
      'source': review['source'],
    });
  }

  /// The reply to an M10 command, or null when [cmd] isn't one.
  Map<String, dynamic>? answer(String cmd, Map<String, Object?> f, Object? req) {
    switch (cmd) {
      case 'get_review':
        final brick = '${f['brick']}';
        final r = _ex._runWith(brick, f['run']);
        if (r == null) return _error(req, '$brick has not been in a run');
        final b = _ex._brickRun(r, brick);
        final g = (b['gates'] as List).cast<Map<String, dynamic>>().where((g) => g['status'] == 'awaiting').firstOrNull;
        if (g != null) _opened.putIfAbsent('${r['id']}/$brick/${g['gate']}', _now);
        return {
          'type': 'review',
          'req': req,
          'run': r['id'],
          'brick': b,
          'gate': g == null ? null : _ex._gateJson(g),
          'contract': _ex._bricks[brick],
          'evidence': _ex.packs[brick],
          'diff': _ex.patches[brick] ?? '',
          'capacity': capacity(),
          'opened_unix': g == null ? null : _opened['${r['id']}/$brick/${g['gate']}'],
        };
      case 'list_reviews':
        final day = f['day'];
        final limit = (f['limit'] as num?)?.toInt() ?? 200;
        return {
          'type': 'reviews',
          'req': req,
          'items': [
            for (final x in reviews.reversed)
              if (day == null || _day(x['decided_unix'] as int) == day) x,
          ].take(limit).toList(),
          'capacity': capacity(),
        };
      case 'get_run_report':
        final r = _ex._runById(f['run']);
        if (r == null) return _error(req, 'no run yet');
        final id = '${r['id']}';
        return {
          'type': 'run_report',
          'req': req,
          'run': id,
          'metrics': metrics[id],
          'markdown': reports[id] ?? '',
          'path': '.nasaq/runs/$id/report.md',
        };
      case 'get_delivery':
        final r = _ex._runById(f['run']);
        if (r == null) return _error(req, 'no run yet');
        return {'type': 'delivery', 'req': req, 'run': r['id'], 'delivery': r['delivery']};
      case 'decide_delivery':
        _ex.last[cmd] = f;
        return _decide(f, req);
      default:
        return null;
    }
  }

  // ---- The end of a run ----

  /// A run ended: its metrics and report are written; a `done` run with a brick done opens G4.
  void finished(Map<String, dynamic> r) {
    reflect(r);
    final bricks = (r['bricks'] as List).cast<Map<String, dynamic>>();
    final done = r['status'] == 'done' && bricks.any((b) => b['state'] == 'done');
    r['delivery'] = done ? _open(r) : null;
  }

  /// Sent after the run's `finished` message: the G4 that opened.
  void announce(Map<String, dynamic> r) {
    final d = r['delivery'];
    if (d is! Map || d['status'] != 'awaiting' || (d['steps'] as List).isNotEmpty) return;
    _ex.record('gate.opened', {'gate': 'G4', 'run': r['id'], 'options': d['options']});
    _ex.emit({'type': 'delivery', 'run': r['id'], 'change': 'opened', 'delivery': d});
  }

  Map<String, dynamic> _open(Map<String, dynamic> r) {
    final branch = '${r['snapshot']['branch']}';
    final target = '${r['snapshot']['target']}';
    final gh = _ex.github;
    return {
      'status': 'awaiting',
      'target': target,
      'branch': branch,
      'options': [
        {
          'method': 'pr',
          'available': gh,
          'recommended': gh,
          'reason': gh ? 'origin is on GitHub and gh is signed in' : 'gh is not signed in (gh auth status exits 1)',
        },
        {
          'method': 'merge',
          'available': true,
          'recommended': !gh,
          'reason': 'merge $branch into $target in this folder',
        },
      ],
      'hosting': {
        'remote': 'origin',
        'url': 'https://github.com/org/shop.git',
        'github': true,
        'gh': gh ? 'signed_in' : 'signed_out',
      },
      'auto': {
        'enabled': false,
        'eligible': false,
        'reasons': ['[delivery] auto is off'],
      },
      'method': null,
      'by': null,
      'automatic': false,
      'decided_unix': null,
      'comment': '',
      'steps': <Map<String, dynamic>>[],
      'sync': null,
      'checks': <Map<String, dynamic>>[],
      'records': null,
      'merge': null,
      'push': null,
      'pr': null,
      'pruned': null,
      'error': null,
    };
  }

  /// Writes [r]'s metrics and report (`run.reflected`).
  void reflect(Map<String, dynamic> r) {
    final id = '${r['id']}';
    final bricks = (r['bricks'] as List).cast<Map<String, dynamic>>();
    final items = <Map<String, dynamic>>[];
    for (final b in bricks) {
      final code = '${b['brick']}';
      final plan = _ex._bricks[code] ?? const {};
      final history = (b['history'] as List).cast<Map>();
      final reworks = history.where((h) => h['state'] == 'rework').length;
      final sentBackAfter = reviews.any(
        (x) => x['run'] == id && x['brick'] == code && x['gate'] == 'approve_after' && x['decision'] == 'send_back',
      );
      final mins = reviews
          .where((x) => x['run'] == id && x['brick'] == code)
          .fold<int>(0, (a, x) => a + (x['minutes'] as int));
      final used = b['used'] as Map;
      final turns = ((plan['estimate'] as Map?)?['ai_turns'] as num?)?.toInt();
      final route = '${(b['builder'] as Map)['route']}';
      items.add({
        'brick': code,
        'title': b['title'],
        'kind': plan['kind'] ?? 'code',
        'risk': plan['risk'] ?? 'low',
        'state': b['state'],
        'first_pass': b['state'] == 'done' && reworks == 0 && !sentBackAfter,
        'attempts': b['attempt'],
        'rework': reworks,
        'start_route': route,
        'route': route,
        'model': (b['builder'] as Map)['model'],
        'failed_on': [if (reworks > 0) route],
        'escalated': false,
        'cost_usd': used['cost_usd'],
        'estimate_usd': 0.05,
        'turns': used['turns'],
        'estimate_turns': turns,
        'review_min': mins,
        'estimate_review_min': _estimate(code, 'review'),
        'gate_wait_secs': 0,
        'touch_set_violations': b['violation'] == true ? 1 : 0,
        'escaped': sentBackAfter,
        'same_model_review': (b['verifier'] as Map)['same_model'] == true,
        'unpriced': false,
      });
    }
    final done = items.where((b) => b['state'] == 'done').toList();
    final firstPass = done.where((b) => b['first_pass'] == true).length;
    final cost = (r['cost_usd'] as num).toDouble();
    final estimate = 0.05 * items.length;
    final review = items.fold<int>(0, (a, b) => a + (b['review_min'] as int));
    final estReview = items.fold<int>(0, (a, b) => a + (b['estimate_review_min'] as int));
    final escaped = items.where((b) => b['escaped'] == true).length;
    metrics[id] = {
      'run_metrics': 1,
      'run': id,
      'status': r['status'],
      'plan_rev': r['snapshot']['plan_rev'],
      'assign_rev': r['snapshot']['assign_rev'],
      'bricks': items,
      'totals': {
        'bricks': items.length,
        'done': done.length,
        'blocked': items.where((b) => b['state'] == 'blocked').length,
        'skipped': items.where((b) => b['state'] == 'skipped').length,
        'first_pass_yield': done.isEmpty ? null : firstPass / done.length,
        'attempts': items.fold<int>(0, (a, b) => a + (b['attempts'] as int)),
        'cost_usd': FakeExecution._round(cost),
        'estimate_usd': FakeExecution._round(estimate),
        'cost_ratio': estimate == 0 ? null : FakeExecution._round(cost / estimate),
        'review_min': review,
        'estimate_review_min': estReview,
        'review_ratio': estReview == 0 ? null : FakeExecution._round(review / estReview),
        'escaped': escaped,
        'escape_rate': done.isEmpty ? 0.0 : escaped / done.length,
        'touch_set_violations': items.fold<int>(0, (a, b) => a + (b['touch_set_violations'] as int)),
        'gate_wait_secs': 0,
        'builder_usd': FakeExecution._round(
          bricks.fold<double>(0, (a, b) => a + ((b['used'] as Map)['builder_usd'] as num)),
        ),
        'verifier_usd': FakeExecution._round(
          bricks.fold<double>(0, (a, b) => a + ((b['used'] as Map)['verifier_usd'] as num)),
        ),
        'coordinator_usd': 0.0,
        'planner_usd': 0.0,
        'secs': (r['finished_unix'] as int? ?? _now()) - (r['started_unix'] as int),
        'unpriced': false,
      },
      'created_unix': _now(),
    };
    final d = r['delivery'];
    reports[id] = [
      '# $id: ${items.map((b) => b['title']).join(', ')}',
      '',
      'Request ${r['snapshot']['request']} · plan revision ${r['snapshot']['plan_rev']} · '
          '${r['snapshot']['branch']} → ${r['snapshot']['target']}',
      '',
      '| Brick | State | Attempts | First pass |',
      '|---|---|---|---|',
      for (final b in items) '| ${b['brick']} | ${b['state']} | ${b['attempts']} | ${b['first_pass']} |',
      if (d is Map && d['status'] == 'delivered') ...['', 'Delivered by ${d['method']}.'],
    ].join('\n');
    _ex.record('run.reflected', {
      'run': id,
      'first_pass_yield': metrics[id]!['totals']['first_pass_yield'],
      'cost_usd': cost,
      'estimate_usd': estimate,
      'escape_rate': metrics[id]!['totals']['escape_rate'],
    });
  }

  // ---- G4 ----

  Map<String, dynamic> _decide(Map<String, Object?> f, Object? req) {
    final r = _ex._runById(f['run']);
    if (r == null) return _error(req, 'no run yet');
    final by = '${f['by'] ?? 'user:local'}';
    if (!by.startsWith('user:')) return _error(req, 'only a person decides G4', 'not_allowed');
    final d = r['delivery'];
    if (d is! Map<String, dynamic>) {
      return _error(
        req,
        '${r['id']} is ${r['status']}: it has no delivery; retry or skip its bricks first',
        'conflict',
      );
    }
    if (!{'awaiting', 'held', 'conflict', 'failed'}.contains(d['status'])) {
      return _error(req, 'the delivery of ${r['id']} is ${d['status']}', 'conflict');
    }
    final decision = '${f['decision']}';
    final comment = '${f['comment'] ?? ''}'.trim();
    if (decision == 'hold') {
      d['status'] = 'held';
      d['by'] = by;
      d['decided_unix'] = _now();
      d['comment'] = comment;
      _ex.emit({'type': 'delivery', 'run': r['id'], 'change': 'held', 'delivery': d});
      return {'type': 'ok', 'req': req, 'run': r['id']};
    }
    final option = (d['options'] as List).cast<Map>().where((o) => o['method'] == decision).firstOrNull;
    if (option == null) return _error(req, 'unknown decision $decision');
    if (option['available'] != true) return _error(req, '${option['reason']}');
    final title = '${f['title'] ?? 'nasaq: Spend caps (${r['id']})'}';
    final draft = f['draft'] == true;
    scheduleMicrotask(() => _deliver(r, d, decision, by, title, draft, comment));
    return {'type': 'ok', 'req': req, 'run': r['id']};
  }

  Future<void> _deliver(
    Map<String, dynamic> r,
    Map<String, dynamic> d,
    String method,
    String by,
    String title,
    bool draft,
    String comment,
  ) async {
    final id = '${r['id']}';
    final branch = '${d['branch']}';
    final target = '${d['target']}';
    d
      ..['status'] = 'delivering'
      ..['method'] = method
      ..['by'] = by
      ..['automatic'] = false
      ..['decided_unix'] = _now()
      ..['comment'] = comment
      ..['steps'] = <Map<String, dynamic>>[]
      ..['error'] = null;
    _ex.record('gate.decided', {'gate': 'G4', 'run': id, 'decision': method, 'by': by});
    _ex.record('delivery.started', {'run': id, 'method': method, 'by': by});
    _ex.emit({'type': 'delivery', 'run': id, 'change': 'decided', 'delivery': d});

    // Deciding again starts over from sync; records already committed aren't committed twice.
    final committed = d['records'] != null || _conflicted.contains('$id:records');

    void started(String name) => _ex.emit({
      'type': 'delivery',
      'run': id,
      'change': 'step_started',
      'step': {'step': name, 'ok': true, 'note': '', 'unix': _now()},
      'delivery': d,
    });

    void step(String name, bool ok, String note) {
      final s = {'step': name, 'ok': ok, 'note': note, 'unix': _now()};
      (d['steps'] as List).add(s);
      _ex.record('delivery.step', {'run': id, 'step': name, 'ok': ok});
      _ex.emit({'type': 'delivery', 'run': id, 'change': 'step', 'step': s, 'delivery': d});
    }

    started('sync');
    await _ex._pause();
    final conflict = _ex.deliveryConflict;
    if (conflict != null && _conflicted.add(id)) {
      d['sync'] = {
        'moved': true,
        'target_head': _ex._nextSha(),
        'merge': null,
        'conflicts': [conflict],
      };
      step('sync', false, '$target moved 2 commits: $conflict conflicts with $branch');
      d['status'] = 'conflict';
      d['error'] = '1 file conflicts with $target';
      _ex.emit({'type': 'delivery', 'run': id, 'change': 'conflict', 'delivery': d});
      _ex.emit(
        _ex.notice(
          id,
          null,
          'failed',
          'The delivery of $id conflicts',
          '$conflict conflicts with $target: resolve it, then deliver again.',
          source: 'delivery',
        ),
      );
      return;
    }
    d['sync'] = {'moved': false, 'target_head': fakeRunBase, 'merge': null, 'conflicts': const <String>[]};
    step('sync', true, "$target hasn't moved");
    started('checks');
    await _ex._pause();
    d['checks'] = [
      {
        'id': 'project:1',
        'kind': 'project',
        'text': 'cargo test --workspace',
        'command': 'cargo test --workspace',
        'ok': true,
        'severity': 'error',
        'exit_code': 0,
        'timed_out': false,
        'ms': 4100,
        'output_tail': 'test result: ok.',
        'findings': const [],
      },
    ];
    step('checks', true, '1 project check passed');
    started('records');
    await _ex._pause();
    if (committed) {
      d['records'] = null;
      step('records', true, 'the records are committed already');
    } else {
      d['records'] = _ex._nextSha();
      _conflicted.add('$id:records');
      step('records', true, '${shortOf(d['records'])} nasaq: records of $id');
    }
    started(method == 'merge' ? 'merge' : 'push');
    await _ex._pause();
    if (method == 'merge') {
      d['merge'] = _ex._nextSha();
      step('merge', true, '${shortOf(d['merge'])} nasaq: deliver $id');
    } else {
      d['push'] = {'remote': 'origin', 'branch': branch};
      step('push', true, 'pushed $branch to origin');
      started('pr');
      await _ex._pause();
      d['pr'] = {'number': 12, 'url': 'https://github.com/org/shop/pull/12', 'title': title, 'draft': draft};
      step('pr', true, 'https://github.com/org/shop/pull/12');
    }
    started('prune');
    await _ex._pause();
    final bricks = (r['bricks'] as List).cast<Map<String, dynamic>>();
    d['pruned'] = {
      'worktrees': bricks.length,
      'branches': [for (final b in bricks) b['branch']],
      'kept': const <Map<String, dynamic>>[],
    };
    step('prune', true, '${bricks.length} worktree, ${bricks.length} brick branch');
    d['status'] = 'delivered';
    reflect(r);
    _ex.record('delivery.finished', {
      'run': id,
      'method': method,
      'status': 'delivered',
      'merge': d['merge'],
      'pr': d['pr'],
    });
    _ex.emit({'type': 'delivery', 'run': id, 'change': 'delivered', 'delivery': d});
  }

  static String shortOf(Object? sha) {
    final s = '$sha';
    return s.length > 8 ? s.substring(0, 8) : s;
  }
}
