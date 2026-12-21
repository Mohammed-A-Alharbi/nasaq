// The planning side of the fake engine: a MIMAR plan with revisions, questions, proposals and
// G1 in memory, answered like `nasaq serve --stdio` answers the planning commands (engine-protocol.md
// § Planning). Shared by `tool/fake_engine.dart` and the desktop tests (`test/fake_plan.dart`), so
// it uses only `dart:` libraries and speaks JSON.

import 'dart:async';
import 'dart:convert';

/// Sends one protocol message.
typedef FakeEmit = void Function(Map<String, dynamic> message);

/// Records one event in the log.
typedef FakeRecord = void Function(String kind, Map<String, dynamic> payload);

Map<String, dynamic> _error(Object? req, String message, [String code = 'failed']) => {
  'type': 'error',
  'req': req,
  'code': code,
  'message': message,
};

Map<String, dynamic> _ok(Object? req) => {'type': 'ok', 'req': req};

/// A brick as the engine sends it.
Map<String, dynamic> fakeBrick(
  String id,
  String title, {
  String kind = 'code',
  String risk = 'low',
  Object gate = 'none',
  int review = 15,
  int turns = 20,
  List<String> dependsOn = const [],
  List<String> touches = const ['src/'],
  List<Map<String, dynamic>>? acceptance,
  String status = 'ready',
  String? reason,
}) => {
  'id': id,
  'type': 'brick',
  'title': title,
  'status': status,
  'superseded_reason': ?reason,
  'kind': kind,
  'deliverable': 'Deliverable of $title',
  'acceptance':
      acceptance ??
      [
        {'text': '$title works', 'check': 'cargo test -p shop $id'},
      ],
  'context': {
    'files': ['src/lib.rs'],
    'sources': ['SRC1'],
    'contracts': ['openapi/keys.yaml'],
    'notes': 'Follow the pattern in src/limits.rs',
  },
  'touches': touches,
  'depends_on': dependsOn,
  'hints': {'needs': <String>[], 'suggested_role': 'implementer'},
  'risk': risk,
  'human_gate': gate,
  'estimate': {'ai_turns': turns, 'review_min': review, 'human_hours': 0, 'confidence': 'medium'},
  'children': <Map<String, dynamic>>[],
};

