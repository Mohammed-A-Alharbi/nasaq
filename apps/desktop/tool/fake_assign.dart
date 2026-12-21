// The assignment side of the fake engine: MIMAR+ with revisions, pins, re-assignment, budget
// options, stale bricks and G2 in memory, answered like `nasaq serve --stdio` answers the assignment
// commands (engine-protocol.md § Assignment), over the plan of tool/fake_planning.dart. Shared by
// `tool/fake_engine.dart` and the desktop tests (`test/fake_assign.dart`), so it uses only `dart:`
// libraries and speaks JSON.

import 'dart:async';
import 'dart:convert';

import 'fake_planning.dart';

Map<String, dynamic> _error(Object? req, String message, [String code = 'failed']) => {
  'type': 'error',
  'req': req,
  'code': code,
  'message': message,
};

Map<String, dynamic> _copy(Map<String, dynamic> m) => (jsonDecode(jsonEncode(m)) as Map).cast<String, dynamic>();

/// The model each route resolves to in the fake pool, and what one agent turn costs on it.
const fakeRouteModels = {
  'fast': 'groq:llama-4-scout',
  'balanced': 'anthropic:claude-sonnet-5-5',
  'smart': 'anthropic:claude-opus-5-5',
};
const _turnUsd = {'fast': 0.004, 'balanced': 0.03, 'smart': 0.06};
const _verifierUsd = 0.02;

/// The models the fake pool holds.
List<String> get fakePool => fakeRouteModels.values.toList();

String? _routeOf(String model) => fakeRouteModels.entries.where((e) => e.value == model).firstOrNull?.key;

double _round(double v) => (v * 1000).roundToDouble() / 1000;

/// The active bricks of [plan] by code, with the priority of the feature each sits in.
Map<String, (Map<String, dynamic>, String)> _bricks(Map<String, dynamic> plan) {
  final out = <String, (Map<String, dynamic>, String)>{};
  void walk(List list, String priority) {
    for (final n in list.cast<Map<String, dynamic>>()) {
      final p = n['type'] == 'feature' ? '${n['priority'] ?? ''}' : priority;
      if (n['type'] == 'brick' && n['status'] != 'superseded') out['${n['id']}'] = (n, p);
      walk(n['children'] as List? ?? const [], p);
    }
  }

  walk(plan['tree'] as List, '');
  return out;
}

/// A short fingerprint of the brick fields an assignment depends on.
String _fingerprint(Map<String, dynamic> b) {
  final keys = [
    'kind',
    'title',
    'deliverable',
    'acceptance',
    'context',
    'touches',
    'depends_on',
    'hints',
    'risk',
    'human_gate',
    'estimate',
  ];
  final text = jsonEncode([for (final k in keys) b[k]]);
  var h = 0;
  for (final c in text.codeUnits) {
    h = (h * 31 + c) & 0x7fffffff;
  }
  return 'sha256:${h.toRadixString(16).padLeft(8, '0')}';
}

/// The difficulty of brick [b], like the assigner's factors (pipeline.md §7.2).
Map<String, dynamic> _difficulty(Map<String, dynamic> b) {
  final kind = '${b['kind']}';
  final turns = ((b['estimate'] as Map?)?['ai_turns'] as num? ?? 1).toInt();
  final ctx = (b['context'] as Map?) ?? const {};
  final ctxCount = [
    for (final k in ['files', 'sources', 'contracts']) ...(ctx[k] as List? ?? const []),
  ].length;
  final reasoning = switch (kind) {
    'design' || 'spike' || 'infra' => 2,
    'doc' || 'test' => 0,
    _ => turns > 40 ? 2 : 1,
  };
  final factors = {
    'reasoning': reasoning,
    'blast': kind == 'doc' ? 0 : 1,
    'context': ctxCount >= 3 ? 1 : 0,
    'novelty': kind == 'design' || kind == 'spike' ? 1 : 0,
    'risk': switch (b['risk']) {
      'critical' => 3,
      'high' => 2,
      'medium' => 1,
      _ => 0,
    },
    'verification': (b['acceptance'] as List? ?? const []).any((a) => (a as Map)['check'] == null) ? 1 : 0,
  };
  final base = (1 + factors.values.fold(0, (a, b) => a + b)).clamp(1, 10);
  return {'score': base, 'base': base, 'factors': factors, 'adjusted': null};
}

/// The route the rules give a brick with [score] at [risk].
String _ruleRoute(int score, String risk) {
  final r = score <= 3 ? 'fast' : (score <= 6 ? 'balanced' : 'smart');
  if ((risk == 'high' || risk == 'critical') && r == 'fast') return 'balanced';
  return r;
}

