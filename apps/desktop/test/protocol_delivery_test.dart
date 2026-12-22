import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

EngineMessage parse(String line) => EngineMessage.parseLine(line);

Map<String, dynamic> fields(EngineCommand c) => (jsonDecode(c.encode(req: 'r1')) as Map).cast<String, dynamic>();

/// A `jsonc` block of the doc as JSON: its `// …` comments taken out.
Map<String, dynamic> jsonc(String text) =>
    (jsonDecode(text.replaceAll(RegExp(r'\s//[^\n]*'), '')) as Map).cast<String, dynamic>();

Map<String, dynamic> obj(String json) => (jsonDecode(json) as Map).cast<String, dynamic>();

// The examples of engine-protocol.md § "Delivery, review at scale and Reflection (M10)", verbatim:
// the `jsonc` blocks (comments taken out by [jsonc]) and the engine's lines of the example session.
const _gateDoc = r'''
{ "gate": "approve_after", "status": "awaiting", "source": "plan",   // plan | risk | same_model
  "reason": "a person approves the outcome after it is merged into the run branch",
  "opened_unix": 1766300200, "decisions": [] }
''';

const _reviewRecordDoc = r'''
{ "run": "RUN-0003", "brick": "1.1.1.2", "gate": "review", "decision": "approve", "by": "user:local",
  "minutes": 7, "source": "measured", "estimate_min": 5,
  "opened_unix": 1766300200, "decided_unix": 1766300620, "waited_secs": 420 }   // waited: from the gate opening
''';

const _capacityDoc = r'''
{ "day": "2026-12-22",            // UTC
  "minutes_per_day": 90, "reviewed_today_min": 22,
  "waiting_min": 15,              // estimates of the bricks waiting for a person or heading to one
  "left_min": 68,                 // minutes_per_day − reviewed_today_min, at least 0
  "over": false }                 // waiting_min > left_min
''';

const _metricsDoc = r'''
{ "run_metrics": 1, "run": "RUN-0003", "status": "done", "plan_rev": 3, "assign_rev": 4,
  "bricks": [{
      "brick": "1.1.1.2", "title": "The counter", "kind": "code", "risk": "low", "state": "done",
      "first_pass": true,            // done on its first attempt, never sent back or reworked
      "attempts": 1, "rework": 0,
      "start_route": "fast", "route": "fast", "model": "anthropic:claude-haiku-5-5",
      "failed_on": [],               // routes an attempt failed verification or a limit on
      "escalated": false,
      "cost_usd": 0.031, "estimate_usd": 0.05, "turns": 11, "estimate_turns": 6,
      "review_min": 7, "estimate_review_min": 5, "gate_wait_secs": 420,
      "touch_set_violations": 0,     // attempts whose diff (or tools) went outside the touch set
      "escaped": false,              // a later plan brick `follows` it, or it was sent back at approve_after
      "same_model_review": false, "unpriced": false }],
  "totals": {
      "bricks": 6, "done": 5, "blocked": 1, "skipped": 0,
      "first_pass_yield": 0.8,       // first-pass bricks / done bricks; null with none done
      "attempts": 8, "cost_usd": 1.21, "estimate_usd": 1.0, "cost_ratio": 1.21,
      "review_min": 31, "estimate_review_min": 25, "review_ratio": 1.24,
      "escaped": 0, "escape_rate": 0.0, "touch_set_violations": 0, "gate_wait_secs": 900,
      "builder_usd": 0.9, "verifier_usd": 0.29, "coordinator_usd": 0.0, "planner_usd": 0.02,
      "secs": 840, "unpriced": false },
  "created_unix": 1766300900 }
''';