/// A realistic plan for "Add spend caps per API key with a warning at 80%": Asas (pillar 0) with
/// two bricks, pillar 1 with two features, three stories and five bricks (one superseded, one at
/// high risk over 60 review minutes, one acceptance item without a check).
Map<String, dynamic> fakePlanJson({int rev = 1, int? parent, String request = 'REQ-0001', String cause = 'planner'}) =>
    {
      'mimar': 1,
      'meta': {
        'rev': rev,
        'parent_rev': parent,
        'request': request,
        'mode': 'mufassal',
        'state': 'valid',
        'planner': {
          'role': 'mukhattit@1',
          'model': 'anthropic:claude-opus-5-5',
          'input_tokens': 12000,
          'output_tokens': 3400,
          'cost_usd': 0.21,
          'calls': 3,
        },
        'validator': {'errors': 0, 'warnings': 2},
        'cause': {
          'kind': cause,
          'by': cause == 'planner' ? 'role:mukhattit' : 'user:local',
          'summary': 'First plan',
          'proposal': null,
        },
        'created_unix': 1766300000 + rev,
      },
      'project': {
        'title': 'Spend caps per API key',
        'vision': 'Teams never overspend: every key has a cap and a warning before it.',
        'outcomes': [
          {'id': 'O1', 'text': 'No key spends past its cap', 'metric': 'overspend events = 0'},
        ],
        'constraints': ['Billing stays in the existing service'],
        'non_goals': ['Invoices'],
        'assumptions': ['Caps are monthly (Q1 skipped)'],
        'open_questions': ['Should admins override a cap?'],
        'sources': [
          {'id': 'SRC1', 'path': '.nasaq/requests/REQ-0001/sources/spec.pdf', 'gives': 'the spend rules'},
        ],
        'risks': [
          {'text': 'Billing data is shared', 'mitigation': 'Read-only access from the limits service'},
        ],
      },
      'cycles': [
        {
          'id': 'C1',
          'goal': 'Caps enforced',
          'review_capacity_min': 600,
          'bricks': ['0.1.1.1', '1.1.1.1'],
        },
      ],
      'tree': [
        {
          'id': '0',
          'type': 'pillar',
          'title': 'Asas',
          'status': 'ready',
          'asas': true,
          'outcomes': <String>[],
          'children': [
            {
              'id': '0.1',
              'type': 'feature',
              'title': 'Project ground',
              'status': 'ready',
              'priority': 'must',
              'value': 'Shared rules for every brick',
              'children': [
                {
                  'id': '0.1.1',
                  'type': 'story',
                  'title': 'Conventions in place',
                  'status': 'ready',
                  'statement': 'To enable consistent work, the project needs written rules.',
                  'acceptance': [
                    {'text': 'Given NASAQ.md, when a brick runs, then it follows it'},
                  ],
                  'children': [
                    fakeBrick('0.1.1.1', 'Write NASAQ.md', kind: 'doc', gate: 'review', review: 10, turns: 8),
                    fakeBrick('0.1.1.2', 'Limits API contract', kind: 'design', gate: 'review', review: 15, turns: 10),
                  ],
                },
              ],
            },
          ],
        },
        {
          'id': '1',
          'type': 'pillar',
          'title': 'Spend caps',
          'status': 'ready',
          'outcomes': ['O1'],
          'children': [
            {
              'id': '1.1',
              'type': 'feature',
              'title': 'Cap per key',
              'status': 'ready',
              'priority': 'must',
              'value': 'Stops overspend',
              'children': [
                {
                  'id': '1.1.1',
                  'type': 'story',
                  'title': 'Owner sets a cap',
                  'status': 'ready',
                  'statement': 'As an owner I set a monthly cap on a key.',
                  'acceptance': [
                    {'text': 'Given a key, when I set 100, then calls stop at 100', 'check': 'pnpm test caps'},
                  ],
                  'children': [
                    fakeBrick(
                      '1.1.1.1',
                      'Caps table and migration',
                      kind: 'data',
                      risk: 'medium',
                      gate: 'review',
                      review: 20,
                      turns: 25,
                    ),
                    fakeBrick(
                      '1.1.1.2',
                      'Enforce the cap in the gateway',
                      risk: 'medium',
                      gate: 'review',
                      dependsOn: ['1.1.1.1'],
                      review: 30,
                      turns: 40,
                    ),
                    fakeBrick(
                      '1.1.1.3',
                      'Old cap check',
                      status: 'superseded',
                      reason: 'Folded into 1.1.1.2',
                      review: 5,
                      turns: 5,
                    ),
                  ],
                },
                {
                  'id': '1.1.2',
                  'type': 'story',
                  'title': 'Billing reads the caps',
                  'status': 'ready',
                  'statement': 'To enable invoices later, billing needs the caps.',
                  'children': [
                    fakeBrick(
                      '1.1.2.1',
                      'Billing sync',
                      kind: 'infra',
                      risk: 'high',
                      gate: ['approve_before', 'review'],
                      review: 70,
                      turns: 60,
                      dependsOn: ['1.1.1.1'],
                    ),
                  ],
                },
              ],
            },
            {
              'id': '1.2',
              'type': 'feature',
              'title': 'Warning at 80%',
              'status': 'ready',
              'priority': 'should',
              'value': 'Owners act before the cap',
              'children': [
                {
                  'id': '1.2.1',
                  'type': 'story',
                  'title': 'Owner is warned',
                  'status': 'ready',
                  'statement': 'As an owner I get a warning at 80%.',
                  'children': [
                    fakeBrick(
                      '1.2.1.1',
                      'Warning email',
                      dependsOn: ['1.1.1.2'],
                      acceptance: [
                        {'text': 'An email goes out at 80%'},
                      ],
                    ),
                  ],
                },
              ],
            },
          ],
        },
      ],
    };

