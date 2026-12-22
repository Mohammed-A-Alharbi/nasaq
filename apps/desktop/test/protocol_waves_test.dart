import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

EngineMessage parse(String line) => EngineMessage.parseLine(line);

Map<String, dynamic> fields(EngineCommand c) => (jsonDecode(c.encode(req: 'r1')) as Map).cast<String, dynamic>();

/// A `jsonc` block of the doc as JSON: its `// …` comments taken out.
Map<String, dynamic> jsonc(String text) =>
    (jsonDecode(text.replaceAll(RegExp(r'\s//[^\n]*'), '')) as Map).cast<String, dynamic>();

// The examples of engine-protocol.md § "Waves and the coordinator (Al-Munassiq)", verbatim; the
// `jsonc` blocks with their comments taken out by [jsonc].
const _preflightDoc = '''
{ "type": "run_preflight", "req": "p1", "ok": true, "mode": "waves", "brick": null,
  "problems": [], "warnings": ["2 uncommitted changes in your branch aren't in the run"],
  "run_branch": "nasaq/run-0003", "max_parallel": 2,
  "waves": [{ "id": "W1", "kind": "parallel", "bricks": ["1.1.1.1", "1.1.1.2"] },
            { "id": "W2", "kind": "serial", "bricks": ["1.1.2.1"] }],
  "bricks": [{ "brick": "1.1.1.1", "title": "The limiter", "wave": "W1", "ok": true, "problems": [],
               "builder": { "model": "anthropic:claude-haiku-5-5", "route": "fast", "autonomy": 3, "mode": "auto" },
               "verifier": { "model": "anthropic:claude-sonnet-5-5", "same_model": false, "reason": null },
               "gates": [], "limits": { "turns": 14, "cost_usd": 0.3, "minutes": 30 }, "estimate_usd": 0.1 }],
  "excluded": [{ "brick": "1.2.1.1", "reason": "assigned to a person" }],
  "coordinator": { "route": null, "model": null, "reason": "S-size plan: 6 bricks, no coordinator model" },
  "budget": { "cap_usd": 5.0, "estimated_usd": 1.2, "pause_at_usd": 4.0, "stop_at_usd": 5.0 },
  "review": { "minutes_per_day": 90 } }
''';

const _runWavesDoc = '''
{ "mode": "waves",
  "status": "running",            // running | waiting | paused | stopped | done | blocked | failed
  "pause": null,                  // or why no new brick starts (below)
  "max_parallel": 2,
  "waves": [{ "id": "W1", "kind": "parallel", "bricks": ["1.1.1.1", "1.1.1.2"], "status": "done" },   // pending | active | done
            { "id": "W2", "kind": "serial", "bricks": ["1.1.2.1"], "status": "active" }],
  "lanes": [{ "lane": 1, "brick": "1.1.2.1", "since_unix": 1766300200 },
            { "lane": 2, "brick": null, "since_unix": null }],                // one per parallel builder
  "budget": { "cap_usd": 5.0, "spent_usd": 3.1, "live_usd": 0.02,  // live: calls of attempts still running
              "ratio": 0.624, "pause_at": 0.8, "stop_at": 1.0,
              "state": "ok",              // ok | paused (80 % reached) | exhausted (100 % reached)
              "acknowledged": false,      // the 80 % pause was resumed: it doesn't pause again
              "cheap_only": false,        // after `cheap_only`: only cheap bricks are dispatched
              "raised": [{ "from": 4.0, "to": 5.0, "by": "user:local", "unix": 1766300150 }] },
  "review": { "minutes_per_day": 90, "reviewed_today_min": 10, "waiting_min": 15,
              "held": ["1.1.1.4"] },     // bricks not dispatched yet because their review wouldn't fit today
  "coordinator": { "route": null, "model": null, "calls": 0, "cost_usd": 0.0 },
  "host": { "kind": "service", "pid": 4120, "since_unix": 1766300000, "alive": true },   // null: none
  "integration": { "merging": null, "queue": ["1.1.1.2"], "merged": 3, "conflicts": 1 },
  "excluded": [{ "brick": "1.2.1.1", "reason": "assigned to a person" }],
  "send_backs": [{ "brick": "1.1.2.3", "proposal": "P-0004", "unix": 1766300300 }],
  "journal": { "records": 212, "recoveries": 1 } }
''';

