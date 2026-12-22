import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/execution_model.dart';
import 'package:nasaq_desktop/state/notifications_model.dart';

// M11 in the protocol (engine-protocol.md, "Hardening" and "Execution"): `brick_isolation`, the
// run's `cycle` and `costs`, `run_notice`, the guard and compaction steps, and the evidence's
// `guard`. The lines are the protocol's own examples; unknown fields are ignored and missing ones
// fall back to empty values.

EngineMessage parse(Map<String, dynamic> j) => EngineMessage.parseLine(jsonEncode(j));

void main() {
  group('the container tier', () {
    test('brick_isolation as the protocol shows it', () {
      final m = EngineMessage.parseLine(
        '{"type":"brick_isolation","run":"RUN-0005","brick":"1.1.1.1","attempt":1,"isolation":{"tier":"container","wanted":"container","engine":"docker","image":"mcr.microsoft.com/devcontainers/rust:1","workspace":"/workspace","egress":{"wanted":"none","applied":"none","allow":[],"reason":"the project is local-only"},"secrets":[],"fallback":null,"attempt":1,"unix":1766300100},"live_seq":12}',
      );
      expect(m, isA<BrickIsolationMessage>());
      final i = (m as BrickIsolationMessage).isolation;
      expect((m.run, m.brick, m.attempt, m.liveSeq), ('RUN-0005', '1.1.1.1', 1, 12));
      expect(i.container, isTrue);
      expect(i.fellBack, isFalse);
      expect(i.engine, 'docker');
      expect(i.image, 'mcr.microsoft.com/devcontainers/rust:1');
      expect(i.workspace, '/workspace');
      expect(i.egress.off, isTrue);
      expect(i.egress.differs, isFalse);
      expect(i.egress.reason, 'the project is local-only');
      expect(i.secrets, isEmpty);
      expect(i.unix, 1766300100);
    });

    test('an allow-list applied as none, with secrets by name', () {
      final i = BrickIsolation.fromJson({
        'tier': 'container',
        'wanted': 'container',
        'egress': {
          'wanted': 'allow',
          'applied': 'none',
          'allow': ['registry.npmjs.org'],
          'reason': "docker can't filter by host name",
        },
        'secrets': ['SUPABASE_KEY', 'SUPABASE_URL'],
        'something_new': {'x': 1},
      });
      expect(i.egress.differs, isTrue);
      expect(i.egress.allow, ['registry.npmjs.org']);
      expect(i.secrets, ['SUPABASE_KEY', 'SUPABASE_URL']);
    });

    test('a fallback to the host, said by `fallback` or by the tiers alone', () {
      final said = BrickIsolation.fromJson({
        'tier': 'host',
        'wanted': 'container',
        'fallback': 'no container runtime answers (docker, podman)',
      });
      expect(said.fellBack, isTrue);
      expect(said.container, isFalse);
      expect(BrickIsolation.fromJson({'tier': 'host', 'wanted': 'container'}).fellBack, isTrue);
      expect(BrickIsolation.fromJson({'tier': 'host', 'wanted': 'host'}).fellBack, isFalse);
    });

    test('missing parts are empty, never a crash', () {
      final m = parse({'type': 'brick_isolation', 'brick': '0.1.1.1', 'attempt': 2}) as BrickIsolationMessage;
      expect(m.run, '');
      expect(m.isolation.tier, '');
      expect(m.isolation.attempt, 2);
      expect(m.isolation.egress.applied, '');
      expect(m.liveSeq, isNull);
      final odd = BrickIsolation.fromJson({'egress': 'none', 'secrets': 'ONE_KEY', 'attempt': '3'});
      expect(odd.egress.applied, '', reason: 'egress that is not an object is ignored');
      expect(odd.secrets, ['ONE_KEY']);
      expect(odd.attempt, 3);
    });

    test('a brick run and the evidence carry the tier', () {
      final b = BrickRun.fromJson({
        'brick': '1.1.1.1',
        'state': 'building',
        'isolation': {'tier': 'host', 'wanted': 'container', 'fallback': 'no runtime'},
      });
      expect(b.isolation!.fellBack, isTrue);
      expect(b.moved('verifying').isolation, isNotNull, reason: 'kept across moves');
      expect(BrickRun.fromJson({'brick': '1'}).isolation, isNull);
      final e = EvidencePack.fromJson({
        'brick': '1.1.1.1',
        'isolation': {'tier': 'container'},
      });
      expect(e.isolation!.container, isTrue);
    });
  });

  group('runs across days', () {
    final next = EngineMessage.parseLine(
      '{"type":"run","change":"next_day","run":{"id":"RUN-0005","status":"waiting","wait":"next_day","mode":"waves","cycle":{"state":"next_day","day":"2026-12-22","days":1,"resume_unix":1766448000,"held":["1.1.1.2"],"since_unix":1766300500}},"live_seq":33}',
    );

    test('next_day and new_day carry the cycle', () {
      expect(next, isA<RunMessage>());
      final r = (next as RunMessage).run!;
      expect(next.change, 'next_day');
      expect(r.waitingForDay, isTrue);
      final c = r.cycle!;
      expect(
        (c.state, c.day, c.days, c.resumeUnix, c.sinceUnix),
        ('next_day', '2026-12-22', 1, 1766448000, 1766300500),
      );
      expect(c.held, ['1.1.1.2']);
      final day = EngineMessage.parseLine(
        '{"type":"run","change":"new_day","run":{"id":"RUN-0005","status":"running","wait":null,"cycle":{"state":"active","day":"2026-12-23","days":2,"resume_unix":null,"held":[],"since_unix":1766448030}},"live_seq":35}',
      ) as RunMessage;
      expect(day.change, 'new_day');
      expect(day.run!.waitingForDay, isFalse);
      expect(day.run!.cycle!.days, 2);
      expect(day.run!.cycle!.resumeUnix, isNull);
    });

    test('`wait` tells a person from the next day, not the cycle', () {
      expect(ExecutionRun.fromJson({'id': 'R', 'status': 'waiting', 'wait': 'person'}).waitingForDay, isFalse);
      expect(ExecutionRun.fromJson({'id': 'R', 'status': 'waiting', 'wait': 'person'}).wait, 'person');
      expect(
        ExecutionRun.fromJson({
          'id': 'R',
          'status': 'waiting',
          'cycle': {'state': 'next_day'},
        }).waitingForDay,
        isFalse,
        reason: 'without `wait` the app does not guess',
      );
      final r = ExecutionRun.fromJson({'id': 'R', 'status': 'waiting', 'wait': 'next_day'});
      expect(r.waitingForDay, isTrue);
      expect(r.mergedWith({'id': 'R', 'status': 'running', 'wait': null}).waitingForDay, isFalse);
    });

    test('a single run has none; a later run without the field keeps it, one with null clears it', () {
      expect(ExecutionRun.fromJson({'id': 'RUN-0001', 'cycle': null}).cycle, isNull);
      final r = (next as RunMessage).run!;
      expect(r.mergedWith({'id': 'RUN-0005', 'status': 'waiting'}).cycle!.nextDay, isTrue);
      expect(r.mergedWith({'id': 'RUN-0005', 'cycle': null}).cycle, isNull);
      expect(RunCycle.fromJson({}).state, 'active');
      expect(RunCycle.fromJson({'held': 'x', 'days': 2.0}).held, ['x']);
    });
  });

  group('notifications', () {
    test('run_notice as the protocol shows it', () {
      final m = EngineMessage.parseLine(
        '{"type":"run_notice","id":"RUN-0005:review:1.1.1.1:30","source":"brick_gate","run":"RUN-0005","brick":"1.1.1.1","kind":"review","title":"NASAQ · RUN-0005 needs a review","body":"1.1.1.1 The limiter waits for your review (about 5 min).","unix":1766300400,"os":"shown","live_seq":31}',
      );
      expect(m, isA<RunNoticeMessage>());
      final n = (m as RunNoticeMessage).notice;
      expect((n.run, n.brick, n.kind, n.os, n.unix), ('RUN-0005', '1.1.1.1', 'review', 'shown', 1766300400));
      expect(n.title, 'NASAQ · RUN-0005 needs a review');
      expect(m.liveSeq, 31);
      expect(m.run, 'RUN-0005');
      expect((n.id, n.source), ('RUN-0005:review:1.1.1.1:30', 'brick_gate'));
      expect(n.identity, n.id);
      expect(n.ofDelivery, isFalse);
    });

    test('a run notice without a brick, and with nothing but its type', () {
      final day = parse({'type': 'run_notice', 'run': 'RUN-0005', 'brick': null, 'kind': 'review_day', 'os': 'off'});
      expect((day as RunNoticeMessage).notice.brick, isNull);
      final bare = parse({'type': 'run_notice'}) as RunNoticeMessage;
      expect((bare.notice.run, bare.notice.kind, bare.notice.os, bare.notice.body), ('', '', '', ''));
    });

    test('each notice leads to its item', () {
      RunNotice n(String kind, [String? brick]) => RunNotice(run: 'RUN-0005', kind: kind, brick: brick);
      expect(noticeTarget(n('review', '1.1.1.1')), (run: 'RUN-0005', select: reviewQueueKey, review: '1.1.1.1'));
      expect(noticeTarget(n('gate', '1.1.2.1')).select, '1.1.2.1');
      expect(noticeTarget(n('approval', '1.1.2.1')).select, '1.1.2.1');
      expect(noticeTarget(n('blocked', '1.2.1.1')).select, '1.2.1.1');
      expect(noticeTarget(n('delivery')).select, runReportKey);
      expect(noticeTarget(n('finished')).select, runReportKey);
      expect(noticeTarget(n('review_day')).select, isNull, reason: 'the run itself');
      expect(noticeTarget(n('budget')).select, isNull);
      expect(noticeTarget(n('failed')).select, isNull, reason: 'a run that ended blocked: the run');
      const delivery = RunNotice(run: 'RUN-0005', kind: 'failed', source: 'delivery');
      expect(delivery.ofDelivery, isTrue);
      expect(noticeTarget(delivery).select, runReportKey);
      expect(noticeTarget(n('something_new', 'x')).select, isNull);
    });

    test('the list keeps each notice once, newest first, with what is unread', () {
      final list = NotificationsModel();
      const a = RunNotice(run: 'RUN-0005', kind: 'review', brick: '1.1.1.1', unix: 1, title: 'a');
      const b = RunNotice(run: 'RUN-0005', kind: 'review_day', unix: 2, title: 'b');
      expect(list.add(a), isTrue);
      expect(list.add(b), isTrue);
      expect(list.add(a), isFalse, reason: 'a replay is not new');
      expect(list.items, [b, a]);
      expect(list.unreadCount, 2);
      list.markRead(a);
      expect(list.isUnread(a), isFalse);
      expect(list.unreadCount, 1);
      list.markAllRead();
      expect(list.unreadCount, 0);
      // The engine's id is the identity: the same id is the same notice, whatever else differs.
      list.clear();
      expect(list.add(const RunNotice(id: 'R:blocked:1:7', run: 'R', kind: 'blocked', unix: 1)), isTrue);
      expect(list.add(const RunNotice(id: 'R:blocked:1:7', run: 'R', kind: 'blocked', unix: 2)), isFalse);
      expect(list.add(const RunNotice(id: 'R:blocked:1:8', run: 'R', kind: 'blocked', unix: 1)), isTrue);
      for (var i = 0; i < NotificationsModel.keep + 5; i++) {
        list.add(RunNotice(run: 'R', kind: 'blocked', unix: 100 + i));
      }
      expect(list.items.length, NotificationsModel.keep);
      list.clear();
      expect(list.items, isEmpty);
    });

    test('the settings list notify', () {
      final m = parse({
        'type': 'settings',
        'project': true,
        'items': [
          {
            'key': 'notify',
            'default': null,
            'project': 'review,delivery',
            'effective': 'review,delivery',
            'choices': ['on', 'off', 'gate'],
            'os': 'unavailable',
            'os_reason': "notify-send isn't installed",
          },
        ],
      }) as SettingsMessage;
      expect(m['notify']!.projectSets, isTrue);
      expect((m['notify']!.os, m['notify']!.osReason), ('unavailable', "notify-send isn't installed"));
      expect(SettingItem.fromJson({'key': 'mode'}).os, isNull);
      expect(m['notify']!.effective, 'review,delivery');
      expect(EngineCommand.setSetting('notify', scope: 'project', value: 'off').fields['key'], 'notify');
    });
  });

  group('the guard and compaction', () {
    test('build steps of kind guard and compacted', () {
      final g = parse({
        'type': 'build_step',
        'run': 'RUN-0001',
        'brick': '1.1.1.1',
        'attempt': 1,
        'step': {
          'kind': 'guard',
          'guard': 'declined',
          'tool': 'shell_run',
          'subject': 'rm -rf ../shared',
          'detail': 'it deletes `../shared`, outside the workspace',
        },
      }) as BuildStepMessage;
      expect(
        (g.step.kind, g.step.guard, g.step.tool, g.step.subject),
        ('guard', 'declined', 'shell_run', 'rm -rf ../shared'),
      );
      expect(g.step.detail, contains('outside the workspace'));
      final c = BuildStep.fromJson({
        'kind': 'compacted',
        'detail': 'cut 12 earlier parts (48210 characters): about 81000 → 40000 tokens',
      });
      expect(c.detail, startsWith('cut 12'));
      final decided = BuildStep.fromJson({
        'kind': 'approval_decided',
        'id': 'a1',
        'tool': 'shell_run',
        'subject': 'cargo add governor',
        'decision': 'once',
      });
      expect((decided.decision, decided.tool, decided.subject), ('once', 'shell_run', 'cargo add governor'));
    });

    test('a decided approval is no longer pending', () {
      final live = BrickLive(1)
        ..steps.addAll([
          BuildStep.fromJson({'kind': 'approval', 'id': 'a1', 'tool': 'shell_run', 'subject': 'x'}),
          BuildStep.fromJson({'kind': 'guard', 'guard': 'approved', 'tool': 'shell_run'}),
        ]);
      expect(live.pendingApprovals, hasLength(1));
      expect(live.guardSteps, hasLength(1));
      live.steps.add(BuildStep.fromJson({'kind': 'approval_decided', 'id': 'a1', 'decision': 'deny'}));
      expect(live.pendingApprovals, isEmpty);
    });

    test("the evidence's guard section: `guard`, or `kind` in an older pack", () {
      final e = EvidencePack.fromJson({
        'brick': '1.1.1.1',
        'guard': [
          {'attempt': 1, 'kind': 'denied', 'tool': 'shell_run', 'subject': 'rm -rf ../shared', 'detail': 'outside'},
          {'attempt': 2, 'kind': 'guard', 'guard': 'injection', 'detail': 'kept as data'},
          {'attempt': 2, 'guard': 'redacted'},
          {'attempt': 3, 'guard': 'declined', 'tool': 'shell_run', 'subject': 'rm -rf ../shared'},
          'not an object',
        ],
      });
      expect(e.guard.map((g) => g.kind), ['denied', 'injection', 'redacted', 'declined']);
      expect(e.guard.first.stopped, isTrue);
      expect(e.guard[1].stopped, isFalse);
      expect(EvidencePack.fromJson({'brick': 'x'}).guard, isEmpty);
    });
  });

  group('costs', () {
    test("the run's costs and a brick's cache use", () {
      final r = ExecutionRun.fromJson({
        'id': 'RUN-0002',
        'cost_usd': 0.12,
        'costs': {
          'done_bricks': 3,
          'total_usd': 0.12,
          'done_usd': 0.09,
          'per_done_brick_usd': 0.04,
          'input_tokens': 120000,
          'output_tokens': 8000,
          'cache': {'input_tokens': 100000, 'read_tokens': 81000, 'write_tokens': 9000, 'calls': 12},
          'cache_hit_ratio': 0.81,
          'unpriced': false,
        },
        'bricks': [
          {
            'brick': '1.1.1.1',
            'used': {
              'cost_usd': 0.03,
              'cache': {'input_tokens': 40000, 'read_tokens': 30000, 'write_tokens': 0, 'calls': 4},
            },
          },
        ],
      });
      final c = r.costs!;
      expect((c.doneBricks, c.totalUsd, c.doneUsd, c.perDoneBrickUsd), (3, 0.12, 0.09, 0.04));
      expect((c.inputTokens, c.outputTokens), (120000, 8000));
      expect(c.cache!.readTokens, 81000);
      expect(c.hitRatio, 0.81);
      expect(r.brick('1.1.1.1')!.used.cache!.hitRatio, 0.75);
    });

    test('no cache counts: unknown, not zero; nothing done: no cost per done brick', () {
      final c = RunCosts.fromJson({'done_bricks': 0, 'total_usd': 0.4, 'per_done_brick_usd': null});
      expect(c.perDoneBrickUsd, isNull);
      expect(c.cache, isNull);
      expect(c.hitRatio, isNull);
      expect(const CacheUse().hitRatio, isNull);
      expect(
        RunCosts.fromJson({
          'cache': {'input_tokens': 10, 'read_tokens': 4},
        }).hitRatio,
        0.4,
      );
      expect(ExecutionRun.fromJson({'id': 'RUN-0001'}).costs, isNull, reason: 'an engine before M11');
      expect(
        EvidenceCost.fromJson({
          'cache': {'input_tokens': 10, 'read_tokens': 5},
        }).cache!.hitRatio,
        0.5,
      );
    });

    test('a later run keeps its costs when the message leaves them out', () {
      final r = ExecutionRun.fromJson({
        'id': 'RUN-0002',
        'costs': {'done_bricks': 1, 'per_done_brick_usd': 0.2},
      });
      expect(r.mergedWith({'id': 'RUN-0002', 'status': 'done'}).costs!.perDoneBrickUsd, 0.2);
      expect(
        r
            .mergedWith({
              'id': 'RUN-0002',
              'costs': {'done_bricks': 2},
            })
            .costs!
            .doneBricks,
        2,
      );
    });
  });
}