/// The validator's findings on [plan], like `nasaq-mimar` for the rules these fakes can break:
/// E04 (unknown dependency), E06 (brick without deliverable, acceptance, touch set or estimate),
/// E07 (gate under the risk's minimum), W01 (review over 45 minutes; hard over 60) and W03
/// (acceptance without a check).
Map<String, dynamic> fakeValidate(Map<String, dynamic> plan) {
  final findings = <Map<String, dynamic>>[];
  final nodes = <Map<String, dynamic>>[];
  void walk(List list) {
    for (final n in list.cast<Map<String, dynamic>>()) {
      nodes.add(n);
      walk(n['children'] as List? ?? const []);
    }
  }

  walk(plan['tree'] as List);
  final codes = {for (final n in nodes) n['id']};
  for (final n in nodes) {
    if (n['type'] != 'brick' || n['status'] == 'superseded') continue;
    final id = n['id'] as String;
    final acc = (n['acceptance'] as List? ?? const []).cast<Map>();
    final est = (n['estimate'] as Map? ?? const {});
    if ('${n['deliverable'] ?? ''}'.isEmpty ||
        acc.isEmpty ||
        (n['touches'] as List? ?? const []).isEmpty ||
        est.isEmpty) {
      findings.add({
        'rule': 'E06',
        'severity': 'error',
        'node': id,
        'message': 'a brick needs a deliverable, acceptance, a touch set and an estimate',
      });
    }
    for (final d in (n['depends_on'] as List? ?? const [])) {
      if (!codes.contains(d)) {
        findings.add({
          'rule': 'E04',
          'severity': 'error',
          'node': id,
          'message': 'depends on $d, which does not exist',
        });
      }
    }
    final gates = n['human_gate'] is List ? (n['human_gate'] as List).cast<String>() : ['${n['human_gate']}'];
    final risk = n['risk'];
    final needs = switch (risk) {
      'medium' => ['review'],
      'high' => ['approve_before', 'review'],
      'critical' => ['approve_before', 'approve_after'],
      _ => const <String>[],
    };
    if (!needs.every(gates.contains)) {
      findings.add({
        'rule': 'E07',
        'severity': 'error',
        'node': id,
        'message': 'a $risk-risk brick needs ${needs.join(' + ')}',
      });
    }
    final review = est['review_min'];
    if (review is num && review > 45) {
      findings.add({
        'rule': 'W01',
        'severity': 'warning',
        'node': id,
        'message': '$review review minutes is more than 45',
        if (review > 60) 'hard': true,
      });
    }
    if (acc.any((a) => a['check'] == null)) {
      findings.add({'rule': 'W03', 'severity': 'warning', 'node': id, 'message': 'an acceptance item has no check'});
    }
  }
  findings.sort(
    (a, b) => '${a['severity'] == 'error' ? 0 : 1}${a['rule']}${a['node']}'.compareTo(
      '${b['severity'] == 'error' ? 0 : 1}${b['rule']}${b['node']}',
    ),
  );
  return {
    'errors': findings.where((f) => f['severity'] == 'error').length,
    'warnings': findings.where((f) => f['severity'] == 'warning').length,
    'findings': findings,
  };
}

Map<String, dynamic> _copy(Map<String, dynamic> m) => (jsonDecode(jsonEncode(m)) as Map).cast<String, dynamic>();

/// Every node of [plan] by code, with its parent's code (null for a pillar).
Map<String, (Map<String, dynamic>, String?)> _index(Map<String, dynamic> plan) {
  final out = <String, (Map<String, dynamic>, String?)>{};
  void walk(List list, String? parent) {
    for (final n in list.cast<Map<String, dynamic>>()) {
      out[n['id'] as String] = (n, parent);
      walk(n['children'] as List? ?? const [], n['id'] as String);
    }
  }

  walk(plan['tree'] as List, null);
  return out;
}

/// The diff between two plans, as `plan_diff` sends it.
Map<String, dynamic> fakeDiff(Map<String, dynamic> a, Map<String, dynamic> b, {int? from, int? to}) {
  final ia = _index(a), ib = _index(b);
  final added = <Map<String, dynamic>>[], changed = <Map<String, dynamic>>[], moved = <Map<String, dynamic>>[];
  final superseded = <Map<String, dynamic>>[];
  for (final e in ib.entries) {
    final (nb, pb) = e.value;
    final old = ia[e.key];
    if (old == null) {
      added.add({'code': e.key, 'type': nb['type'], 'title': nb['title'], 'parent': pb});
      continue;
    }
    final (na, pa) = old;
    if (pa != pb) moved.add({'code': e.key, 'from': pa, 'to': pb});
    if (nb['status'] == 'superseded' && na['status'] != 'superseded') {
      superseded.add({'code': e.key, 'reason': nb['superseded_reason'] ?? ''});
      continue;
    }
    final fields = <Map<String, dynamic>>[];
    for (final k in {...na.keys, ...nb.keys}) {
      if (k == 'children' || k == 'moved_from') continue;
      if (jsonEncode(na[k]) != jsonEncode(nb[k])) fields.add({'field': k, 'from': na[k], 'to': nb[k]});
    }
    if (fields.isNotEmpty) changed.add({'code': e.key, 'fields': fields});
  }
  final other = <Map<String, dynamic>>[];
  final pa = a['project'] as Map, pb = b['project'] as Map;
  for (final k in {...pa.keys, ...pb.keys}) {
    if (jsonEncode(pa[k]) != jsonEncode(pb[k])) other.add({'field': 'project.$k', 'from': pa[k], 'to': pb[k]});
  }
  return {
    'from': from,
    'to': to,
    'added': added,
    'changed': changed,
    'moved': moved,
    'superseded': superseded,
    'other': other,
  };
}