const _brickWavesDoc = '''
{ "wave": "W2", "lane": 1,                // lane: null when not in flight
  "kind": "plan",                         // plan | integration (a brick the coordinator added, below)
  "integrates": null,                     // for an integration brick: { "brick": "1.1.1.3", "files": ["src/shared.rs"] }
  "integration": null,                    // { "status": "queued" | "merging" | "merged" | "conflict", "files": [], "conflicts": 1, "unix" }
  "rebase": null,                         // set for an attempt that rebases and resolves: { "from_base", "from_head", "onto", "files" }
  "models_tried": ["anthropic:claude-haiku-5-5"],
  "failures": [{ "attempt": 1, "kind": "provider", "model": "anthropic:claude-haiku-5-5",
                 "error": "provider error (HTTP 404): model not found", "action": "fallback", "unix": 1766300120 }],
  "escalated": null,                      // { "from_route": "fast", "to_route": "balanced", "model", "after_failures": 2 }
  "sent_back": null,                      // { "proposal": "P-0004", "unix" }
  "verified": false }                     // verification passed for the current head (survives a restart)
''';

const _pauseDoc = '''
{ "reason": "budget_80",     // person | budget_80 | budget_100 | provider (repeated provider outages)
  "by": "code",              // code, or the person who paused
  "note": "80 % of the \$5.00 cap is spent (\$4.02)",
  "options": ["resume", "raise_cap", "stop"],   // budget_100: raise_cap, cheap_only, stop
  "unix": 1766300180 }
''';

const _journalDoc = '''
{ "journal": 1, "unix": 1766300150, "activity": "merge", "phase": "start", "brick": "1.1.1.2",
  "key": "merge:1.1.1.2@9f3e1a27", "detail": { "into": "nasaq/run-0003", "head": "9f3e1a27…", "run_head": "4be1c2d9…" } }
''';