const _deliveryDoc = r'''
{ "status": "awaiting",          // awaiting | held | delivering | delivered | conflict | failed
  "target": "main",              // the run's snapshot.target
  "branch": "nasaq/run-0003",
  "options": [{ "method": "pr", "available": true, "recommended": true,
                "reason": "origin is on GitHub and gh is signed in" },
              { "method": "merge", "available": true, "recommended": false,
                "reason": "merge nasaq/run-0003 into main in this folder" }],
  "hosting": { "remote": "origin", "url": "https://github.com/org/shop.git", "github": true,
               "gh": "signed_in" },               // gh: missing | signed_out | signed_in; null without a remote
  "auto": { "enabled": false, "eligible": false, "reasons": ["[delivery] auto is off"] },
  "method": null,                // pr | merge, once decided
  "by": null,                    // user:<name>, or policy:auto-delivery
  "automatic": false,            // true when auto-delivery decided it (by is policy:auto-delivery)
  "decided_unix": null, "comment": "",   // comment: decide_delivery's `comment`, the decision's note
  "steps": [{ "step": "sync", "ok": true, "note": "main moved 2 commits: merged into the run branch", "unix": 1766300950 }],
  "sync": null,                  // { "moved": true, "target_head": "<sha>", "merge": "<sha>" or null, "conflicts": [] }
  "checks": [],                  // the project checks on the up-to-date run branch (check results)
  "records": null,               // "<sha>": the commit on the run branch with the run's records (null: none needed)
  "merge": null,                 // "<sha>": merge: the delivery merge commit on the target
  "push": null,                  // pr: { "remote": "origin", "branch": "nasaq/run-0003" }
  "pr": null,                    // pr: { "number": 12, "url": "https://github.com/org/shop/pull/12", "title": "…", "draft": false }
  "pruned": null,                // { "worktrees": 2, "branches": ["nasaq/run-0003-1.1.1.1"], "kept": [{ "branch": "…", "reason": "…" }] }
  "error": null }
''';

const _sessionDoc = r'''
{"type":"verdict","run":"RUN-0004","brick":"1.1.1.1","attempt":1,"ok":true,"review":{"verdict":"pass","model":"anthropic:claude-sonnet-5-5","same_model":false},"next":"done"}
{"type":"brick_state","run":"RUN-0004","brick":"1.1.1.1","from":"verifying","to":"in_review","attempt":1,"unix":1766300200}
{"type":"brick_gate","run":"RUN-0004","brick":"1.1.1.1","gate":{"gate":"approve_after","status":"awaiting","source":"plan","reason":"a person approves the outcome after it is merged into the run branch","opened_unix":1766300200,"decisions":[]}}
{"type":"review","req":"v1","run":"RUN-0004","brick":{"brick":"1.1.1.1","state":"in_review","merge":"77ab02c1…","…":"every field"},"gate":{"gate":"approve_after","status":"awaiting"},"contract":{"id":"1.1.1.1"},"evidence":{"outcome":"passed"},"diff":"diff --git a/src/limit.rs …","capacity":{"day":"2026-12-22","minutes_per_day":90,"reviewed_today_min":0,"waiting_min":5,"left_min":90,"over":false},"opened_unix":1766300210}
{"type":"brick_gate","req":"d1","run":"RUN-0004","brick":"1.1.1.1","gate":{"gate":"approve_after","status":"approved","decisions":[{"decision":"approve","by":"user:local","minutes":6}]},"review":{"minutes":6,"source":"reported","estimate_min":5}}
{"type":"brick_state","run":"RUN-0004","brick":"1.1.1.1","from":"in_review","to":"done","attempt":1,"unix":1766300580}
{"type":"delivery","run":"RUN-0004","change":"opened","delivery":{"status":"awaiting","target":"main","branch":"nasaq/run-0004","options":[{"method":"pr","available":true,"recommended":true,"reason":"origin is on GitHub and gh is signed in"},{"method":"merge","available":true,"recommended":false,"reason":"merge nasaq/run-0004 into main in this folder"}],"hosting":{"remote":"origin","url":"https://github.com/org/shop.git","github":true,"gh":"signed_in"},"auto":{"enabled":false,"eligible":false,"reasons":["[delivery] auto is off"]},"method":null,"…":"every field"}}
{"type":"run","change":"finished","run":{"id":"RUN-0004","status":"done","delivery":{"status":"awaiting","…":"every field"},"…":"every field of the run"}}
{"type":"run_report","req":"rr","run":"RUN-0004","metrics":{"run_metrics":1,"totals":{"first_pass_yield":1.0,"cost_usd":0.04,"estimate_usd":0.05,"review_min":6,"estimate_review_min":5,"escape_rate":0.0,"…":"every field"},"…":"every field"},"markdown":"# RUN-0004: Login limits\n…","path":".nasaq/runs/RUN-0004/report.md"}
{"type":"ok","req":"g4","run":"RUN-0004"}
{"type":"delivery","run":"RUN-0004","change":"decided","delivery":{"status":"delivering","method":"pr","by":"user:local","…":"every field"}}
{"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"sync","ok":true,"note":"main hasn't moved","unix":1766300600},"delivery":{"…":"every field"}}
{"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"checks","ok":true,"note":"1 project check passed","unix":1766300604},"delivery":{"…":"every field"}}
{"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"records","ok":true,"note":"c3d4e5f6 nasaq: records of RUN-0004","unix":1766300605},"delivery":{"…":"every field"}}
{"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"push","ok":true,"note":"pushed nasaq/run-0004 to origin","unix":1766300607},"delivery":{"…":"every field"}}
{"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"pr","ok":true,"note":"https://github.com/org/shop/pull/12","unix":1766300609},"delivery":{"…":"every field"}}
{"type":"delivery","run":"RUN-0004","change":"step","step":{"step":"prune","ok":true,"note":"1 worktree, 1 brick branch","unix":1766300610},"delivery":{"…":"every field"}}
{"type":"delivery","run":"RUN-0004","change":"delivered","delivery":{"status":"delivered","method":"pr","pr":{"number":12,"url":"https://github.com/org/shop/pull/12","title":"nasaq: Login limits (RUN-0004)","draft":false},"…":"every field"}}
''';