/// Applies patch [ops] to a copy of [plan]; returns the new plan, or the error of an op that can't apply.
(Map<String, dynamic>?, String?) fakeApply(Map<String, dynamic> plan, List ops) {
  final p = _copy(plan);
  final refs = <String, String>{};
  String resolve(Object? c) {
    final s = '$c';
    return s.startsWith('@') ? (refs[s.substring(1)] ?? s) : s;
  }

  for (final raw in ops) {
    final op = (raw as Map).cast<String, dynamic>();
    final idx = _index(p);
    switch (op['op']) {
      case 'add':
        final parent = op['parent'] == null ? null : resolve(op['parent']);
        final List kids;
        if (parent == null) {
          kids = p['tree'] as List;
        } else {
          final n = idx[parent];
          if (n == null) return (null, 'no node `$parent`');
          kids = (n.$1['children'] ??= <Map<String, dynamic>>[]) as List;
        }
        // Codes are never reused: the next number after every child, superseded ones included.
        final used = [for (final k in kids) int.parse('${(k as Map)['id']}'.split('.').last)];
        final next = (used.isEmpty ? 0 : used.reduce((a, b) => a > b ? a : b)) + 1;
        final code = parent == null ? '$next' : '$parent.$next';
        final node = {
          ...(op['node'] as Map).cast<String, dynamic>(),
          'id': code,
          'status': 'draft',
          'children': <Map<String, dynamic>>[],
        };
        if (node['depends_on'] is List) node['depends_on'] = [for (final d in node['depends_on'] as List) resolve(d)];
        kids.add(node);
        if (op['ref'] != null) refs['${op['ref']}'] = code;
      case 'update':
        final code = resolve(op['code']);
        final set = (op['set'] as Map).cast<String, dynamic>();
        if (code == 'project') {
          (p['project'] as Map).addAll(set);
          continue;
        }
        final n = idx[code];
        if (n == null) return (null, 'no node `$code`');
        for (final e in set.entries) {
          if (e.value == null) {
            n.$1.remove(e.key);
          } else {
            n.$1[e.key] = e.key == 'depends_on' ? [for (final d in e.value as List) resolve(d)] : e.value;
          }
        }
      case 'move':
        final code = resolve(op['code']);
        final to = resolve(op['to']);
        final n = idx[code], target = idx[to];
        if (n == null || target == null) return (null, 'no node `${n == null ? code : to}`');
        final from = n.$2;
        final siblings = from == null ? p['tree'] as List : idx[from]!.$1['children'] as List;
        siblings.removeWhere((x) => (x as Map)['id'] == code);
        n.$1['moved_from'] = from;
        (target.$1['children'] as List).add(n.$1);
      case 'supersede':
        final code = resolve(op['code']);
        final n = idx[code];
        if (n == null) return (null, 'no node `$code`');
        void mark(Map<String, dynamic> x) {
          x['status'] = 'superseded';
          x['superseded_reason'] = op['reason'];
          for (final c in (x['children'] as List? ?? const [])) {
            mark((c as Map).cast<String, dynamic>());
          }
        }

        mark(n.$1);
      default:
        return (null, 'unknown op `${op['op']}`');
    }
  }
  return (p, null);
}

/// The planning commands of the fake engine: one plan with its revisions, questions, proposals and G1, answered
/// like the engine's planning commands, with `stage_*` messages for `plan` and `plan.*` events.
class FakePlanning {
  FakePlanning({required this.emit, required this.record, this.requestStatus});