// The example session, verbatim (the line that isn't JSON left out).
const _session = [
  '{"type":"ok","req":"w1","run":"RUN-0003","mode":"waves","host":{"kind":"engine","pid":5012,"since_unix":1766300000}}',
  '{"type":"run_attached","req":"w1","run":{"id":"RUN-0003","mode":"waves","status":"running"},"host":{"kind":"engine","pid":5012,"since_unix":1766300000,"alive":true},"live_seq":1,"replayed":0}',
  '{"type":"run_wave","run":"RUN-0003","live_seq":2,"wave":{"id":"W1","kind":"parallel","bricks":["1.1.1.1","1.1.1.2"],"status":"active"}}',
  '{"type":"brick_state","run":"RUN-0003","live_seq":3,"brick":"1.1.1.1","from":"ready","to":"dispatched","attempt":1,"unix":1766300001}',
  '{"type":"brick_state","run":"RUN-0003","live_seq":4,"brick":"1.1.1.2","from":"ready","to":"dispatched","attempt":1,"unix":1766300001}',
  '{"type":"run_lanes","run":"RUN-0003","live_seq":5,"max_parallel":2,"lanes":[{"lane":1,"brick":"1.1.1.1","since_unix":1766300001},{"lane":2,"brick":"1.1.1.2","since_unix":1766300001}]}',
  '{"type":"budget","run":"RUN-0003","live_seq":9,"brick":"1.1.1.2","attempt":1,"turns":1,"max_turns":14,"brick_usd":0.002,"brick_cap_usd":0.3,"run_usd":0.004,"run_cap_usd":5.0,"secs":3,"max_secs":1800,"unpriced":false}',
  '{"type":"brick_state","run":"RUN-0003","live_seq":30,"brick":"1.1.1.2","from":"verifying","to":"integrating","attempt":1,"unix":1766300040}',
  '{"type":"run_integration","run":"RUN-0003","live_seq":31,"brick":"1.1.1.2","step":"merged","into":"nasaq/run-0003","merge":"77ab02c1…","by":"code"}',
  '{"type":"brick_state","run":"RUN-0003","live_seq":32,"brick":"1.1.1.2","from":"integrating","to":"done","attempt":1,"unix":1766300041}',
  '{"type":"run_integration","run":"RUN-0003","live_seq":40,"brick":"1.1.1.1","step":"conflict","into":"nasaq/run-0003","files":["src/shared.rs"],"by":"code","reason":"first conflict: rebase and resolve"}',
  '{"type":"brick_state","run":"RUN-0003","live_seq":41,"brick":"1.1.1.1","from":"integrating","to":"rework","attempt":1,"reason":"merge conflict in src/shared.rs: rebase onto the run branch and resolve","unix":1766300060}',
  '{"type":"run_failure","run":"RUN-0003","live_seq":55,"brick":"1.1.2.1","attempt":1,"kind":"provider","action":"fallback","from_model":"local:fake-small","to_model":"local:fake-model","error":"provider error (HTTP 404): model not found"}',
  '{"type":"run_budget","run":"RUN-0003","live_seq":80,"budget":{"cap_usd":5.0,"spent_usd":4.02,"ratio":0.804,"state":"paused"},"threshold":"pause_80","options":["resume","raise_cap","stop"],"by":"code"}',
  '{"type":"run","run":{"id":"RUN-0003","status":"paused","pause":{"reason":"budget_80","by":"code"}},"change":"paused","live_seq":81}',
  '{"type":"ok","req":"w2","run":"RUN-0003","host":{"kind":"engine","pid":5012,"since_unix":1766300000}}',
  '{"type":"run","run":{"id":"RUN-0003","status":"running","budget":{"acknowledged":true}},"change":"resumed","live_seq":82}',
  '{"type":"run_recovered","run":"RUN-0003","live_seq":120,"host":{"kind":"engine","pid":6230,"since_unix":1766300400},"interrupted":[{"brick":"1.1.3.1","state":"building","attempt":1,"action":"again"}],"merges_confirmed":["1.1.2.2"],"journal_records":188}',
  '{"type":"run_attached","req":"a1","run":{"id":"RUN-0003","status":"running"},"host":{"kind":"engine","pid":6230,"alive":true},"live_seq":121,"replayed":2}',
  '{"type":"run_send_back","run":"RUN-0003","live_seq":150,"brick":"1.1.2.3","proposal":"P-0004","instruction":"Brick 1.1.2.3 failed verification 3 times: …"}',
  '{"type":"run_decision","run":"RUN-0003","live_seq":151,"brick":"1.1.2.3","question":"send_back","options":["send_back","again"],"choice":"send_back","by":"code","model":null,"reason":"every attempt failed verification","cost_usd":0}',
  '{"type":"run","run":{"id":"RUN-0003","status":"blocked"},"change":"finished","live_seq":200}',
  '{"type":"run_graph","req":"g1","run":"RUN-0003","branch":"nasaq/run-0003","base":"4be1c2d9…","head":"c3d4e5f6…","bricks":[{"brick":"1.1.1.2","branch":"nasaq/run-0003-1.1.1.2","base":"4be1c2d9…","head":"9f3e1a27…","state":"done","merge":"77ab02c1…","commits":[{"sha":"9f3e1a27…","message":"nasaq(1.1.1.2): add the counter","unix":1766300030}]}],"merges":[{"sha":"77ab02c1…","brick":"1.1.1.2","parents":["4be1c2d9…","9f3e1a27…"],"unix":1766300041}]}',
  '{"type":"run_journal","req":"j1","run":"RUN-0003","items":[{"n":1,"journal":1,"unix":1766300000,"activity":"run","phase":"start","brick":null,"key":"run:RUN-0003","detail":{"bricks":6}},{"n":2,"journal":1,"unix":1766300000,"activity":"host","phase":"start","brick":null,"key":null,"detail":{"kind":"engine","pid":5012}}],"total":212}',
  '{"type":"ok","req":"b1","run":"RUN-0003"}',
  '{"type":"run_budget","run":"RUN-0003","live_seq":95,"budget":{"cap_usd":8.0,"spent_usd":5.01,"state":"ok","raised":[{"from":5.0,"to":8.0,"by":"user:local"}]},"threshold":"raised","options":[],"by":"user:local"}',
  '{"type":"ok","req":"d1"}',
];