/// The assignment of brick [b], pinned to [pin] when set (`route:x`, `provider:model`, `human`).
Map<String, dynamic> fakeAssignBrick(Map<String, dynamic> b, {String? pin, Map<String, dynamic>? difficulty}) {
  final d = difficulty ?? _difficulty(b);
  final score = d['score'] as int;
  final risk = '${b['risk']}';
  final turns = ((b['estimate'] as Map?)?['ai_turns'] as num? ?? 1).toInt();
  final human = pin == 'human';
  final rule = _ruleRoute(score, risk);
  final route = human
      ? null
      : pin == null
      ? rule
      : pin.startsWith('route:')
      ? pin.substring(6)
      : _routeOf(pin) ?? rule;
  final model = human ? null : (pin != null && !pin.startsWith('route:') ? pin : fakeRouteModels[route]);
  final reasons = <String>[
    'difficulty $score: $rule',
    if (risk == 'high' || risk == 'critical') 'risk $risk: balanced at least',
    if (pin != null) 'pinned by hand: $pin',
    if (pin != null && route == 'fast' && (risk == 'high' || risk == 'critical'))
      'the pin is below the risk floor (risk $risk: balanced at least)',
  ];
  final modelUsd = human ? 0.0 : _round(turns * _turnUsd[route]!);
  final kind = '${b['kind']}';
  final touches = [for (final t in b['touches'] as List? ?? const []) '$t'];
  final supabase = kind == 'data';
  return {
    'difficulty': d,
    'agent': human ? 'human' : 'hirfa:core-agents/implementer@1',
    'autonomy': switch (risk) {
      'critical' => 1,
      'high' => 2,
      'medium' => 3,
      _ => 4,
    },
    'model': {
      'route': route,
      'resolved': model,
      'fallback': [
        if (!human && route != 'smart') fakeRouteModels['smart'],
        if (!human && route == 'smart') fakeRouteModels['balanced'],
      ],
      'escalate': human ? null : {'after_failures': 2, 'to': route == 'smart' ? 'human' : _routeAbove(route!)},
      'pin': pin,
      'reasons': reasons,
    },
    'estimate': {
      'ai_turns': turns,
      'input_tokens': 12500 + 1500 * turns,
      'cached_input_tokens': (turns - 1) * 12500,
      'output_tokens': 600 * turns,
      'model_usd': modelUsd,
      'verifier_usd': human ? 0.0 : _verifierUsd,
      'ai_cost_usd': _round(modelUsd + (human ? 0 : _verifierUsd)),
    },
    'needs': <String>[],
    'hiraf': [
      'core-agents@1',
      if (kind == 'code' || kind == 'infra') 'rust-conventions@1.2',
      if (supabase) 'supabase@0.1.0',
    ],
    'tools': [
      'fs_read',
      if (kind != 'research') 'fs_edit',
      if (kind == 'code' || kind == 'data' || kind == 'infra') 'shell_run',
      if (kind == 'code' || kind == 'test') 'tests_run',
    ],
    'mcp': [if (supabase) 'supabase'],
    'connections': [if (supabase) 'supabase'],
    'worktree': kind != 'research' && kind != 'review',
    'verifier': human
        ? null
        : {
            'agent': 'hirfa:core-agents/reviewer@1',
            'route': 'balanced',
            'resolved': model == fakeRouteModels['balanced'] ? fakeRouteModels['smart'] : fakeRouteModels['balanced'],
            'different_model': true,
          },
    'reasons': [
      'kind $kind: hirfa:core-agents/implementer@1',
      if (supabase) 'touches ${touches.isEmpty ? 'supabase/**' : touches.first}: connection supabase',
    ],
    'fingerprint': _fingerprint(b),
  };
}

/// The route one step up from [route].
String _routeAbove(String route) => switch (route) {
  'fast' => 'balanced',
  _ => 'smart',
};

/// The route one step down from [route], or null from `fast`.
String? _routeBelow(String route) => switch (route) {
  'smart' => 'balanced',
  'balanced' => 'fast',
  _ => null,
};

/// Every leaf of [v] by dotted path, for diffs.
Map<String, Object?> _flat(Object? v, [String at = '']) {
  if (v is Map) {
    if (v.isEmpty) return {at: v};
    return {for (final e in v.entries) ..._flat(e.value, at.isEmpty ? '${e.key}' : '$at.${e.key}')};
  }
  return {at: v};
}

/// The diff between two MIMAR+ objects, as `assign_diff` sends it.
Map<String, dynamic> fakeAssignDiff(Map<String, dynamic> a, Map<String, dynamic> b) {
  final aa = (a['assignments'] as Map).cast<String, dynamic>(), ba = (b['assignments'] as Map).cast<String, dynamic>();
  final changed = <Map<String, dynamic>>[];
  for (final code in ba.keys.where(aa.containsKey)) {
    final fa = _flat(aa[code]), fb = _flat(ba[code]);
    final fields = [
      for (final k in {...fa.keys, ...fb.keys})
        if (jsonEncode(fa[k]) != jsonEncode(fb[k])) {'field': k, 'from': fa[k], 'to': fb[k]},
    ];
    if (fields.isNotEmpty) changed.add({'brick': code, 'fields': fields});
  }
  final wa = jsonEncode(a['waves']), wb = jsonEncode(b['waves']);
  final other = <Map<String, dynamic>>[
    for (final k in ['coordinator', 'requirements', 'deferred', 'added_dependencies'])
      for (final e in _flat(b[k], k).entries)
        if (jsonEncode(_flat(a[k], k)[e.key]) != jsonEncode(e.value))
          {'field': e.key, 'from': _flat(a[k], k)[e.key], 'to': e.value},
  ];
  return {
    'from': a['meta']['rev'],
    'to': b['meta']['rev'],
    'plan_rev': {'from': a['meta']['plan_rev'], 'to': b['meta']['plan_rev']},
    'added': [
      for (final c in ba.keys)
        if (!aa.containsKey(c)) c,
    ],
    'removed': [
      for (final c in aa.keys)
        if (!ba.containsKey(c)) c,
    ],
    'changed': changed,
    'waves': wa == wb ? null : {'from': a['waves'], 'to': b['waves']},
    'budget': {'from': a['budget']['estimated_usd'], 'to': b['budget']['estimated_usd']},
    'other': other,
  };
}

/// The assignment commands of the fake engine: MIMAR+ over the live plan of [planning], with its
/// revisions and G2, answered like the engine's, with `stage_*` messages for `assign` and
/// `assign.*` events.
class FakeAssigning {
  FakeAssigning({required this.emit, required this.record, required this.planning});

  /// Where messages and events go.
  FakeEmit emit;
  FakeRecord record;

  /// The plan the bricks come from.
  final FakePlanning planning;

  /// Every MIMAR+ revision, oldest first.
  final revisions = <Map<String, dynamic>>[];

  /// Gate G2.
  Map<String, dynamic>? gate;

  /// The project's cap, and per brick.
  double cap = 5.0, perBrickCap = 3.0;

  /// Bricks no Hirfa can build, with the capability they need.
  final missing = <String, String>{'1.2.1.1': 'email.send'};

  /// The submitter of the request is an agent: deciding G2 gives `not_allowed`.
  bool agentDecider = false;

  /// The next run finds a brick too large and sends the plan back, when set.
  String? sendBack;

  /// The pause between a run's steps (none in tests).
  Duration stepDelay = Duration.zero;

  /// Holds a run (after its first progress) until it completes.
  Completer<void>? runGate;

  /// What was last sent with each assignment command.
  final last = <String, Map<String, Object?>>{};

  bool _running = false;

  Map<String, dynamic>? get _current => revisions.isEmpty ? null : revisions.last;

  int? get currentRev => _current?['meta']['rev'] as int?;

  Map<String, dynamic>? get _livePlan =>
      planning.revisions.where((r) => r['meta']['rev'] == planning.liveRev).firstOrNull;

  /// MIMAR+ rev 1 for plan rev 1 (G1 approved it then), and rev 2 pinning 1.1.2.1 to Opus; the live
  /// plan is rev 2, so 1.1.1.2 (its title changed) is stale. Over the $5 cap; G2 waits.
  void seed() {
    final plan1 = planning.revisions.where((r) => r['meta']['rev'] == 1).firstOrNull ?? _livePlan;
    if (plan1 == null) return;
    final r1 = _build(plan1, keep: const {}, pins: const {}, rev: 1, cause: _cause('assign', 'Assigned 5 bricks'));
    revisions.add(r1);
    final pins = {'1.1.2.1': fakeRouteModels['smart']!};
    final assignments = (r1['assignments'] as Map).cast<String, dynamic>();
    final r2 = _build(
      plan1,
      keep: {
        for (final e in assignments.entries)
          if (e.key != '1.1.2.1') e.key: _copy((e.value as Map).cast<String, dynamic>()),
      },
      pins: pins,
      rev: 2,
      cause: _cause('pin', 'Pinned 1.1.2.1 to ${fakeRouteModels['smart']}', by: 'user:local'),
    );
    revisions.add(r2);
    gate = {
      'gate': 'G2',
      'request': r2['meta']['request'],
      'rev': 2,
      'plan_rev': 1,
      'status': 'awaiting',
      'auto': false,
      'decisions': <Map<String, dynamic>>[],
    };
  }

  Map<String, dynamic> _cause(String kind, String summary, {String by = 'role:muwazzi'}) => {
    'kind': kind,
    'by': by,
    'summary': summary,
  };

  /// A MIMAR+ revision for [plan]: [keep] assignments stay as they are, the rest are assigned again
  /// (with [pins]); waves, budget, coordinator and requirements are computed again.
  Map<String, dynamic> _build(
    Map<String, dynamic> plan, {
    required Map<String, Map<String, dynamic>> keep,
    required Map<String, String> pins,
    required int rev,
    required Map<String, dynamic> cause,
    int? parent,
    List<String> deferred = const [],
    double? capOverride,
  }) {
    final bricks = _bricks(plan);
    final assignments = <String, dynamic>{};
    final unassignable = <Map<String, dynamic>>[];
    for (final e in bricks.entries) {
      final code = e.key;
      if (deferred.contains(code)) continue;
      if (missing.containsKey(code) && pins[code] != 'human') {
        unassignable.add({
          'brick': code,
          'problem': 'capability',
          'reason': 'No Hirfa provides `${missing[code]}`',
          'actions': [
            {
              'kind': 'install_hirfa',
              'label': 'Install the email Hirfa',
              'hirfa': 'email',
              'command': 'nasaq hirfa install email',
            },
            {
              'kind': 'mark_human',
              'label': 'Give this brick to a person',
              'cmd': {'cmd': 'pin_assign_model', 'brick': code, 'binding': 'human'},
            },
            {
              'kind': 'change_plan',
              'label': 'Ask the planner to change this brick',
              'cmd': {
                'cmd': 'propose_plan_edit',
                'instruction': 'Brick $code needs `${missing[code]}`, which no Hirfa provides. Change it.',
                'nodes': [code],
              },
            },
          ],
        });
        continue;
      }
      assignments[code] = keep[code] ?? fakeAssignBrick(e.value.$1, pin: pins[code]);
    }
    // Waves: Asas first, then layers of depends_on; bricks that touch the same paths are split.
    final waves = <Map<String, dynamic>>[];
    final added = <Map<String, dynamic>>[];
    final asas = [
      for (final c in assignments.keys)
        if (c.startsWith('0.')) c,
    ];
    if (asas.isNotEmpty) waves.add({'id': 'W0', 'kind': 'foundation', 'bricks': asas});
    final placed = <String, int>{for (final c in asas) c: 0};
    final rest = [
      for (final c in assignments.keys)
        if (!c.startsWith('0.')) c,
    ];
    var guard = 0;
    while (placed.length < assignments.length && guard++ < 50) {
      for (final c in rest) {
        if (placed.containsKey(c)) continue;
        final deps = [for (final d in (bricks[c]!.$1['depends_on'] as List? ?? const [])) '$d']
            .where(assignments.containsKey);
        if (!deps.every(placed.containsKey)) continue;
        var w = deps.fold(asas.isEmpty ? 0 : 1, (a, d) => placed[d]! + 1 > a ? placed[d]! + 1 : a);
        final touches = {for (final t in bricks[c]!.$1['touches'] as List? ?? const []) '$t'};
        while (true) {
          final there = [
            for (final e in placed.entries)
              if (e.value == w) e.key,
          ];
          final clash = there.where(
            (o) =>
                !o.startsWith('0.') &&
                {for (final t in bricks[o]!.$1['touches'] as List? ?? const []) '$t'}.any(touches.contains),
          );
          if (clash.isEmpty) break;
          added.add({
            'brick': c,
            'after': clash.first,
            'reason': 'touch sets overlap on ${touches.firstWhere((t) => true, orElse: () => '')}',
          });
          w++;
        }
        placed[c] = w;
      }
    }
    final last = placed.values.fold(0, (a, b) => b > a ? b : a);
    for (var w = asas.isEmpty ? 0 : 1; w <= last; w++) {
      final codes = [
        for (final e in placed.entries)
          if (e.value == w) e.key,
      ];
      if (codes.isEmpty) continue;
      final moved = [
        for (final d in added)
          if (placed[d['after']] == w) '${d['brick']} moved to W${placed[d['brick']]}: ${d['reason']}',
      ];
      waves.add({
        'id': 'W$w',
        'kind': codes.length > 1 ? 'parallel' : 'serial',
        'bricks': codes,
        'review_min': codes.fold<int>(
          0,
          (a, c) => a + (((bricks[c]!.$1['estimate'] as Map?)?['review_min'] as num?)?.toInt() ?? 0),
        ),
        'reasons': ?(moved.isEmpty ? null : moved),
      });
    }
    final w0 = waves.where((w) => w['id'] == 'W0').firstOrNull;
    if (w0 != null) {
      w0['review_min'] = (w0['bricks'] as List).fold<int>(
        0,
        (a, c) => a + (((bricks[c]!.$1['estimate'] as Map?)?['review_min'] as num?)?.toInt() ?? 0),
      );
    }
    // Stale: assignments made for other brick fields than the live plan's.
    final live = _livePlan == null ? bricks : _bricks(_livePlan!);
    for (final e in assignments.entries) {
      final b = live[e.key];
      final a = e.value as Map<String, dynamic>;
      a.remove('stale');
      if (b == null || a['fingerprint'] != _fingerprint(b.$1)) a['stale'] = true;
    }
    final costOf = {
      for (final e in assignments.entries)
        e.key: (((e.value as Map)['estimate'] as Map)['ai_cost_usd'] as num).toDouble(),
    };
    final estimated = _round(costOf.values.fold(0.0, (a, b) => a + b));
    final capNow = capOverride ?? cap;
    final over = estimated > capNow;
    final options = <Map<String, dynamic>>[];
    if (over) {
      // Cheaper routes: the lowest-difficulty bricks, not pinned, one route down.
      final candidates =
          [
            for (final e in assignments.entries)
              if ((e.value as Map)['model']['pin'] == null &&
                  _routeBelow('${(e.value as Map)['model']['route']}') != null)
                e.key,
          ]..sort(
            (a, b) => ((assignments[a] as Map)['difficulty']['score'] as int).compareTo(
              (assignments[b] as Map)['difficulty']['score'] as int,
            ),
          );
      var est = estimated;
      final changes = <Map<String, dynamic>>[];
      for (final c in candidates) {
        if (est <= capNow) break;
        final a = assignments[c] as Map;
        final from = '${a['model']['route']}';
        final risk = '${bricks[c]!.$1['risk']}';
        final to = _routeBelow(from)!;
        if (to == 'fast' && (risk == 'high' || risk == 'critical')) continue;
        final turns = (a['estimate']['ai_turns'] as int);
        final saves = _round(turns * (_turnUsd[from]! - _turnUsd[to]!));
        est = _round(est - saves);
        changes.add({
          'brick': c,
          'from': {'route': from, 'model': fakeRouteModels[from]},
          'to': {'route': to, 'model': fakeRouteModels[to]},
          'saves_usd': saves,
        });
      }
      if (changes.isNotEmpty) {
        options.add({
          'id': 'O1',
          'kind': 'cheaper_routes',
          'summary': 'Move ${changes.length} low-difficulty bricks one route down',
          'estimated_usd': est,
          'saves_usd': _round(estimated - est),
          'within_cap': est <= capNow,
          'cap_usd': null,
          'defer': <String>[],
          'changes': changes,
        });
      }
      final raised = (estimated + 0.999).floorToDouble();
      options.add({
        'id': 'O${options.length + 1}',
        'kind': 'raise_cap',
        'summary': 'Raise the cap to \$${raised.toStringAsFixed(0)}',
        'estimated_usd': estimated,
        'saves_usd': 0,
        'within_cap': true,
        'cap_usd': raised,
        'defer': <String>[],
        'changes': <Object>[],
      });
    }
    final n = assignments.length;
    final meta = plan['meta'] as Map;
    final cycles = plan['cycles'] as List? ?? const [];
    return {
      'mimar_plus': 1,
      'meta': {
        'rev': rev,
        'parent_rev': parent ?? (rev > 1 ? rev - 1 : null),
        'plan_rev': meta['rev'],
        'request': meta['request'],
        'state': sendBack != null ? 'sent_back' : (unassignable.isEmpty ? 'ready' : 'needs_input'),
        'cause': cause,
        'assigner': {
          'role': 'muwazzi@1',
          'model': cause['kind'] == 'assign' ? fakeRouteModels['smart'] : null,
          'reviewed': cause['kind'] == 'assign',
          'input_tokens': cause['kind'] == 'assign' ? 6200 : 0,
          'output_tokens': cause['kind'] == 'assign' ? 900 : 0,
          'cost_usd': cause['kind'] == 'assign' ? 0.05 : 0.0,
          'error': null,
        },
        'created_unix': 1766400000 + rev * 60,
      },
      'coordinator': {
        'role': 'munassiq@1',
        'route': 'balanced',
        'resolved': fakeRouteModels['balanced'],
        'reason': 'S-size plan: $n bricks in ${waves.length} waves',
      },
      'budget': {
        'ai_cost_usd_cap': capNow,
        'cap_source': capOverride != null ? 'option' : 'project',
        'estimated_usd': estimated,
        'complete': true,
        'unpriced': <String>[],
        'per_brick_cap_usd': perBrickCap,
        'over_brick_cap': [
          for (final e in costOf.entries)
            if (e.value > perBrickCap) e.key,
        ],
        'max_parallel_agents': 4,
        'review_min': [
          for (final c in assignments.keys) ((bricks[c]!.$1['estimate'] as Map?)?['review_min'] as num?)?.toInt() ?? 0,
        ].fold(0, (a, b) => a + b),
        'review_capacity_min': cycles.isEmpty ? null : (cycles.first as Map)['review_capacity_min'],
        'over': over,
        'options': options,
      },
      'waves': waves,
      'added_dependencies': added,
      'deferred': deferred,
      'assignments': assignments,
      'requirements': {
        'isolation': 'host',
        'isolation_reason': "the project's setting",
        'runtimes': {'rust': '1.92', 'node': '22'},
        'system_tools': ['git', 'cargo', 'pnpm'],
        'hiraf': {for (final a in assignments.values) ...((a as Map)['hiraf'] as List).cast<String>()}.toList()..sort(),
        'mcp_servers': {for (final a in assignments.values) ...((a as Map)['mcp'] as List).cast<String>()}.toList(),
        'connections': {for (final a in assignments.values) ...((a as Map)['connections'] as List).cast<String>()}
            .toList(),
        'to_connect': {for (final a in assignments.values) ...((a as Map)['connections'] as List).cast<String>()}
            .toList(),
        'services': ['postgres'],
        'ports': [5432],
      },
      'unassignable': unassignable,
      'send_back': sendBack == null ? null : {'to': 'plan', 'reason': sendBack},
      'warnings': [
        for (final e in assignments.entries)
          for (final r in ((e.value as Map)['model']['reasons'] as List))
            if ('$r'.contains('risk floor')) '${e.key}: $r',
      ],
    };
  }

  List<String> _staleCodes(Map<String, dynamic>? p) {
    if (p == null) return const [];
    final assignments = (p['assignments'] as Map).cast<String, dynamic>();
    final live = _livePlan == null ? const <String, (Map<String, dynamic>, String)>{} : _bricks(_livePlan!);
    final unassignable = {for (final u in p['unassignable'] as List) '${(u as Map)['brick']}'};
    return [
      for (final e in assignments.entries)
        if ((e.value as Map)['stale'] == true) e.key,
      for (final c in live.keys)
        if (!assignments.containsKey(c) && !unassignable.contains(c) && !(p['deferred'] as List).contains(c)) c,
    ];
  }

  Map<String, dynamic> _assignmentMsg(Object? req, Map<String, dynamic>? p, {bool dryRun = false}) {
    final staleCodes = _staleCodes(p);
    return {
      'type': 'assignment',
      'req': req,
      'rev': dryRun ? null : p?['meta']['rev'],
      'plan_rev': p?['meta']['plan_rev'],
      'live_plan_rev': planning.liveRev,
      'state': p?['meta']['state'] ?? 'ready',
      'dry_run': dryRun,
      'gate': gate?['status'] ?? 'none',
      'stale': staleCodes,
      'mimar_plus': p,
    };
  }

  Map<String, dynamic> _gateMsg(Object? req) {
    final p = _current;
    final g =
        gate ??
        {
          'gate': 'G2',
          'request': p?['meta']['request'] ?? '',
          'rev': null,
          'plan_rev': null,
          'status': 'none',
          'auto': false,
          'decisions': <Object>[],
        };
    return {'type': 'assign_gate', 'req': req, ...g, 'blocked': _blocked(p)};
  }

  /// Why `approve` would be refused now.
  List<String> _blocked(Map<String, dynamic>? p) {
    if (p == null) return const ['nothing is assigned yet'];
    final unassignable = p['unassignable'] as List;
    final stale = _staleCodes(p);
    return [
      if (unassignable.isNotEmpty)
        '${unassignable.length} brick${unassignable.length == 1 ? '' : 's'} can\'t be assigned',
      if (stale.isNotEmpty) '${stale.length} brick${stale.length == 1 ? ' is' : 's are'} stale: ${stale.join(', ')}',
      if (p['meta']['plan_rev'] != planning.liveRev)
        'the plan is at rev ${planning.liveRev}; this was made for rev ${p['meta']['plan_rev']}',
    ];
  }

  Map<String, dynamic> _stalePayload(Object? req) {
    final p = _current;
    final live = _livePlan == null ? const <String, (Map<String, dynamic>, String)>{} : _bricks(_livePlan!);
    final assignments = (p?['assignments'] as Map?)?.cast<String, dynamic>() ?? const {};
    return {
      'type': 'assign_stale',
      'req': req,
      'rev': p?['meta']['rev'],
      'plan_rev': p?['meta']['plan_rev'],
      'live_plan_rev': planning.liveRev,
      'items': [
        for (final c in _staleCodes(p))
          {
            'brick': c,
            'reasons': [
              if (!assignments.containsKey(c)) 'new' else if (live.containsKey(c)) 'changed: title' else 'removed',
            ],
          },
      ],
      'removed': [
        for (final c in assignments.keys)
          if (!live.containsKey(c)) c,
      ],
    };
  }

  /// Saves [next] as the new current revision and answers `assign_edited`.
  Map<String, dynamic> _saved(Object? req, Map<String, dynamic> prev, Map<String, dynamic> next) {
    revisions.add(next);
    final rev = next['meta']['rev'];
    record('assign.revision_created', {
      'rev': rev,
      'parent_rev': prev['meta']['rev'],
      'plan_rev': next['meta']['plan_rev'],
      'request': next['meta']['request'],
      'state': next['meta']['state'],
      'cause': next['meta']['cause'],
      'estimated_usd': next['budget']['estimated_usd'],
    });
    // A new revision opens G2 again.
    if (gate != null && gate!['status'] == 'awaiting') gate!['rev'] = rev;
    return {
      'type': 'assign_edited',
      'req': req,
      'rev': rev,
      'parent_rev': prev['meta']['rev'],
      'state': next['meta']['state'],
      'cause': next['meta']['cause'],
      'diff': fakeAssignDiff(prev, next),
      'budget': next['budget'],
    };
  }

  /// The plan [p] was assigned from.
  Map<String, dynamic>? _planOf(Map<String, dynamic> p) =>
      planning.revisions.where((r) => r['meta']['rev'] == p['meta']['plan_rev']).firstOrNull ?? _livePlan;

  Map<String, String> _pins(Map<String, dynamic> p) => {
    for (final e in (p['assignments'] as Map).entries)
      if ((e.value as Map)['model']['pin'] != null) '${e.key}': '${(e.value as Map)['model']['pin']}',
  };

  /// A new revision of the current MIMAR+ where only [code] is assigned again (with [pins]).
  Map<String, dynamic>? _rebuild(
    Map<String, dynamic> cur, {
    required Map<String, dynamic> cause,
    Set<String> again = const {},
    Map<String, String>? pins,
    List<String>? deferred,
    double? capOverride,
    Map<String, dynamic>? plan,
  }) {
    final from = plan ?? _planOf(cur);
    if (from == null) return null;
    final keep = {
      for (final e in (cur['assignments'] as Map).entries)
        if (!again.contains(e.key)) '${e.key}': _copy((e.value as Map).cast<String, dynamic>()),
    };
    final capNow = (cur['budget'] as Map)['cap_source'] == 'option'
        ? (cur['budget']['ai_cost_usd_cap'] as num).toDouble()
        : null;
    return _build(
      from,
      keep: keep,
      pins: pins ?? _pins(cur),
      rev: (cur['meta']['rev'] as int) + 1,
      parent: cur['meta']['rev'] as int,
      cause: cause,
      deferred: deferred ?? [for (final d in cur['deferred'] as List) '$d'],
      capOverride: capOverride ?? capNow,
    );
  }

  Map<String, dynamic>? _checkBase(Object? req, Map<String, dynamic> f) {
    final base = f['base_rev'];
    if (base != null && base != currentRev) {
      return _error(req, 'MIMAR+ is at rev $currentRev, not $base', 'conflict');
    }
    return null;
  }

  /// An assigner run: progress, then MIMAR+ and G2 open.
  Future<void> _run(Object? req, {required bool replan}) async {
    _running = true;
    try {
      emit({'type': 'stage_started', 'run': 'run-assign', 'stage': 'assign'});
      const steps = ['Scoring difficulty', 'Choosing models', 'Computing waves', 'Checking the budget'];
      for (final (i, m) in steps.indexed) {
        emit({
          'type': 'stage_progress',
          'run': 'run-assign',
          'stage': 'assign',
          'step': i + 1,
          'total': 4,
          'message': m,
        });
        if (i == 0 && runGate != null) await runGate!.future;
        if (stepDelay > Duration.zero) await Future<void>.delayed(stepDelay);
      }
      final live = _livePlan!;
      final cur = _current;
      Map<String, dynamic>? next;
      if (cur == null) {
        next = _build(live, keep: const {}, pins: const {}, rev: 1, cause: _cause('assign', 'Assigned the plan'));
      } else {
        final stale = _staleCodes(cur).toSet();
        if (stale.isNotEmpty || cur['meta']['plan_rev'] != planning.liveRev || sendBack != null) {
          next = _rebuild(
            cur,
            cause: _cause('assign', 'Assigned ${stale.length} stale bricks'),
            again: stale,
            plan: live,
          );
        }
      }
      if (next != null) {
        revisions.add(next);
        for (final c in (next['assignments'] as Map).keys) {
          final a = next['assignments'][c] as Map;
          if (cur == null || jsonEncode(cur['assignments'][c]) != jsonEncode(a)) {
            record('assign.brick.assigned', {
              'brick': c,
              'rev': next['meta']['rev'],
              'route': a['model']['route'],
              'model': a['model']['resolved'],
              'score': a['difficulty']['score'],
              'why': (a['model']['reasons'] as List).join('; '),
            });
          }
        }
        record('assign.revision_created', {
          'rev': next['meta']['rev'],
          'parent_rev': next['meta']['parent_rev'],
          'plan_rev': next['meta']['plan_rev'],
          'request': next['meta']['request'],
          'state': next['meta']['state'],
          'cause': next['meta']['cause'],
          'estimated_usd': next['budget']['estimated_usd'],
        });
      }
      final p = _current!;
      final unassignable = p['unassignable'] as List;
      final outcome = sendBack != null ? 'send_back' : (unassignable.isEmpty ? 'done' : 'needs_input');
      emit({
        'type': 'stage_finished',
        'run': 'run-assign',
        'stage': 'assign',
        'outcome': outcome,
        'artifacts': ['.nasaq/plans/mimar-plus.yaml'],
        'questions': [for (final u in unassignable) '${(u as Map)['brick']}: ${u['reason']}'],
      });
      gate = {
        'gate': 'G2',
        'request': p['meta']['request'],
        'rev': p['meta']['rev'],
        'plan_rev': p['meta']['plan_rev'],
        'status': outcome == 'send_back' ? 'sent_back' : 'awaiting',
        'auto': false,
        'decisions': gate?['decisions'] ?? <Map<String, dynamic>>[],
      };
      emit(_assignmentMsg(req, p));
      emit(_gateMsg(req));
      if (outcome == 'send_back') {
        record('assign.send_back', {'reason': sendBack});
        if (replan) {
          final r = planning.answer('plan_request', {
            'request': p['meta']['request'],
            'clarification': 'skip',
            'feedback': sendBack,
          }, req);
          if (r != null) emit(r);
        }
      }
    } finally {
      _running = false;
    }
  }

  /// The engine's answer to assignment command [cmd], or null when it isn't one.
  Map<String, dynamic>? answer(String cmd, Map<String, Object?> fields, Object? req) {
    final f = (jsonDecode(jsonEncode(fields)) as Map).cast<String, dynamic>();
    const cmds = {
      'assign_plan',
      'get_assignment',
      'list_assign_revisions',
      'diff_assignment',
      'pin_assign_model',
      'unpin_assign_model',
      'reassign_brick',
      'choose_assign_option',
      'list_assign_stale',
      'get_assign_gate',
      'decide_assign_gate',
    };
    if (!cmds.contains(cmd)) return null;
    last[cmd] = f;
    final cur = _current;
    switch (cmd) {
      case 'assign_plan':
        final live = _livePlan;
        if (live == null) return _error(req, 'there is no live plan to assign');
        final request = '${live['meta']['request']}';
        if (planning.gates[request]?['status'] != 'approved') {
          return _error(req, 'G1 hasn\'t approved the plan for $request yet');
        }
        if (f['dry_run'] == true) {
          final p = cur == null
              ? _build(live, keep: const {}, pins: const {}, rev: 1, cause: _cause('assign', 'Dry run'))
              : _rebuild(cur, cause: _cause('assign', 'Dry run'), again: _staleCodes(cur).toSet(), plan: live);
          return _assignmentMsg(req, p, dryRun: true);
        }
        if (_running) return _error(req, 'the assigner is already running', 'busy');
        _running = true;
        Future(() => _run(req, replan: f['replan'] != false));
        return {'type': 'ok', 'req': req, 'run': 'run-assign'};
      case 'get_assignment':
        final rev = f['rev'] as int?;
        final p = rev == null ? cur : revisions.where((r) => r['meta']['rev'] == rev).firstOrNull;
        if (rev != null && p == null) return _error(req, 'no assignment revision $rev');
        final brick = f['brick'] as String?;
        if (brick != null) {
          final live = _livePlan == null ? const <String, (Map<String, dynamic>, String)>{} : _bricks(_livePlan!);
          final a = (p?['assignments'] as Map?)?[brick];
          final wave = (p?['waves'] as List? ?? const [])
              .where((w) => ((w as Map)['bricks'] as List).contains(brick))
              .firstOrNull;
          final stale = _staleCodes(p).contains(brick);
          return {
            'type': 'brick_assignment',
            'req': req,
            'rev': p?['meta']['rev'],
            'brick': brick,
            'title': live[brick]?.$1['title'] ?? '',
            'status': live[brick]?.$1['status'] ?? '',
            'wave': (wave as Map?)?['id'],
            'assignment': a,
            'stale': stale,
            'stale_reasons': stale ? [a == null ? 'new' : 'changed: title'] : <String>[],
            'unassignable': [
              for (final u in p?['unassignable'] as List? ?? const [])
                if ((u as Map)['brick'] == brick) u,
            ],
          };
        }
        return _assignmentMsg(req, p);
      case 'list_assign_revisions':
        return {
          'type': 'assign_revisions',
          'req': req,
          'current_rev': currentRev,
          'items': [
            for (final r in revisions.reversed)
              {
                'rev': r['meta']['rev'],
                'parent_rev': r['meta']['parent_rev'],
                'plan_rev': r['meta']['plan_rev'],
                'request': r['meta']['request'],
                'state': r['meta']['state'],
                'cause': r['meta']['cause'],
                'estimated_usd': r['budget']['estimated_usd'],
                'bricks': (r['assignments'] as Map).length,
                'created_unix': r['meta']['created_unix'],
                'current': r['meta']['rev'] == currentRev,
              },
          ],
        };
      case 'diff_assignment':
        final a = revisions.where((r) => r['meta']['rev'] == f['from']).firstOrNull;
        final b = revisions.where((r) => r['meta']['rev'] == f['to']).firstOrNull;
        if (a == null || b == null) return _error(req, 'no such assignment revision');
        return {'type': 'assign_diff', 'req': req, ...fakeAssignDiff(a, b)};
      case 'pin_assign_model' || 'unpin_assign_model' || 'reassign_brick':
        if (cur == null) return _error(req, 'nothing is assigned yet');
        final conflict = _checkBase(req, f);
        if (conflict != null) return conflict;
        final brick = '${f['brick']}';
        final plan = _planOf(cur)!;
        final known = _bricks(plan).containsKey(brick) || _bricks(_livePlan!).containsKey(brick);
        if (!known) return _error(req, 'no brick `$brick` in the plan');
        final pins = _pins(cur);
        late final Map<String, dynamic> cause;
        if (cmd == 'pin_assign_model') {
          final binding = '${f['binding']}';
          final ok =
              binding == 'human' ||
              (binding.startsWith('route:') && fakeRouteModels.containsKey(binding.substring(6))) ||
              fakePool.contains(binding);
          if (!ok) return _error(req, '`$binding` isn\'t in the model pool', 'not_allowed');
          pins[brick] = binding;
          cause = _cause('pin', 'Pinned $brick to $binding', by: 'user:local');
          record('assign.brick.pinned', {
            'brick': brick,
            'rev': currentRev! + 1,
            'binding': binding,
            'by': 'user:local',
          });
        } else if (cmd == 'unpin_assign_model') {
          pins.remove(brick);
          cause = _cause('unpin', 'Unpinned $brick', by: 'user:local');
          record('assign.brick.unpinned', {
            'brick': brick,
            'rev': currentRev! + 1,
            'binding': null,
            'by': 'user:local',
          });
        } else {
          cause = _cause('reassign', 'Assigned $brick again', by: 'user:local');
        }
        // Re-assignment uses the live plan's brick.
        final next = _rebuild(cur, cause: cause, again: {brick}, pins: pins, plan: _livePlan);
        if (next == null) return _error(req, 'no plan to assign from');
        // Only this brick changes; MIMAR+ is for the live plan once nothing is stale.
        if (_staleCodes(next).isNotEmpty) next['meta']['plan_rev'] = cur['meta']['plan_rev'];
        final rev = next['meta']['rev'];
        final a = (next['assignments'] as Map)[brick] as Map?;
        if (a != null) {
          record('assign.brick.assigned', {
            'brick': brick,
            'rev': rev,
            'route': a['model']['route'],
            'model': a['model']['resolved'],
            'score': a['difficulty']['score'],
            'why': (a['model']['reasons'] as List).join('; '),
          });
        }
        return _saved(req, cur, next);
      case 'choose_assign_option':
        if (cur == null) return _error(req, 'nothing is assigned yet');
        final conflict = _checkBase(req, f);
        if (conflict != null) return conflict;
        final o =
            ((cur['budget'] as Map)['options'] as List).where((x) => (x as Map)['id'] == f['option']).firstOrNull
                as Map?;
        if (o == null) return _error(req, 'no budget option `${f['option']}`');
        final pins = _pins(cur);
        for (final c in o['changes'] as List) {
          pins['${(c as Map)['brick']}'] = 'route:${c['to']['route']}';
        }
        final next = _rebuild(
          cur,
          cause: _cause('option', '${o['id']}: ${o['summary']}', by: 'user:local'),
          again: {for (final c in o['changes'] as List) '${(c as Map)['brick']}'},
          pins: pins,
          deferred: [for (final d in cur['deferred'] as List) '$d', for (final d in o['defer'] as List) '$d'],
          capOverride: (o['cap_usd'] as num?)?.toDouble(),
        )!;
        return _saved(req, cur, next);
      case 'list_assign_stale':
        return _stalePayload(req);
      case 'get_assign_gate':
        return _gateMsg(req);
      case 'decide_assign_gate':
        final request = '${gate?['request'] ?? cur?['meta']['request'] ?? ''}';
        if (agentDecider) {
          return _error(req, 'agent:ci-bot submitted $request, so it cannot decide G2 on it', 'not_allowed');
        }
        final g = gate;
        if (g == null || g['status'] != 'awaiting') return _error(req, 'G2 is not waiting');
        final decision = '${f['decision']}';
        if (decision == 'send_back' && '${f['comment'] ?? ''}'.isEmpty) {
          return _error(req, '`send_back` needs a comment');
        }
        if (decision == 'approve_with_edits') {
          final edits = (f['edits'] as Map?)?.cast<String, dynamic>() ?? const {};
          final pins = _pins(cur!);
          final pinEdits = (edits['pins'] as Map?)?.cast<String, dynamic>() ?? const {};
          for (final e in pinEdits.entries) {
            if (e.value == null) {
              pins.remove(e.key);
            } else {
              pins[e.key] = '${e.value}';
            }
          }
          final o =
              ((cur['budget'] as Map)['options'] as List).where((x) => (x as Map)['id'] == edits['option']).firstOrNull
                  as Map?;
          for (final c in o?['changes'] as List? ?? const []) {
            pins['${(c as Map)['brick']}'] = 'route:${c['to']['route']}';
          }
          final next = _rebuild(
            cur,
            cause: _cause('gate_edit', 'Edits at G2', by: 'user:local'),
            again: {...pinEdits.keys, for (final c in o?['changes'] as List? ?? const []) '${(c as Map)['brick']}'},
            pins: pins,
            deferred: [
              for (final d in cur['deferred'] as List) '$d',
              for (final d in o?['defer'] as List? ?? const []) '$d',
            ],
            capOverride: (o?['cap_usd'] as num?)?.toDouble(),
          )!;
          next['meta']['plan_rev'] = cur['meta']['plan_rev'];
          _saved(req, cur, next);
        }
        final blocked = _blocked(_current);
        if ((decision == 'approve' || decision == 'approve_with_edits') && blocked.isNotEmpty) {
          return _error(req, 'G2 can\'t be approved: ${blocked.join('; ')}');
        }
        g['status'] = switch (decision) {
          'approve' || 'approve_with_edits' => 'approved',
          'send_back' => 'sent_back',
          _ => 'cancelled',
        };
        g['rev'] = currentRev;
        (g['decisions'] as List).add({
          'decision': decision,
          'rev': currentRev,
          'by': 'user:local',
          'comment': f['comment'] ?? '',
          'unix': 1766400900,
        });
        record('gate.decided', {
          'gate': 'G2',
          'request': request,
          'assign_rev': currentRev,
          'plan_rev': _current?['meta']['plan_rev'],
          'decision': decision,
          'by': 'user:local',
          'comment': f['comment'] ?? '',
        });
        if (decision == 'send_back' && f['replan'] != false) {
          Future(() {
            final r = planning.answer('plan_request', {
              'request': request,
              'clarification': 'skip',
              'feedback': f['comment'],
            }, req);
            if (r != null) emit(r);
          });
        }
        return _gateMsg(req);
    }
    return null;
  }
}