  /// Where messages and events go.
  FakeEmit emit;
  FakeRecord record;

  /// A request's intake status (`ready`, `failed`…), when known.
  String? Function(String request)? requestStatus;

  /// Every revision's plan object, oldest first (drafts too).
  final revisions = <Map<String, dynamic>>[];
  int? liveRev;

  /// G1 per request.
  final gates = <String, Map<String, dynamic>>{};

  /// The proposals, oldest first.
  final proposals = <Map<String, dynamic>>[];

  /// Questions the planner asks per request on its next run (when clarification is `ask`).
  final questions = <String, List<Map<String, dynamic>>>{};

  /// Why the planner can't start again after *Send back*, when set.
  String? replanError;

  /// The pause between a planner run's steps (none in tests).
  Duration stepDelay = Duration.zero;

  /// Holds a planner run (after its first progress) until it completes.
  Completer<void>? runGate;

  /// The submitter of a request is an agent: deciding G1 gives `not_allowed`.
  bool agentDecider = false;

  /// What was last sent with each planning command.
  final last = <String, Map<String, Object?>>{};

  /// Two revisions of the spend-caps plan, the second live and waiting at G1.
  void seed() {
    revisions.add(fakePlanJson(rev: 1));
    final r2 = fakePlanJson(rev: 2, parent: 1, cause: 'edit');
    ((r2['project'] as Map)['assumptions'] as List).add('Warnings go by email');
    _index(r2)['1.1.1.2']!.$1['title'] = 'Enforce the cap in the API gateway';
    revisions.add(r2);
    liveRev = 2;
    for (final r in revisions) {
      r['meta']['validator'] = {'errors': fakeValidate(r)['errors'], 'warnings': fakeValidate(r)['warnings']};
    }
    gates['REQ-0001'] = {
      'gate': 'G1',
      'request': 'REQ-0001',
      'rev': 2,
      'status': 'awaiting',
      'auto': false,
      'decisions': <Map<String, dynamic>>[],
    };
  }

  Map<String, dynamic>? _rev(int? rev) {
    final want = rev ?? liveRev ?? (revisions.isEmpty ? null : revisions.last['meta']['rev'] as int);
    return revisions.where((r) => r['meta']['rev'] == want).firstOrNull;
  }

  Map<String, dynamic> _planMsg(Object? req, Map<String, dynamic>? p) {
    if (p == null) {
      return {
        'type': 'plan',
        'req': req,
        'rev': null,
        'live_rev': null,
        'state': 'valid',
        'request': '',
        'gate': 'none',
        'plan': null,
        'validation': {'errors': 0, 'warnings': 0, 'findings': <Object>[]},
      };
    }
    final meta = p['meta'] as Map;
    final request = meta['request'] as String;
    return {
      'type': 'plan',
      'req': req,
      'rev': meta['rev'],
      'live_rev': liveRev,
      'state': meta['state'],
      'request': request,
      'gate': gates[request]?['status'] ?? 'none',
      'plan': p,
      'validation': fakeValidate(p),
    };
  }

  Map<String, dynamic> _gateMsg(Object? req, String request) => {
    'type': 'plan_gate',
    'req': req,
    ...gates[request] ??
        {'gate': 'G1', 'request': request, 'rev': null, 'status': 'none', 'auto': false, 'decisions': <Object>[]},
  };

  /// Saves [p] as the next revision (live unless it has errors); returns its number.
  int _save(Map<String, dynamic> p, {required String cause, String summary = '', String? proposal}) {
    final rev =
        (revisions.isEmpty ? 0 : revisions.map((r) => r['meta']['rev'] as int).reduce((a, b) => a > b ? a : b)) + 1;
    final v = fakeValidate(p);
    final draft = (v['errors'] as int) > 0;
    p['meta'] = {
      ...(p['meta'] as Map).cast<String, dynamic>(),
      'rev': rev,
      'parent_rev': liveRev,
      'state': draft ? 'draft' : 'valid',
      'validator': {'errors': v['errors'], 'warnings': v['warnings']},
      'cause': {
        'kind': cause,
        'by': cause == 'planner' ? 'role:mukhattit' : 'user:local',
        'summary': summary,
        'proposal': proposal,
      },
      'created_unix': 1766300000 + rev,
    };
    revisions.add(p);
    if (!draft) liveRev = rev;
    return rev;
  }