List<String> get _session => _sessionDoc.trim().split('\n');

void main() {
  group('M10: the doc examples', () {
    test('every engine line of the example session parses to its type, none unknown', () {
      final types = [for (final l in _session) parse(l).runtimeType.toString()];
      expect(types, isNot(contains('UnknownMessage')));
      expect(
        types.toSet(),
        containsAll([
          'VerdictMessage',
          'BrickStateMessage',
          'BrickGateMessage',
          'ReviewMessage',
          'RunMessage',
          'DeliveryMessage',
          'RunReportMessage',
          'OkMessage',
        ]),
      );
    });

    test('an approve_after gate, opened and decided with its minutes', () {
      final g = BrickGate.fromJson(jsonc(_gateDoc));
      expect(g.gate, 'approve_after');
      expect(g.afterMerge, isTrue);
      expect(g.awaiting, isTrue);
      expect(g.source, 'plan');
      expect(g.openedUnix, 1766300200);
      final opened = parse(_session[2]) as BrickGateMessage;
      expect(opened.gate.afterMerge, isTrue);
      expect(opened.gate.openedUnix, 1766300200);
      expect(opened.review, isNull);
      final decided = parse(_session[4]) as BrickGateMessage;
      expect(decided.req, 'd1');
      expect(decided.gate.status, 'approved');
      expect(decided.gate.decisions.single.minutes, 6);
      expect(decided.review!.minutes, 6);
      expect(decided.review!.source, 'reported');
      expect(decided.review!.estimateMin, 5);
    });

    test('a verdict that merges first', () {
      final v = parse(_session[0]) as VerdictMessage;
      expect(v.next, 'done');
      final moved = parse(_session[1]) as BrickStateMessage;
      expect(moved.to, 'in_review');
    });

    test('the review: its brick, gate, evidence, diff and capacity', () {
      final r = parse(_session[3]) as ReviewMessage;
      expect(r.req, 'v1');
      expect(r.run, 'RUN-0004');
      expect(r.brick.brick, '1.1.1.1');
      expect(r.brick.state, 'in_review');
      expect(r.brick.merge, startsWith('77ab02c1'));
      expect(r.gate!.afterMerge, isTrue);
      expect(r.contract!.id, '1.1.1.1');
      expect(r.evidence!.outcome, 'passed');
      expect(r.diff, startsWith('diff --git a/src/limit.rs'));
      expect(r.capacity!.day, '2026-12-22');
      expect(r.capacity!.leftMin, 90);
      expect(r.capacity!.over, isFalse);
      expect(r.openedUnix, 1766300210);
    });

    test('a review record and the capacity', () {
      final x = ReviewRecord.fromJson(jsonc(_reviewRecordDoc));
      expect(x.run, 'RUN-0003');
      expect(x.gate, 'review');
      expect(x.decision, 'approve');
      expect(x.minutes, 7);
      expect(x.source, 'measured');
      expect(x.estimateMin, 5);
      expect(x.openedUnix, 1766300200);
      expect(x.decidedUnix, 1766300620);
      expect(x.waitedSecs, 420);
      final c = ReviewCapacity.fromJson(jsonc(_capacityDoc));
      expect(c.day, '2026-12-22');
      expect(c.minutesPerDay, 90);
      expect(c.reviewedTodayMin, 22);
      expect(c.waitingMin, 15);
      expect(c.leftMin, 68);
      expect(c.over, isFalse);
    });

    test('the run metrics, per brick and for the run', () {
      final m = RunMetrics.fromJson(jsonc(_metricsDoc));
      expect(m.schema, 1);
      expect(m.run, 'RUN-0003');
      expect(m.status, 'done');
      expect(m.planRev, 3);
      expect(m.assignRev, 4);
      final b = m.brick('1.1.1.2')!;
      expect(b.title, 'The counter');
      expect(b.firstPass, isTrue);
      expect(b.attempts, 1);
      expect(b.rework, 0);
      expect(b.startRoute, 'fast');
      expect(b.changedRoute, isFalse);
      expect(b.model, 'anthropic:claude-haiku-5-5');
      expect(b.costUsd, 0.031);
      expect(b.estimateUsd, 0.05);
      expect(b.turns, 11);
      expect(b.estimateTurns, 6);
      expect(b.reviewMin, 7);
      expect(b.estimateReviewMin, 5);
      expect(b.gateWaitSecs, 420);
      expect(b.touchSetViolations, 0);
      expect(b.escaped, isFalse);
      final x = m.totals;
      expect(x.bricks, 6);
      expect(x.done, 5);
      expect(x.blocked, 1);
      expect(x.firstPassYield, 0.8);
      expect(x.attempts, 8);
      expect(x.costVsEstimate, 1.21);
      expect(x.reviewVsEstimate, 1.24);
      expect(x.escapeRate, 0.0);
      expect(x.builderUsd, 0.9);
      expect(x.verifierUsd, 0.29);
      expect(x.plannerUsd, 0.02);
      expect(x.secs, 840);
      expect(m.createdUnix, 1766300900);
    });

    test('the run report message', () {
      final r = _session.map(parse).whereType<RunReportMessage>().single;
      expect(r.req, 'rr');
      expect(r.run, 'RUN-0004');
      expect(r.metrics!.totals.firstPassYield, 1.0);
      expect(r.metrics!.totals.reviewMin, 6);
      expect(r.markdown, startsWith('# RUN-0004: Login limits'));
      expect(r.path, '.nasaq/runs/RUN-0004/report.md');
    });

    test('the delivery object', () {
      final d = RunDelivery.fromJson(jsonc(_deliveryDoc));
      expect(d.status, 'awaiting');
      expect(d.decidable, isTrue);
      expect(d.target, 'main');
      expect(d.branch, 'nasaq/run-0003');
      expect(d.options.map((o) => o.method), ['pr', 'merge']);
      expect(d.recommended!.method, 'pr');
      expect(d.option('merge')!.reason, 'merge nasaq/run-0003 into main in this folder');
      expect(d.hosting!.remote, 'origin');
      expect(d.hosting!.github, isTrue);
      expect(d.hosting!.gh, 'signed_in');
      expect(d.auto.enabled, isFalse);
      expect(d.auto.reasons, ['[delivery] auto is off']);
      expect(d.method, isNull);
      expect(d.automatic, isFalse);
      expect(d.comment, isEmpty);
      expect(d.steps.single.step, 'sync');
      expect(d.steps.single.ok, isTrue);
      expect(d.sync, isNull);
      expect(d.merge, isNull);
      expect(d.pr, isNull);
    });

    test('a delivery from G4 opening to the pull request', () {
      final msgs = _session.map(parse).whereType<DeliveryMessage>().toList();
      expect(msgs.map((m) => m.change), [
        'opened',
        'decided',
        'step',
        'step',
        'step',
        'step',
        'step',
        'step',
        'delivered',
      ]);
      final opened = msgs.first;
      expect(opened.run, 'RUN-0004');
      expect(opened.delivery!.recommended!.method, 'pr');
      expect(msgs[1].delivery!.delivering, isTrue);
      expect(msgs[1].delivery!.method, 'pr');
      expect(msgs[1].delivery!.by, 'user:local');
      expect(
        [for (final m in msgs.where((m) => m.change == 'step')) m.step!.step],
        ['sync', 'checks', 'records', 'push', 'pr', 'prune'],
      );
      expect(msgs[2].step!.note, "main hasn't moved");
      final done = msgs.last.delivery!;
      expect(done.delivered, isTrue);
      expect(done.pr!.number, 12);
      expect(done.pr!.url, 'https://github.com/org/shop/pull/12');
      expect(done.pr!.title, 'nasaq: Login limits (RUN-0004)');
      expect(done.pr!.draft, isFalse);
    });

    test('the run carries its delivery and the planner', () {
      expect(parse(_session[6]), isA<DeliveryMessage>(), reason: 'G4 opens before the run says it finished');
      final r = (parse(_session[7]) as RunMessage).run!;
      expect(r.status, 'done');
      expect(r.delivery!.status, 'awaiting');
      final full = ExecutionRun.fromJson(
        obj('{"id":"RUN-0003","status":"done","delivery":null,"planner":{"calls":1,"cost_usd":0.02,"unpriced":false}}'),
      );
      expect(full.delivery, isNull);
      expect(full.planner.calls, 1);
      expect(full.planner.costUsd, 0.02);
    });
  });

  group('M10: tolerant parsing', () {
    test('unknown and extra fields are ignored; missing ones fall back', () {
      final d = RunDelivery.fromJson(
        obj(
          '{"status":"delivered","method":"merge","merge":"abc123def","records":{"sha":"c3d4e5f6"},'
          '"pruned":{"worktrees":2,"branches":["nasaq/run-0003-1.1.1.1"],"kept":[{"branch":"nasaq/run-0003-1.1.1.2","reason":"not in the run branch"}]},'
          '"later":{"x":1},"options":[{"method":"merge","available":true,"extra":true}]}',
        ),
      );
      expect(d.delivered, isTrue);
      expect(d.merge, 'abc123def');
      expect(d.records, 'c3d4e5f6', reason: 'a commit may come as an object');
      expect(d.pruned!.worktrees, 2);
      expect(d.pruned!.kept.single.reason, 'not in the run branch');
      expect(d.options.single.recommended, isFalse);
      expect(d.recommended!.method, 'merge', reason: 'the only available option');
      expect(d.hosting, isNull);
      expect(d.target, '');
      final empty = RunDelivery.fromJson(const {});
      expect(empty.status, 'awaiting');
      expect(empty.options, isEmpty);
      expect(empty.recommended, isNull);
    });

    test('step_started names the step beginning; automatic and the comment', () {
      final m = parse(
        '{"type":"delivery","run":"RUN-0004","change":"step_started","step":{"step":"checks","ok":true,"note":"","unix":1766300601},'
        '"delivery":{"status":"delivering","method":"merge","by":"policy:auto-delivery","automatic":true,"comment":"Ship it",'
        '"steps":[{"step":"sync","ok":true,"note":"main hasn\'t moved","unix":1766300600}],'
        '"records":"c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2","sync":{"moved":false,"target_head":"4be1c2d9a0f1e2d3c4b5a6978877665544332211","merge":null,"conflicts":[]}}}',
      ) as DeliveryMessage;
      expect(m.change, 'step_started');
      expect(m.step!.step, 'checks');
      final d = m.delivery!;
      expect(d.steps.map((s) => s.step), ['sync'], reason: 'only finished steps');
      expect(d.automatic, isTrue);
      expect(d.by, 'policy:auto-delivery');
      expect(d.comment, 'Ship it');
      expect(d.records, hasLength(40));
      expect(d.sync!.targetHead, hasLength(40));
      expect(d.sync!.merge, isNull);
    });

    test('a delivery message with no G4, and one from a waves run', () {
      final none = parse('{"type":"delivery","req":"g","run":"RUN-0005","delivery":null}') as DeliveryMessage;
      expect(none.delivery, isNull);
      expect(none.change, isNull);
      final live = parse(
        '{"type":"delivery","run":"RUN-0003","live_seq":210,"change":"conflict","delivery":{"status":"conflict","sync":{"moved":true,"target_head":"aa11","conflicts":["src/shared.rs"]},"error":"1 file conflicts"},"new":1}',
      ) as DeliveryMessage;
      expect(live.liveSeq, 210);
      expect(live.delivery!.sync!.conflicts, ['src/shared.rs']);
      expect(live.delivery!.sync!.moved, isTrue);
      expect(live.delivery!.decidable, isTrue);
      expect(live.delivery!.error, '1 file conflicts');
    });

    test('a run report before the run ended', () {
      final r = parse(
        '{"type":"run_report","req":"x","run":"RUN-0001","metrics":null,"markdown":"","path":""}',
      ) as RunReportMessage;
      expect(r.metrics, isNull);
      expect(r.markdown, isEmpty);
      final m = RunMetrics.fromJson(
        obj('{"run":"RUN-0001","totals":{"first_pass_yield":null,"cost_usd":"0.5","estimate_usd":0.25}}'),
      );
      expect(m.totals.firstPassYield, isNull);
      expect(m.totals.costVsEstimate, 2.0, reason: 'worked out when the ratio is missing');
      expect(m.totals.reviewVsEstimate, isNull);
      expect(m.bricks, isEmpty);
    });

    test('capacity without left_min works it out; a review with a brick code', () {
      final c = ReviewCapacity.fromJson(obj('{"minutes_per_day":90,"reviewed_today_min":100}'));
      expect(c.leftMin, 0);
      expect(c.over, isFalse);
      final unset = ReviewCapacity.fromJson(obj('{"reviewed_today_min":30}'));
      expect(unset.minutesPerDay, 90, reason: 'unset means 90');
      expect(unset.leftMin, 60);
      final none = ReviewCapacity.fromJson(obj('{"minutes_per_day":0,"reviewed_today_min":0}'));
      expect(none.none, isTrue);
      expect(none.leftMin, 0);
      final r = parse(
        '{"type":"review","req":"v","run":"RUN-0001","brick":"1.1.1.1","gate":null,"diff":""}',
      ) as ReviewMessage;
      expect(r.brick.brick, '1.1.1.1');
      expect(r.gate, isNull);
      expect(r.evidence, isNull);
      expect(r.capacity, isNull);
    });

    test('the review queue has M10 fields and capacity; an M8 queue still reads', () {
      final q = parse(
        '{"type":"review_queue","req":"q","items":[{"run":"RUN-0004","brick":"1.1.1.1","title":"Limiter","gate":"approve_after",'
        '"since_unix":1766300200,"opened_unix":1766300200,"waiting_secs":420,"fits_today":false,"merge":"77ab02c1","estimate_min":5,'
        '"review_min":5,"builder":{"model":"m1","route":"fast"},"verifier":{"model":"m2","same_model":false},"attempt":2,"cost_usd":0.04,"zzz":[]}],'
        '"capacity":{"day":"2026-12-22","minutes_per_day":90,"reviewed_today_min":88,"waiting_min":5,"left_min":2,"over":true}}',
      ) as ReviewQueueMessage;
      final i = q.items.single;
      expect(i.gate, 'approve_after');
      expect(i.fitsToday, isFalse);
      expect(i.merge, '77ab02c1');
      expect(i.minutes, 5);
      expect(i.waitingSecs, 420);
      expect(i.waitingFrom, 1766300200);
      expect(i.builder.model, 'm1');
      expect(i.attempt, 2);
      expect(i.costUsd, 0.04);
      expect(q.capacity!.over, isTrue);
      final old = parse(
        '{"type":"review_queue","req":"q","items":[{"run":"RUN-0001","brick":"0.1.1.1","gate":"review","since_unix":5}]}',
      ) as ReviewQueueMessage;
      expect(old.capacity, isNull);
      expect(old.items.single.fitsToday, isNull);
      expect(old.items.single.waitingFrom, 5);
    });

    test('reviews list', () {
      final r = parse(
        '{"type":"reviews","req":"l","items":[{"run":"RUN-0001","brick":"0.1.1.1","gate":"review","decision":"send_back","minutes":3,"source":"estimate"}],"capacity":{"day":"2026-12-22"}}',
      ) as ReviewsMessage;
      expect(r.items.single.decision, 'send_back');
      expect(r.items.single.waitedSecs, isNull);
      expect(r.capacity!.minutesPerDay, 90);
      expect(r.capacity!.leftMin, 90);
    });

    test('a brick run keeps its gates in their order, approve_after last', () {
      final b = BrickRun.fromJson(
        obj('{"brick":"1","gates":[{"gate":"approve_after"},{"gate":"approve_before","status":"approved"}]}'),
      );
      final next = b.withGate(const BrickGate(gate: 'review', status: 'awaiting'));
      expect(next.gates.map((g) => g.gate), ['approve_before', 'review', 'approve_after']);
    });

    test('a shortened run push keeps the delivery it leaves out', () {
      final r = ExecutionRun.fromJson(obj('{"id":"RUN-0004","status":"done","delivery":{"status":"awaiting"}}'));
      final next = r.mergedWith(obj('{"id":"RUN-0004","status":"done"}'));
      expect(next.delivery!.status, 'awaiting');
      final cleared = r.mergedWith(obj('{"id":"RUN-0004","status":"done","delivery":null}'));
      expect(cleared.delivery, isNull);
      expect(r.withDelivery(null).delivery, isNull);
    });

    test('run_send_back has the planner call cost', () {
      final m = parse(
        '{"type":"run_send_back","run":"RUN-0003","brick":"1.1.2.3","proposal":"P-0004","cost_usd":0.02}',
      ) as RunSendBackMessage;
      expect(m.costUsd, 0.02);
      final unpriced =
          parse('{"type":"run_send_back","run":"RUN-0003","brick":"1.1.2.3","cost_usd":null}') as RunSendBackMessage;
      expect(unpriced.costUsd, isNull);
    });
  });

  group('M10: commands', () {
    test('delivery, report, review and reviews', () {
      expect(fields(EngineCommand.getDelivery()), {'cmd': 'get_delivery', 'req': 'r1'});
      expect(fields(EngineCommand.getDelivery(run: 'RUN-0004'))['run'], 'RUN-0004');
      expect(
        fields(EngineCommand.decideDelivery('pr', run: 'RUN-0004', title: ' Limits ', draft: true, by: 'user:local')),
        {
          'cmd': 'decide_delivery',
          'run': 'RUN-0004',
          'decision': 'pr',
          'title': 'Limits',
          'draft': true,
          'by': 'user:local',
          'req': 'r1',
        },
      );
      final merge = fields(EngineCommand.decideDelivery('merge', title: '', draft: true));
      expect(merge.containsKey('title'), isFalse);
      expect(merge.containsKey('draft'), isFalse, reason: 'draft is for a pull request only');
      expect(fields(EngineCommand.decideDelivery('hold'))['decision'], 'hold');
      expect(
        fields(EngineCommand.decideDelivery('merge', comment: ' after the freeze '))['comment'],
        'after the freeze',
      );
      expect(fields(EngineCommand.decideDelivery('merge', comment: '  ')).containsKey('comment'), isFalse);
      expect(fields(EngineCommand.getRunReport(run: 'RUN-0004')), {
        'cmd': 'get_run_report',
        'run': 'RUN-0004',
        'req': 'r1',
      });
      expect(fields(EngineCommand.getReview('1.1.1.1')), {'cmd': 'get_review', 'brick': '1.1.1.1', 'req': 'r1'});
      expect(fields(EngineCommand.listReviews(day: '2026-12-22', limit: 50)), {
        'cmd': 'list_reviews',
        'day': '2026-12-22',
        'limit': 50,
        'req': 'r1',
      });
    });

    test('decide_brick_gate at approve_after with the minutes', () {
      expect(fields(EngineCommand.decideBrickGate('1.1.1.1', gate: 'approve_after', decision: 'approve', minutes: 6)), {
        'cmd': 'decide_brick_gate',
        'brick': '1.1.1.1',
        'gate': 'approve_after',
        'decision': 'approve',
        'minutes': 6,
        'req': 'r1',
      });
      expect(
        fields(EngineCommand.decideBrickGate('1', gate: 'review', decision: 'approve')).containsKey('minutes'),
        isFalse,
      );
    });
  });
}