void main() {
  group('waves: the doc examples', () {
    test('every line of the example session parses to its type, none unknown', () {
      final types = [for (final l in _session) parse(l).runtimeType.toString()];
      expect(types, isNot(contains('UnknownMessage')));
      expect(
        types.toSet(),
        containsAll([
          'RunAttachedMessage',
          'RunWaveMessage',
          'RunLanesMessage',
          'RunBudgetMessage',
          'RunIntegrationMessage',
          'RunFailureMessage',
          'RunDecisionMessage',
          'RunRecoveredMessage',
          'RunSendBackMessage',
          'RunGraphMessage',
          'RunJournalMessage',
          'BrickStateMessage',
          'BudgetMessage',
          'RunMessage',
          'OkMessage',
        ]),
      );
    });

    test('ok of a waves start carries the mode and the host', () {
      final ok = parse(_session[0]) as OkMessage;
      expect(ok.run, 'RUN-0003');
      expect(ok.mode, 'waves');
      expect(ok.host!.kind, 'engine');
      expect(ok.host!.pid, 5012);
      expect(ok.host!.alive, isTrue, reason: 'a host without `alive` is taken as alive');
      final queued = parse('{"type":"ok","req":"q1","queued":true}') as OkMessage;
      expect(queued.queued, isTrue);
    });

    test('run_attached', () {
      final m = parse(_session[1]) as RunAttachedMessage;
      expect(m.req, 'w1');
      expect(m.run!.id, 'RUN-0003');
      expect(m.run!.waved, isTrue);
      expect(m.host!.alive, isTrue);
      expect(m.liveSeq, 1);
      expect(m.replayed, 0);
      final again = parse(_session[18]) as RunAttachedMessage;
      expect(again.liveSeq, 121);
      expect(again.replayed, 2);
      expect(again.host!.pid, 6230);
    });

    test('run_wave and run_lanes', () {
      final w = parse(_session[2]) as RunWaveMessage;
      expect(w.liveSeq, 2);
      expect(w.wave.id, 'W1');
      expect(w.wave.parallel, isTrue);
      expect(w.wave.active, isTrue);
      expect(w.wave.bricks, ['1.1.1.1', '1.1.1.2']);
      final l = parse(_session[5]) as RunLanesMessage;
      expect(l.maxParallel, 2);
      expect(l.lanes.map((x) => x.brick), ['1.1.1.1', '1.1.1.2']);
      expect(l.lanes.first.sinceUnix, 1766300001);
    });

    test('run messages of M8 carry live_seq', () {
      final s = parse(_session[3]) as BrickStateMessage;
      expect(s.liveSeq, 3);
      expect(s.to, 'dispatched');
      final b = parse(_session[6]) as BudgetMessage;
      expect(b.liveSeq, 9);
      expect(b.runCapUsd, 5.0);
      final st = parse(_session[7]) as BrickStateMessage;
      expect(st.to, 'integrating');
      final r = parse(_session[14]) as RunMessage;
      expect(r.liveSeq, 81);
      expect(r.change, 'paused');
      expect(r.run!.pause!.reason, 'budget_80');
      expect(r.run!.pause!.budget, isTrue);
      expect(r.run!.paused, isTrue);
    });

    test('run_integration: merged and a conflict', () {
      final m = parse(_session[8]) as RunIntegrationMessage;
      expect(m.step, 'merged');
      expect(m.into, 'nasaq/run-0003');
      expect(m.merge, '77ab02c1…');
      expect(m.by, 'code');
      final c = parse(_session[10]) as RunIntegrationMessage;
      expect(c.conflict, isTrue);
      expect(c.files, ['src/shared.rs']);
      expect(c.reason, 'first conflict: rebase and resolve');
      expect(c.integrationBrick, isNull);
    });

    test('run_failure, run_decision, run_send_back', () {
      final f = parse(_session[12]) as RunFailureMessage;
      expect(f.kind, 'provider');
      expect(f.action, 'fallback');
      expect(f.fromModel, 'local:fake-small');
      expect(f.toModel, 'local:fake-model');
      expect(f.error, contains('404'));
      final d = parse(_session[20]) as RunDecisionMessage;
      expect(d.question, 'send_back');
      expect(d.options, ['send_back', 'again']);
      expect(d.choice, 'send_back');
      expect(d.byModel, isFalse);
      expect(d.model, isNull);
      expect(d.costUsd, 0);
      final byModel = parse(
        '{"type":"run_decision","run":"RUN-0003","live_seq":60,"brick":"1.1.1.1","question":"conflict","options":["rebase","integration_brick"],"choice":"integration_brick","by":"coordinator","model":"anthropic:claude-sonnet-5-5","reason":"both bricks change the same table","cost_usd":0.003}',
      ) as RunDecisionMessage;
      expect(byModel.byModel, isTrue);
      expect(byModel.model, 'anthropic:claude-sonnet-5-5');
      final sb = parse(_session[19]) as RunSendBackMessage;
      expect(sb.brick, '1.1.2.3');
      expect(sb.proposal, 'P-0004');
      expect(sb.instruction, startsWith('Brick 1.1.2.3 failed'));
      expect(sb.error, isNull);
    });

    test('run_budget: the 80 % pause, then a raised cap (shortened budgets)', () {
      final p = parse(_session[13]) as RunBudgetMessage;
      expect(p.threshold, 'pause_80');
      expect(p.options, ['resume', 'raise_cap', 'stop']);
      expect(p.by, 'code');
      expect(p.budget.capUsd, 5.0);
      expect(p.budget.spentUsd, 4.02);
      expect(p.budget.fraction, closeTo(0.804, 1e-9));
      expect(p.budget.paused, isTrue);
      expect(p.budget.pauseAt, 0.8, reason: 'a missing threshold keeps its default');
      final r = parse(_session[25]) as RunBudgetMessage;
      expect(r.threshold, 'raised');
      expect(r.by, 'user:local');
      expect(r.budget.raised.single.to, 8.0);
      // A shortened budget over the known one keeps what it leaves out.
      final known = RunBudget.fromJson(jsonc(_runWavesDoc)['budget'] as Map<String, dynamic>);
      final folded = RunBudget.fromJson(r.rawBudget!, known);
      expect(folded.capUsd, 8.0);
      expect(folded.liveUsd, 0.02);
      expect(folded.stopAt, 1.0);
    });

    test('run_recovered', () {
      final m = parse(_session[17]) as RunRecoveredMessage;
      expect(m.liveSeq, 120);
      expect(m.host!.pid, 6230);
      expect(m.interrupted.single.brick, '1.1.3.1');
      expect(m.interrupted.single.state, 'building');
      expect(m.interrupted.single.action, 'again');
      expect(m.mergesConfirmed, ['1.1.2.2']);
      expect(m.journalRecords, 188);
    });

    test('run_graph and run_journal', () {
      final g = parse(_session[22]) as RunGraphMessage;
      expect(g.req, 'g1');
      expect(g.branch, 'nasaq/run-0003');
      expect(g.base, '4be1c2d9…');
      expect(g.head, 'c3d4e5f6…');
      final b = g.brick('1.1.1.2')!;
      expect(b.branch, 'nasaq/run-0003-1.1.1.2');
      expect(b.merge, '77ab02c1…');
      expect(b.commits.single.message, 'nasaq(1.1.1.2): add the counter');
      expect(g.merges.single.parents, ['4be1c2d9…', '9f3e1a27…']);
      expect(shortSha(g.merges.single.sha), '77ab02c');
      final j = parse(_session[23]) as RunJournalMessage;
      expect(j.total, 212);
      expect(j.items.map((i) => i.n), [1, 2]);
      expect(j.items.first.key, 'run:RUN-0003');
      expect(j.items.last.detail['pid'], 5012);
      expect(j.items.first.brick, isNull);
    });

    test('the waves dry run', () {
      final m = parse(_preflightDoc.replaceAll('\n', ' ')) as RunPreflightMessage;
      expect(m.waved, isTrue);
      expect(m.ok, isTrue);
      expect(m.brick, '');
      expect(m.maxParallel, 2);
      expect(m.runBranch, 'nasaq/run-0003');
      expect(m.waves.map((w) => w.kind), ['parallel', 'serial']);
      final b = m.bricks.single;
      expect(b.wave, 'W1');
      expect(b.builder.model, 'anthropic:claude-haiku-5-5');
      expect(b.limits.costUsd, 0.3);
      expect(b.estimateUsd, 0.1);
      expect(m.excluded.single.reason, 'assigned to a person');
      expect(m.coordinator.hasModel, isFalse);
      expect(m.coordinator.reason, contains('S-size'));
      expect(m.budget.capUsd, 5.0);
      expect(m.budget.pauseAtUsd, 4.0);
      expect(m.budget.stopAtUsd, 5.0);
      expect(m.budget.estimatedUsd, 1.2);
      expect(m.review.minutesPerDay, 90);
    });

    test('the run in waves mode', () {
      final run = ExecutionRun.fromJson({'id': 'RUN-0003', ...jsonc(_runWavesDoc)});
      expect(run.waved, isTrue);
      expect(run.pause, isNull);
      expect(run.maxParallel, 2);
      expect(run.waves.first.done, isTrue);
      expect(run.currentWave!.id, 'W2');
      expect(run.lanes.last.free, isTrue);
      expect(run.budget!.fraction, 0.624);
      expect(run.budget!.pauseAtUsd, 4.0);
      expect(run.budget!.raised.single.from, 4.0);
      expect(run.review.held, ['1.1.1.4']);
      expect(run.review.freeMin, 65);
      expect(run.coordinator.calls, 0);
      expect(run.host!.service, isTrue);
      expect(run.integration.queue, ['1.1.1.2']);
      expect(run.integration.conflicts, 1);
      expect(run.excluded.single.brick, '1.2.1.1');
      expect(run.sendBacks.single.proposal, 'P-0004');
      expect(run.journal.recoveries, 1);
    });

    test('a single run has the waves fields empty', () {
      final run = ExecutionRun.fromJson({'id': 'RUN-0001', 'mode': 'single', 'status': 'running'});
      expect(run.waved, isFalse);
      expect(run.waves, isEmpty);
      expect(run.lanes, isEmpty);
      expect(run.budget, isNull);
      expect(run.host, isNull);
      expect(run.budgetOrCost.capUsd, isNull);
    });

    test('a brick run in waves mode', () {
      final b = BrickRun.fromJson({'brick': '1.1.2.1', 'state': 'building', ...jsonc(_brickWavesDoc)});
      expect(b.wave, 'W2');
      expect(b.lane, 1);
      expect(b.kind, 'plan');
      expect(b.integrationBrick, isFalse);
      expect(b.modelsTried, ['anthropic:claude-haiku-5-5']);
      expect(b.failures.single.action, 'fallback');
      expect(b.failures.single.unix, 1766300120);
      expect(b.verified, isFalse);
      final ib = BrickRun.fromJson({
        'brick': '1.1.1.1-int',
        'kind': 'integration',
        'integrates': {
          'brick': '1.1.1.3',
          'files': ['src/shared.rs'],
        },
        'integration': {
          'status': 'conflict',
          'files': ['src/shared.rs'],
          'conflicts': 1,
          'unix': 1,
        },
        'rebase': {
          'from_base': 'a',
          'from_head': 'b',
          'onto': 'c',
          'files': ['src/shared.rs'],
        },
        'escalated': {'from_route': 'fast', 'to_route': 'balanced', 'model': 'm', 'after_failures': 2},
        'sent_back': {'proposal': 'P-0004', 'unix': 3},
      });
      expect(ib.integrationBrick, isTrue);
      expect(ib.integrates!.files, ['src/shared.rs']);
      expect(ib.integration!.status, 'conflict');
      expect(ib.rebase!.onto, 'c');
      expect(ib.escalated!.toRoute, 'balanced');
      expect(ib.sentBack!.proposal, 'P-0004');
      // Moving a brick keeps its waves fields.
      final moved = ib.moved('verifying', attempt: 2);
      expect(moved.integrates!.brick, '1.1.1.3');
      expect(moved.escalated!.afterFailures, 2);
    });

    test('pause and journal record', () {
      final p = RunPause.fromJson(jsonc(_pauseDoc));
      expect(p.reason, 'budget_80');
      expect(p.by, 'code');
      expect(p.note, contains(r'$4.02'));
      expect(p.options, ['resume', 'raise_cap', 'stop']);
      expect(p.exhausted, isFalse);
      final r = JournalRecord.fromJson(jsonc(_journalDoc));
      expect(r.activity, 'merge');
      expect(r.phase, 'start');
      expect(r.key, 'merge:1.1.1.2@9f3e1a27');
      expect(r.detail['into'], 'nasaq/run-0003');
    });

    test('a shortened run push keeps the waves it leaves out', () {
      final run = ExecutionRun.fromJson({'id': 'RUN-0003', ...jsonc(_runWavesDoc)});
      final resumed = (parse(_session[16]) as RunMessage).raw!;
      final next = run.mergedWith(resumed);
      expect(next.status, 'running');
      expect(next.waved, isTrue, reason: 'mode left out: kept');
      expect(next.waves.length, 2);
      expect(next.lanes.length, 2);
      expect(next.budget!.acknowledged, isTrue);
      expect(next.budget!.capUsd, 5.0);
      expect(next.host!.pid, 4120);
      expect(next.journal.records, 212);
    });

    test('unknown fields are tolerated', () {
      final m = parse(
        '{"type":"run_lanes","run":"R","live_seq":3,"lanes":[{"lane":1,"brick":"a","colour":"x"}],"extra":1}',
      ) as RunLanesMessage;
      expect(m.lanes.single.brick, 'a');
      final w = parse('{"type":"run_wave","run":"R","wave":{"id":"W1"}}') as RunWaveMessage;
      expect(w.wave.status, 'pending');
      expect(w.liveSeq, isNull);
    });
  });

  group('waves: commands', () {
    test('run_start for a whole plan or several bricks', () {
      expect(fields(EngineCommand.runStartWaves(plan: true, maxParallel: 2, by: 'user:local')), {
        'cmd': 'run_start',
        'plan': true,
        'max_parallel': 2,
        'by': 'user:local',
        'req': 'r1',
      });
      expect(fields(EngineCommand.runStartWaves(bricks: ['1.1.1.1', '1.1.1.2'], dryRun: true)), {
        'cmd': 'run_start',
        'bricks': ['1.1.1.1', '1.1.1.2'],
        'dry_run': true,
        'req': 'r1',
      });
    });

    test('pause, resume, budget, attach, detach, journal, graph', () {
      expect(fields(EngineCommand.runPause(run: 'RUN-0003', note: ' lunch ', by: 'user:local')), {
        'cmd': 'run_pause',
        'run': 'RUN-0003',
        'note': 'lunch',
        'by': 'user:local',
        'req': 'r1',
      });
      expect(fields(EngineCommand.runResume()), {'cmd': 'run_resume', 'req': 'r1'});
      expect(fields(EngineCommand.decideRunBudget('raise_cap', capUsd: 8, by: 'user:local')), {
        'cmd': 'decide_run_budget',
        'option': 'raise_cap',
        'cap_usd': 8.0,
        'by': 'user:local',
        'req': 'r1',
      });
      expect(fields(EngineCommand.attachRun(run: 'RUN-0003', after: 119)), {
        'cmd': 'attach_run',
        'run': 'RUN-0003',
        'after': 119,
        'req': 'r1',
      });
      expect(fields(EngineCommand.detachRun()), {'cmd': 'detach_run', 'req': 'r1'});
      expect(fields(EngineCommand.getRunJournal(run: 'RUN-0003', after: 0, limit: 2)), {
        'cmd': 'get_run_journal',
        'run': 'RUN-0003',
        'after': 0,
        'limit': 2,
        'req': 'r1',
      });
      expect(fields(EngineCommand.getRunGraph(run: 'RUN-0003')), {
        'cmd': 'get_run_graph',
        'run': 'RUN-0003',
        'req': 'r1',
      });
    });
  });
}