  /// A planner run: progress, then questions or a plan with G1 open.
  Future<void> _run(String request, {required bool ask}) async {
    _running = true;
    try {
      await _runSteps(request, ask: ask);
    } finally {
      _running = false;
    }
  }

  bool _running = false;

  Future<void> _runSteps(String request, {required bool ask}) async {
    emit({'type': 'stage_started', 'run': 'run-plan', 'stage': 'plan'});
    emit({
      'type': 'stage_progress',
      'run': 'run-plan',
      'stage': 'plan',
      'step': 1,
      'total': 4,
      'message': 'Reading the request and its sources',
    });
    await runGate?.future;
    if (stepDelay > Duration.zero) {
      for (final (i, m) in const ['Drafting the pillars', 'Writing the bricks', 'Checking the MIMAR rules'].indexed) {
        await Future<void>.delayed(stepDelay);
        emit({'type': 'stage_progress', 'run': 'run-plan', 'stage': 'plan', 'step': i + 2, 'total': 4, 'message': m});
      }
    }
    final qs = questions[request];
    if (ask && qs != null && qs.isNotEmpty) {
      emit({'type': 'plan_questions', 'request': request, 'mode': 'mufassal', 'limit': 5, 'questions': qs});
      emit({
        'type': 'stage_finished',
        'run': 'run-plan',
        'stage': 'plan',
        'outcome': 'needs_input',
        'questions': [for (final q in qs) q['text']],
      });
      return;
    }
    final base = _rev(null);
    final p = base == null ? fakePlanJson(request: request) : _copy(base);
    (p['meta'] as Map)['request'] = request;
    final answered = last['answer_plan_questions'];
    if (answered != null) {
      final skip = answered['skip'];
      for (final q in qs ?? const <Map<String, dynamic>>[]) {
        final skipped =
            skip == true ||
            (skip is List && skip.contains(q['id'])) ||
            !((answered['answers'] as Map?)?.containsKey(q['id']) ?? false);
        if (skipped) ((p['project'] as Map)['assumptions'] as List).add(q['default']);
      }
    }
    final rev = _save(p, cause: 'planner', summary: 'Planned $request');
    record('plan.revision_created', {'rev': rev, 'request': request, 'state': 'valid'});
    gates[request] = {
      'gate': 'G1',
      'request': request,
      'rev': rev,
      'status': 'awaiting',
      'auto': false,
      'decisions': <Object>[],
    };
    emit({
      'type': 'stage_finished',
      'run': 'run-plan',
      'stage': 'plan',
      'outcome': 'done',
      'artifacts': ['.nasaq/plans/mimar.yaml'],
    });
    emit(_planMsg(null, p));
    emit(_gateMsg(null, request));
  }

  Map<String, dynamic> _proposalFor(String instruction, List nodes) {
    final live = _rev(null)!;
    final code = nodes.isEmpty ? '1.1.1.2' : '${nodes.first}';
    final idx = _index(live);
    final target = idx[code];
    final parent = target?.$2;
    final List ops;
    if (nodes.isNotEmpty && target != null && target.$1['type'] == 'brick' && parent != null) {
      final title = target.$1['title'];
      ops = [
        {
          'op': 'add',
          'parent': parent,
          'ref': 'a',
          'node': fakeBrick('', '$title: read path', review: 15, turns: 20)..remove('id'),
        },
        {
          'op': 'add',
          'parent': parent,
          'ref': 'b',
          'node': fakeBrick('', '$title: write path', review: 15, turns: 20, dependsOn: ['@a'])..remove('id'),
        },
        {'op': 'supersede', 'code': code, 'reason': 'Split in two'},
      ];
    } else {
      ops = [
        {
          'op': 'update',
          'code': code,
          'set': {'title': '${target?.$1['title'] ?? 'Project'} (revised)'},
        },
      ];
    }
    final (after, _) = fakeApply(live, ops);
    final id = 'P-${(proposals.length + 1).toString().padLeft(4, '0')}';
    return {
      'id': id,
      'base_rev': liveRev,
      'instruction': instruction,
      'nodes': nodes,
      'status': 'open',
      'rationale': 'The brick is over the review budget; two halves review in one sitting each.',
      'patch': {'patch': 1, 'base_rev': liveRev, 'summary': instruction, 'ops': ops},
      'validation': fakeValidate(after!),
      'diff': fakeDiff(live, after, from: liveRev),
      'model': 'anthropic:claude-opus-5-5',
      'cost_usd': 0.04,
      'created_unix': 1766300500,
    };
  }

