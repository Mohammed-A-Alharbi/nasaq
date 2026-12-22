import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

EngineMessage parse(String line) => EngineMessage.parseLine(line);

Map<String, dynamic> fields(EngineCommand c) => (jsonDecode(c.encode(req: 'r1')) as Map).cast<String, dynamic>();

// The examples of engine-protocol.md § Execution, verbatim where they are JSON; the `jsonc` blocks
// with their comments taken out.
const _runDoc = '''
{
  "run_state": 1,
  "id": "RUN-0001",
  "mode": "single",
  "status": "waiting",
  "snapshot": { "request": "REQ-0001", "plan_rev": 2, "assign_rev": 3, "env_plan": 1,
                "env_lock": "sha256:…",
                "target": "main", "base": "4be1c2d9…", "branch": "nasaq/run-0001" },
  "bricks": [ BRICK ],
  "waiting": [{ "brick": "1.1.1.1", "gate": "review" }],
  "cost_usd": 0.042,
  "cap_usd": 20,
  "unpriced": false,
  "warnings": ["2 uncommitted changes in your branch aren't in the run"],
  "by": "user:local", "started_unix": 1766300000, "updated_unix": 1766300084, "finished_unix": null,
  "error": null
}''';

const _brickDoc = '''
{
  "brick": "1.1.1.1", "title": "Login rate-limit middleware",
  "state": "in_review",
  "attempt": 1, "max_attempts": 3,
  "branch": "nasaq/run-0001-1.1.1.1",
  "base": "4be1c2d9…",
  "head": "9f3e1a27…",
  "merge": null,
  "builder": { "model": "anthropic:claude-haiku-5-5", "route": "fast", "autonomy": 3, "mode": "auto" },
  "verifier": { "model": "anthropic:claude-sonnet-5-5", "same_model": false, "reason": null },
  "gates": [ GATE ],
  "limits": { "turns": 28, "cost_usd": 3.0, "minutes": 30 },
  "used": { "turns": 11, "input_tokens": 48210, "output_tokens": 3120, "builder_usd": 0.021,
            "verifier_usd": 0.011, "cost_usd": 0.032, "secs": 84 },
  "outcome": null,
  "reason": null,
  "history": [{ "state": "dispatched", "attempt": 1, "unix": 1766300001, "note": "" }],
  "evidence": ".nasaq/evidence/1.1.1.1/"
}''';

const _gateDoc = '''
{ "gate": "review",
  "status": "awaiting",
  "source": "same_model",
  "reason": "Only one model is connected: the review ran on the builder's model, so a person reviews it",
  "decisions": [{ "decision": "approve", "by": "user:local", "comment": "", "unix": 1766300100 }] }''';

const _reportDoc = '''
{ "summary": "Added a 5-per-minute limit on POST /auth/login",
  "changes": [{ "path": "src/auth/limit.rs", "why": "the limiter" }],
  "acceptance": [{ "item": 1, "how": "tests/limit.rs checks the 6th try gets 429" }],
  "checks_run": ["cargo test"], "risks": ["memory grows with IPs"], "follow_ups": [], "asas": [] }''';

const _checkDoc = '''
{ "id": "acceptance:1",
  "kind": "acceptance",
  "text": "6th try gets 429",
  "command": "cargo test",
  "ok": true, "severity": "error",
  "exit_code": 0, "timed_out": false, "ms": 4120,
  "output_tail": "test result: ok. 4 passed…",
  "findings": [] }''';

const _reviewDoc = '''
{ "verdict": "pass",
  "acceptance": [{ "item": 1, "verdict": "met", "evidence": "tests/limit.rs:14 asserts 429" }],
  "risks": [], "missing_tests": [], "false_fix": { "suspected": false, "why": "" },
  "reasons": ["Every item is met and tested"],
  "model": "anthropic:claude-sonnet-5-5", "same_model": false, "cost_usd": 0.011,
  "skipped": null }''';