  /// The edit `edit_plan`, an accepted proposal and *Approve with edits* share.
  Map<String, dynamic> _edit(Object? req, Map<String, dynamic> patch, {String cause = 'edit', String? proposal}) {
    final base = patch['base_rev'];
    if (base != null && base != liveRev) {
      return _error(req, 'the patch is on rev $base but the live plan is rev $liveRev', 'conflict');
    }
    final live = _rev(null)!;
    final (after, err) = fakeApply(live, patch['ops'] as List);
    if (after == null) return _error(req, err!);
    final before = liveRev;
    final rev = _save(after, cause: cause, summary: '${patch['summary'] ?? ''}', proposal: proposal);
    final v = fakeValidate(after);
    final diff = fakeDiff(live, after, from: before, to: rev);
    record('plan.revision_created', {'rev': rev, 'parent_rev': before, 'state': after['meta']['state']});
    for (final c in diff['changed'] as List) {
      record('plan.node.changed', {'node': c['code'], 'rev': rev});
    }
    for (final a in diff['added'] as List) {
      record('plan.node.added', {'node': a['code'], 'node_type': a['type'], 'rev': rev});
    }
    for (final s in diff['superseded'] as List) {
      record('plan.node.superseded', {'node': s['code'], 'rev': rev});
    }
    return ({
      'type': 'plan_edited',
      'req': req,
      'rev': rev,
      'state': after['meta']['state'],
      'live_rev': liveRev,
      'validation': v,
      'diff': diff,
    });
  }