const _evidenceDoc = '''
{ "evidence": 1, "brick": "1.1.1.1", "run": "RUN-0001", "attempt": 1,
  "outcome": "passed",
  "commits": { "base": "4be1c2d9…", "head": "9f3e1a27…",
               "list": [{ "sha": "9f3e1a27…", "message": "nasaq(1.1.1.1): add the limiter", "unix": 1766300050 }] },
  "diff": { "files": [{ "path": "src/auth/limit.rs", "status": "added", "added": 42, "removed": 0 }],
            "added": 42, "removed": 0, "patch": "diff.patch", "truncated": false },
  "checks": [ CHECK ], "review": REVIEW, "report": REPORT,
  "context": { "files": ["src/main.rs"], "sources": ["SRC1"], "chars": 9120, "cut": [] },
  "models": { "builder": "anthropic:claude-haiku-5-5", "verifier": "anthropic:claude-sonnet-5-5", "same_model": false },
  "cost": { "builder_usd": 0.021, "verifier_usd": 0.011, "total_usd": 0.032, "input_tokens": 48210, "output_tokens": 3120, "unpriced": false },
  "timings": { "build_secs": 61, "verify_secs": 19, "review_secs": 4, "started_unix": 1766300001, "finished_unix": 1766300085 },
  "attempts": [{ "attempt": 1, "outcome": "passed", "reason": null, "unix": 1766300085 }],
  "created_unix": 1766300085 }''';

String get _brickJson => _brickDoc.replaceFirst('GATE', _gateDoc);
String get _runJson => _runDoc.replaceFirst('BRICK', _brickJson);
String get _evidenceJson =>
    _evidenceDoc.replaceFirst('CHECK', _checkDoc).replaceFirst('REVIEW', _reviewDoc).replaceFirst('REPORT', _reportDoc);

/// The example session of § Execution, verbatim (engine → front end lines only).
const _example = [
  '{"type":"ok","req":"r1","run":"RUN-0001"}',
  '{"type":"run","change":"started","run":{"id":"RUN-0001","status":"running","mode":"single","bricks":[{"brick":"1.1.1.1","state":"ready","attempt":0}]}}',
  '{"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"ready","to":"dispatched","attempt":1,"unix":1766300001}',
  '{"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"dispatched","to":"building","attempt":1,"unix":1766300002}',
  '{"type":"build_step","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"step":{"kind":"tool","id":"t1","tool":"fs_edit","subject":"src/lib.rs","phase":"end","ok":true,"output":"Edited src/lib.rs"}}',
  '{"type":"build_step","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"step":{"kind":"commit","sha":"9f3e1a27","message":"nasaq(1.1.1.1): add the limiter","files":["src/lib.rs"]}}',
  '{"type":"budget","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"turns":2,"max_turns":28,"brick_usd":0.004,"brick_cap_usd":3.0,"run_usd":0.004,"run_cap_usd":20,"secs":9,"max_secs":1800,"unpriced":false}',
  '{"type":"check_result","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"layer":"self","check":{"id":"acceptance:1","kind":"acceptance","command":"cargo test","ok":true}}',
  '{"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"building","to":"verifying","attempt":1,"unix":1766300040}',
  '{"type":"check_result","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"layer":1,"check":{"id":"false_fix","kind":"false_fix","ok":true,"findings":[]}}',
  '{"type":"verdict","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"ok":true,"review":{"verdict":"pass","model":"anthropic:claude-sonnet-5-5","same_model":false},"next":"in_review"}',
  '{"type":"brick_gate","run":"RUN-0001","brick":"1.1.1.1","gate":{"gate":"review","status":"awaiting","source":"risk","decisions":[]}}',
  '{"type":"run","change":"waiting","run":{"id":"RUN-0001","status":"waiting","waiting":[{"brick":"1.1.1.1","gate":"review"}]}}',
  '{"type":"brick_gate","req":"r2","run":"RUN-0001","brick":"1.1.1.1","gate":{"gate":"review","status":"approved","decisions":[{"decision":"approve","by":"user:local"}]}}',
  '{"type":"brick_state","run":"RUN-0001","brick":"1.1.1.1","from":"in_review","to":"done","attempt":1,"unix":1766300100}',
  '{"type":"run","change":"finished","run":{"id":"RUN-0001","status":"done"}}',
];

/// The build steps of § Execution, one per kind.
const _steps = [
  '{ "kind": "tool", "id": "t3", "tool": "fs_edit", "subject": "src/auth/limit.rs", "phase": "end", "ok": true, "output": "Edited…" }',
  '{ "kind": "text", "text": "The limiter goes in its own module…" }',
  '{ "kind": "commit", "sha": "9f3e1a27…", "message": "nasaq(1.1.1.1): add the limiter", "files": ["src/auth/limit.rs"] }',
  '{ "kind": "approval", "id": "a1", "tool": "shell_run", "subject": "cargo add governor", "reason": "runs a command" }',
  '{ "kind": "retry", "attempt": 1, "wait_secs": 2, "error": "rate limited" }',
  '{ "kind": "report", "report": REPORT }',
  '{ "kind": "limit", "limit": "turns", "used": 28, "max": 28 }',
  '{ "kind": "refused", "tool": "fs_write", "subject": "src/other.rs", "reason": "outside the brick\'s touch set" }',
];

void main() {
  group('commands', () {
    test('every execution command carries its fields', () {
      expect(fields(EngineCommand.runStart('1.1.1.1')), {'cmd': 'run_start', 'req': 'r1', 'brick': '1.1.1.1'});
      expect(fields(EngineCommand.runStart('1.1.1.1', dryRun: true, by: 'user:local'))..remove('req'), {
        'cmd': 'run_start',
        'brick': '1.1.1.1',
        'dry_run': true,
        'by': 'user:local',
      });
      expect(fields(EngineCommand.getRun()), {'cmd': 'get_run', 'req': 'r1'});
      expect(fields(EngineCommand.getRun(run: 'RUN-0001'))['run'], 'RUN-0001');
      expect(fields(EngineCommand.listRuns()), {'cmd': 'list_runs', 'req': 'r1'});
      expect(fields(EngineCommand.runStop(run: 'RUN-0001')), {'cmd': 'run_stop', 'req': 'r1', 'run': 'RUN-0001'});
      expect(fields(EngineCommand.getBrickRun('1.1.1.1')), {'cmd': 'get_brick_run', 'req': 'r1', 'brick': '1.1.1.1'});
      expect(
        fields(
          EngineCommand.decideBrickGate(
            '1.1.1.1',
            gate: 'review',
            decision: 'send_back',
            comment: '  cover a cap of 0  ',
            by: 'user:local',
            run: 'RUN-0001',
            continueRun: false,
          ),
        )..remove('req'),
        {
          'cmd': 'decide_brick_gate',
          'brick': '1.1.1.1',
          'gate': 'review',
          'decision': 'send_back',
          'comment': 'cover a cap of 0',
          'by': 'user:local',
          'run': 'RUN-0001',
          'continue': false,
        },
      );
      expect(fields(EngineCommand.decideBrickGate('1.1.1.1', gate: 'review', decision: 'approve', comment: ' ')), {
        'cmd': 'decide_brick_gate',
        'req': 'r1',
        'brick': '1.1.1.1',
        'gate': 'review',
        'decision': 'approve',
      });
      expect(fields(EngineCommand.sendBackBrick('1.2.1.1', ' remove the key ')), {
        'cmd': 'send_back_brick',
        'req': 'r1',
        'brick': '1.2.1.1',
        'note': 'remove the key',
      });
      expect(fields(EngineCommand.retryBrick('1.2.1.1')), {'cmd': 'retry_brick', 'req': 'r1', 'brick': '1.2.1.1'});
      expect(fields(EngineCommand.retryBrick('1.2.1.1', note: 'read the env', run: 'RUN-0002'))..remove('req'), {
        'cmd': 'retry_brick',
        'brick': '1.2.1.1',
        'note': 'read the env',
        'run': 'RUN-0002',
      });
      expect(fields(EngineCommand.skipBrick('1.2.1.1', 'later')), {
        'cmd': 'skip_brick',
        'req': 'r1',
        'brick': '1.2.1.1',
        'reason': 'later',
      });
      expect(
        fields(
          EngineCommand.approveBuildStep(
            run: 'RUN-0001',
            brick: '1.1.2.1',
            id: 'a1',
            decision: ApprovalDecision.always,
          ),
        ),
        {
          'cmd': 'approve_build_step',
          'req': 'r1',
          'run': 'RUN-0001',
          'brick': '1.1.2.1',
          'id': 'a1',
          'decision': 'always',
        },
      );
      expect(fields(EngineCommand.getEvidence('1.1.1.1')), {'cmd': 'get_evidence', 'req': 'r1', 'brick': '1.1.1.1'});
      expect(fields(EngineCommand.getEvidence('1.1.1.1', diff: true))['diff'], isTrue);
      expect(fields(EngineCommand.listReviewQueue()), {'cmd': 'list_review_queue', 'req': 'r1'});
    });
  });

  group('the run', () {
    test('a run with a brick and its gate, as the doc writes them', () {
      final m = parse('{"type":"run","req":"r1","run":$_runJson}') as RunMessage;
      expect(m.req, 'r1');
      final run = m.run!;
      expect(run.schema, 1);
      expect(run.id, 'RUN-0001');
      expect(run.mode, 'single');
      expect(run.status, 'waiting');
      expect(run.running, isFalse);
      expect(run.snapshot.request, 'REQ-0001');
      expect(run.snapshot.planRev, 2);
      expect(run.snapshot.assignRev, 3);
      expect(run.snapshot.envPlan, 1);
      expect(run.snapshot.target, 'main');
      expect(run.branch, 'nasaq/run-0001');
      expect(run.waiting.single.brick, '1.1.1.1');
      expect(run.waiting.single.gate, 'review');
      expect(run.costUsd, 0.042);
      expect(run.capUsd, 20);
      expect(run.warnings.single, contains('uncommitted'));
      expect(run.by, 'user:local');
      expect(run.finishedUnix, isNull);
      final b = run.brick('1.1.1.1')!;
      expect(b.title, 'Login rate-limit middleware');
      expect(b.state, 'in_review');
      expect(b.attempt, 1);
      expect(b.maxAttempts, 3);
      expect(b.branch, 'nasaq/run-0001-1.1.1.1');
      expect(b.head, '9f3e1a27…');
      expect(b.merge, isNull);
      expect(b.builder.model, 'anthropic:claude-haiku-5-5');
      expect(b.builder.route, 'fast');
      expect(b.builder.autonomy, 3);
      expect(b.builder.mode, 'auto');
      expect(b.verifier.model, 'anthropic:claude-sonnet-5-5');
      expect(b.verifier.sameModel, isFalse);
      expect(b.limits.turns, 28);
      expect(b.limits.costUsd, 3.0);
      expect(b.limits.minutes, 30);
      expect(b.used.turns, 11);
      expect(b.used.inputTokens, 48210);
      expect(b.used.costUsd, 0.032);
      expect(b.used.secs, 84);
      expect(b.history.single.state, 'dispatched');
      expect(b.evidence, '.nasaq/evidence/1.1.1.1/');
      final g = b.awaitingGate!;
      expect(g.gate, 'review');
      expect(g.source, 'same_model');
      expect(g.raisedForSameModel, isTrue);
      expect(g.reason, contains('Only one model'));
      expect(g.decisions.single.by, 'user:local');
      expect(g.decisions.single.unix, 1766300100);
    });

    test('a shortened push keeps what it leaves out', () {
      final full = (parse('{"type":"run","req":"r1","run":$_runJson}') as RunMessage).run!;
      final push = parse(_example.last) as RunMessage;
      expect(push.change, 'finished');
      final merged = full.mergedWith(push.raw!);
      expect(merged.status, 'done');
      expect(merged.bricks.single.brick, '1.1.1.1');
      expect(merged.branch, 'nasaq/run-0001');
      expect(merged.costUsd, 0.042);
      // A push whose bricks are shortened keeps each brick's details.
      final started = parse(_example[1]) as RunMessage;
      final kept = full.mergedWith(started.raw!);
      expect(kept.bricks.single.state, 'ready');
      expect(kept.bricks.single.builder.model, 'anthropic:claude-haiku-5-5');
    });

    test('no run yet', () {
      final m = parse('{"type":"run","req":"r1","run":null}') as RunMessage;
      expect(m.run, isNull);
    });

    test('runs, the review queue and a dry run', () {
      final runs = parse(
        '{"type":"runs","req":"r1","items":[{"id":"RUN-0002","status":"blocked","bricks":["1.2.1.1"],"cost_usd":0.05,"started_unix":5,"finished_unix":9}]}',
      ) as RunsMessage;
      expect(runs.items.single.id, 'RUN-0002');
      expect(runs.items.single.bricks, ['1.2.1.1']);
      expect(runs.items.single.costUsd, 0.05);
      final q = parse(
        '{"type":"review_queue","req":"r1","items":[{"run":"RUN-0001","brick":"1.1.1.1","title":"Login rate-limit middleware","gate":"review","since_unix":1766300084,"same_model":true,"risk":"medium","review_min":20,"evidence":".nasaq/evidence/1.1.1.1/"}]}',
      ) as ReviewQueueMessage;
      final i = q.items.single;
      expect(i.run, 'RUN-0001');
      expect(i.gate, 'review');
      expect(i.sameModel, isTrue);
      expect(i.risk, 'medium');
      expect(i.reviewMin, 20);
      final p = parse(
        '{"type":"run_preflight","req":"r1","ok":false,"problems":["1.1.1.2 depends on 1.1.1.1, which is not done yet"],"warnings":[],"brick":"1.1.1.2",'
        '"builder":{"model":"anthropic:claude-sonnet-5-5","route":"balanced","autonomy":3,"mode":"auto"},'
        '"verifier":{"model":"anthropic:claude-opus-5-5","same_model":false,"reason":null},'
        '"gates":[{"gate":"review","status":"pending","source":"risk","decisions":[]}],'
        '"limits":{"turns":65,"cost_usd":3.0,"minutes":30},'
        '"checks":[{"id":"acceptance:1","kind":"acceptance","command":"cargo test"},{"id":"secret_scan","kind":"secret_scan","command":null}],'
        '"run_branch":"nasaq/run-0002"}',
      ) as RunPreflightMessage;
      expect(p.ok, isFalse);
      expect(p.problems.single, contains('depends on'));
      expect(p.builder.route, 'balanced');
      expect(p.verifier.model, 'anthropic:claude-opus-5-5');
      expect(p.gates.single.source, 'risk');
      expect(p.limits.turns, 65);
      expect(p.checks.map((c) => c.kind), ['acceptance', 'secret_scan']);
      expect(p.checks.last.command, isNull);
      expect(p.runBranch, 'nasaq/run-0002');
    });
  });

  group('live messages', () {
    test('the example session parses line by line', () {
      final msgs = [for (final l in _example) parse(l)];
      expect(msgs.whereType<UnknownMessage>(), isEmpty);
      expect((msgs[0] as OkMessage).run, 'RUN-0001');
      final started = msgs[1] as RunMessage;
      expect(started.change, 'started');
      expect(started.run!.bricks.single.attempt, 0);
      final s1 = msgs[2] as BrickStateMessage;
      expect(
        (s1.run, s1.brick, s1.from, s1.to, s1.attempt, s1.unix),
        ('RUN-0001', '1.1.1.1', 'ready', 'dispatched', 1, 1766300001),
      );
      final tool = msgs[4] as BuildStepMessage;
      expect(tool.attempt, 1);
      expect(tool.step.kind, 'tool');
      expect(tool.step.phase, 'end');
      expect(tool.step.ok, isTrue);
      expect(tool.step.output, 'Edited src/lib.rs');
      final commit = (msgs[5] as BuildStepMessage).step;
      expect(commit.sha, '9f3e1a27');
      expect(commit.files, ['src/lib.rs']);
      final budget = msgs[6] as BudgetMessage;
      expect(budget.turns, 2);
      expect(budget.maxTurns, 28);
      expect(budget.brickUsd, 0.004);
      expect(budget.brickCapUsd, 3.0);
      expect(budget.runUsd, 0.004);
      expect(budget.runCapUsd, 20);
      expect(budget.secs, 9);
      expect(budget.maxSecs, 1800);
      final self = msgs[7] as CheckResultMessage;
      expect(self.layer, 'self');
      expect(self.selfCheck, isTrue);
      expect(self.check.id, 'acceptance:1');
      expect(self.check.ok, isTrue);
      final layer1 = msgs[9] as CheckResultMessage;
      // The doc sends layer 1 as a number.
      expect(layer1.layer, '1');
      expect(layer1.check.kind, 'false_fix');
      final v = msgs[10] as VerdictMessage;
      expect(v.ok, isTrue);
      expect(v.review!.passed, isTrue);
      expect(v.review!.model, 'anthropic:claude-sonnet-5-5');
      expect(v.next, 'in_review');
      final opened = msgs[11] as BrickGateMessage;
      expect(opened.req, isNull);
      expect(opened.gate.awaiting, isTrue);
      expect(opened.gate.source, 'risk');
      final waiting = msgs[12] as RunMessage;
      expect(waiting.run!.waiting.single.gate, 'review');
      final decided = msgs[13] as BrickGateMessage;
      expect(decided.req, 'r2');
      expect(decided.gate.status, 'approved');
      expect(decided.gate.decisions.single.decision, 'approve');
      expect((msgs[14] as BrickStateMessage).to, 'done');
      expect((msgs[15] as RunMessage).run!.status, 'done');
    });

    test('every kind of build step', () {
      final steps = [
        for (final l in _steps)
          BuildStep.fromJson((jsonDecode(l.replaceFirst('REPORT', _reportDoc)) as Map).cast<String, dynamic>()),
      ];
      expect(steps.map((s) => s.kind), ['tool', 'text', 'commit', 'approval', 'retry', 'report', 'limit', 'refused']);
      expect(steps[0].subject, 'src/auth/limit.rs');
      expect(steps[1].text, startsWith('The limiter'));
      expect(steps[2].message, 'nasaq(1.1.1.1): add the limiter');
      expect(steps[3].id, 'a1');
      expect(steps[3].reason, 'runs a command');
      expect((steps[4].attempt, steps[4].waitSecs, steps[4].error), (1, 2, 'rate limited'));
      final r = steps[5].report!;
      expect(r.summary, startsWith('Added a 5-per-minute'));
      expect(r.changes.single.path, 'src/auth/limit.rs');
      expect(r.acceptance.single.how, contains('429'));
      expect(r.checksRun, ['cargo test']);
      expect(r.risks.single, 'memory grows with IPs');
      expect((steps[6].limit, steps[6].used, steps[6].max), ('turns', 28, 28));
      expect(steps[7].reason, contains('touch set'));
      // A tool's start has no `ok`.
      final start = BuildStep.fromJson({'kind': 'tool', 'id': 't1', 'tool': 'fs_edit', 'phase': 'start'});
      expect(start.open, isTrue);
      expect(start.ok, isNull);
    });

    test('a check result with findings, and a warning', () {
      final c = CheckResult.fromJson((jsonDecode(_checkDoc) as Map).cast<String, dynamic>());
      expect((c.id, c.kind, c.text, c.command), ('acceptance:1', 'acceptance', '6th try gets 429', 'cargo test'));
      expect((c.ok, c.severity, c.exitCode, c.timedOut, c.ms), (true, 'error', 0, false, 4120));
      expect(c.outputTail, startsWith('test result'));
      final ff = CheckResult.fromJson({
        'id': 'false_fix',
        'ok': false,
        'findings': [
          {'path': 'tests/caps.rs', 'line': 31, 'rule': 'skip_marker', 'message': '#[ignore] added'},
        ],
      });
      expect(ff.kind, 'false_fix');
      expect(ff.failed, isTrue);
      expect(ff.findings.single.where, 'tests/caps.rs:31');
      final size = CheckResult.fromJson({'id': 'diff_size', 'ok': false, 'severity': 'warning'});
      expect(size.warned, isTrue);
      expect(size.failed, isFalse);
    });

    test('a review, and one that was skipped', () {
      final r = BrickReview.fromJson((jsonDecode(_reviewDoc) as Map).cast<String, dynamic>());
      expect(r.passed, isTrue);
      expect(r.acceptance.single.verdict, 'met');
      expect(r.acceptance.single.evidence, contains('429'));
      expect(r.falseFix, isFalse);
      expect(r.reasons.single, 'Every item is met and tested');
      expect(r.sameModel, isFalse);
      expect(r.costUsd, 0.011);
      expect(r.skipped, isNull);
      final v = parse(
        '{"type":"verdict","run":"RUN-0001","brick":"1.1.1.1","attempt":1,"ok":false,"review":{"verdict":"rework","skipped":"layer 1 failed"},"next":"rework"}',
      ) as VerdictMessage;
      expect(v.ok, isFalse);
      expect(v.review!.skipped, 'layer 1 failed');
      expect(v.next, 'rework');
    });
  });

  group('details and evidence', () {
    test('the evidence pack as the doc writes it', () {
      final m = parse(
        '{"type":"evidence","req":"r1","brick":"1.1.1.1","path":".nasaq/evidence/1.1.1.1/","evidence":$_evidenceJson,"files":["evidence.yaml","diff.patch","README.md"],"diff":"diff --git a/x b/x"}',
      ) as EvidenceMessage;
      expect(m.path, '.nasaq/evidence/1.1.1.1/');
      expect(m.files, hasLength(3));
      expect(m.diff, startsWith('diff --git'));
      final e = m.evidence!;
      expect((e.schema, e.brick, e.run, e.attempt, e.outcome), (1, '1.1.1.1', 'RUN-0001', 1, 'passed'));
      expect(e.commits.list.single.message, 'nasaq(1.1.1.1): add the limiter');
      expect(e.diff.files.single.path, 'src/auth/limit.rs');
      expect(e.diff.files.single.status, 'added');
      expect((e.diff.added, e.diff.removed, e.diff.truncated), (42, 0, false));
      expect(e.checks.single.id, 'acceptance:1');
      expect(e.review!.verdict, 'pass');
      expect(e.report!.summary, isNotEmpty);
      expect(e.context.files, ['src/main.rs']);
      expect(e.context.chars, 9120);
      expect(e.models.builder, 'anthropic:claude-haiku-5-5');
      expect(e.models.verifier, 'anthropic:claude-sonnet-5-5');
      expect(e.cost.builderUsd, 0.021);
      expect(e.cost.verifierUsd, 0.011);
      expect(e.cost.totalUsd, 0.032);
      expect(e.cost.inputTokens, 48210);
      expect((e.timings.buildSecs, e.timings.verifySecs, e.timings.reviewSecs), (61, 19, 4));
      expect(e.attempts.single.outcome, 'passed');
      expect(e.createdUnix, 1766300085);
    });

    test('no evidence yet', () {
      final m = parse(
        '{"type":"evidence","req":"r1","brick":"1.2.1.1","path":".nasaq/evidence/1.2.1.1/","evidence":null,"files":[]}',
      ) as EvidenceMessage;
      expect(m.evidence, isNull);
      expect(m.diff, isNull);
    });

    test('a brick run with its contract and report', () {
      final m = parse(
        '{"type":"brick_run","req":"r1","run":"RUN-0001","brick":$_brickJson,'
        '"contract":{"id":"1.1.1.1","type":"brick","title":"Login rate-limit middleware","status":"in_review","touches":["src/auth/"],"risk":"medium"},'
        '"assignment":null,"checks":[$_checkDoc],"review":$_reviewDoc,"report":$_reportDoc,'
        '"commits":{"base":"4be1c2d9…","head":"9f3e1a27…","list":[]},"context":{"files":[],"sources":[],"chars":10,"cut":["docs/big.md"]}}',
      ) as BrickRunMessage;
      expect(m.run, 'RUN-0001');
      expect(m.brick.state, 'in_review');
      expect(m.contract!.touches, ['src/auth/']);
      expect(m.contract!.frozen, isTrue);
      expect(m.assignment, isNull);
      expect(m.checks.single.ok, isTrue);
      expect(m.review!.passed, isTrue);
      expect(m.report!.changes, hasLength(1));
      expect(m.commits.head, '9f3e1a27…');
      expect(m.context.cut, ['docs/big.md']);
    });

    test('unknown fields are ignored and missing ones fall back', () {
      final m = parse('{"type":"brick_state","brick":"1.1.1.1","to":"blocked","later":{"x":1}}') as BrickStateMessage;
      expect(m.run, '');
      expect(m.attempt, 0);
      expect(m.reason, isNull);
      final g = parse('{"type":"brick_gate","run":"RUN-0001","brick":"1.1.1.1","gate":{}}') as BrickGateMessage;
      expect(g.gate.gate, 'review');
      expect(g.gate.status, 'pending');
      expect(parse('{"type":"run_paused","run":"RUN-0001"}'), isA<UnknownMessage>());
      final stop = parse('{"type":"ok","req":"r3","stopping":true}') as OkMessage;
      expect(stop.stopping, isTrue);
    });
  });
}