  /// The engine's answer to a planning command, or null when [c] isn't one.
  Map<String, dynamic>? answer(String cmd, Map<String, Object?> fields, Object? req) {
    final f = (jsonDecode(jsonEncode(fields)) as Map).cast<String, dynamic>();
    if (cmd.contains('plan')) last[cmd] = f;
    switch (cmd) {
      case 'plan_request':
        if (_running) return _error(req, 'the planner is already running', 'busy');
        final request = f['request'] as String;
        if (requestStatus?.call(request) == 'failed') {
          return _error(req, 'request $request failed intake');
        }
        last.remove('answer_plan_questions');
        _running = true;
        Future(() => _run(request, ask: f['clarification'] != 'skip'));
        return ({'type': 'ok', 'req': req, 'run': 'run-plan'});
      case 'answer_plan_questions':
        if (_running) return _error(req, 'the planner is already running', 'busy');
        final request = f['request'] as String;
        _running = true;
        Future(() => _run(request, ask: false));
        return ({'type': 'ok', 'req': req, 'run': 'run-plan'});
      case 'get_plan':
        final rev = f['rev'] as int?;
        final p = _rev(rev);
        if (rev != null && p == null) return _error(req, 'no revision $rev');
        return (_planMsg(req, p));
      case 'validate_plan':
        final p = _rev(f['rev'] as int?);
        return ({
          'type': 'plan_validation',
          'req': req,
          'rev': p?['meta']['rev'],
          'validation': p == null ? {} : fakeValidate(p),
        });
      case 'list_plan_revisions':
        return ({
          'type': 'plan_revisions',
          'req': req,
          'live_rev': liveRev,
          'items': [
            for (final r in revisions.reversed)
              {
                'rev': r['meta']['rev'],
                'parent_rev': r['meta']['parent_rev'],
                'request': r['meta']['request'],
                'state': r['meta']['state'],
                'errors': r['meta']['validator']['errors'],
                'warnings': r['meta']['validator']['warnings'],
                'cause': r['meta']['cause'],
                'created_unix': r['meta']['created_unix'],
                'live': r['meta']['rev'] == liveRev,
              },
          ],
        });
      case 'diff_plan':
        final a = _rev(f['from'] as int), b = _rev(f['to'] as int);
        if (a == null || b == null) return _error(req, 'no such revision');
        return ({'type': 'plan_diff', 'req': req, ...fakeDiff(a, b, from: f['from'] as int, to: f['to'] as int)});
      case 'edit_plan':
        return _edit(req, (f['patch'] as Map).cast<String, dynamic>());
      case 'propose_plan_edit':
        final p = _proposalFor(f['instruction'] as String, f['nodes'] as List? ?? const []);
        proposals.add(p);
        Future(() {
          record('plan.proposal_created', {'id': p['id']});
          emit({'type': 'plan_proposal', 'req': req, 'proposal': p});
        });
        return _ok(req);
      case 'list_plan_proposals':
        final status = f['status'] as String?;
        return ({
          'type': 'plan_proposals',
          'req': req,
          'items': [
            for (final p in proposals.reversed)
              if (status == null || p['status'] == status) p,
          ],
        });
      case 'accept_plan_proposal':
        final p = proposals.where((x) => x['id'] == f['id']).firstOrNull;
        if (p == null) return _error(req, 'no proposal `${f['id']}`');
        if (p['base_rev'] != liveRev) {
          p['status'] = 'stale';
          return _error(req, 'the plan moved on since ${p['id']} was made', 'conflict');
        }
        final r = _edit(
          req,
          (p['patch'] as Map).cast<String, dynamic>(),
          cause: 'proposal',
          proposal: p['id'] as String,
        );
        if (r['type'] == 'plan_edited') {
          p['status'] = 'accepted';
          p['accepted_rev'] = r['rev'];
          record('plan.proposal_accepted', {'id': p['id']});
        }
        return r;
      case 'reject_plan_proposal':
        final p = proposals.where((x) => x['id'] == f['id']).firstOrNull;
        if (p == null) return _error(req, 'no proposal `${f['id']}`');
        p['status'] = 'rejected';
        if (f['comment'] != null) p['comment'] = f['comment'];
        record('plan.proposal_rejected', {'id': p['id']});
        return _ok(req);
      case 'get_plan_gate':
        final request = f['request'] as String? ?? (_rev(null)?['meta']['request'] as String? ?? '');
        return (_gateMsg(req, request));
      case 'decide_plan_gate':
        final request = f['request'] as String? ?? (_rev(null)?['meta']['request'] as String? ?? '');
        if (agentDecider) {
          return _error(req, 'agent:ci-bot submitted $request, so it cannot decide G1 on it', 'not_allowed');
        }
        final decision = f['decision'] as String;
        final g = gates[request];
        if (g == null || g['status'] != 'awaiting') {
          return _error(req, 'G1 is not waiting for $request');
        }
        if (decision == 'send_back' && '${f['comment'] ?? ''}'.isEmpty) {
          return _error(req, '`send_back` needs a comment');
        }
        if (decision == 'approve_with_edits') {
          final r = _edit(req, (f['patch'] as Map).cast<String, dynamic>(), cause: 'gate_edit');
          if (r['type'] == 'error') return r;
          if (r['state'] == 'draft') {
            return _error(req, 'the edits leave ${(r['validation'] as Map)['errors']} errors');
          }
        }
        g['status'] = switch (decision) {
          'approve' || 'approve_with_edits' => 'approved',
          'send_back' => 'sent_back',
          _ => 'cancelled',
        };
        g['rev'] = liveRev;
        (g['decisions'] as List).add({
          'decision': decision,
          'rev': liveRev,
          'by': 'user:local',
          'comment': f['comment'] ?? '',
          'unix': 1766300900,
        });
        record('gate.decided', {'gate': 'G1', 'request': request, 'decision': decision});
        if (decision == 'send_back' && f['replan'] != false) {
          // Like the engine: the new run answers under the same req.
          final why = replanError;
          Future(() => why == null ? _run(request, ask: false) : emit(_error(req, why, 'busy')));
        }
        return (_gateMsg(req, request));
      case 'list_planning_modes':
        return ({
          'type': 'planning_modes',
          'req': req,
          'items': [
            for (final m in const [
              ('lamha', 'Lamha', 'لمحة', 0),
              ('mujaz', 'Mujaz', 'موجز', 2),
              ('mufassal', 'Mufassal', 'مفصّل', 5),
              ('shamil', 'Shamil', 'شامل', 12),
            ])
              {
                'id': m.$1,
                'display': {'en': m.$2, 'ar': m.$3},
                'questions': m.$4,
                'critic': m.$4 >= 5,
                'depth': 'bricks',
                'bricks': {'min': 1, 'max': 120},
                'route': 'smart',
                'source': 'builtin',
              },
          ],
        });
    }
    return null;
  }
}
