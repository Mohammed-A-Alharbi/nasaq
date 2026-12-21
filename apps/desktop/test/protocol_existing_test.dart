import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

import 'fake_link.dart';

EngineMessage parse(Map<String, dynamic> j) => EngineMessage.parseLine(jsonEncode(j));

Map<String, dynamic> fields(EngineCommand c) => (jsonDecode(c.encode(req: 'r1')) as Map).cast<String, dynamic>();

/// The fake engine's JSON answer to [cmd], parsed like a line from the engine.
EngineMessage ask(FakeLink link, String cmd, [Map<String, Object?> f = const {}]) {
  final j = link.existing.answer(cmd, f, 'r1');
  expect(j, isNotNull, reason: cmd);
  return parse(link.existing.decorate(j)!);
}

void main() {
  late FakeLink link;
  setUp(() {
    link = FakeLink();
    link.intake.seed();
    link.plan.seed();
    link.assign.seed();
    link.env.seed();
    link.existing.seed();
  });

  group('commands', () {
    test('every existing-projects command carries its fields', () {
      expect(fields(EngineCommand.reconcile()), {'cmd': 'reconcile', 'req': 'r1'});
      expect(fields(EngineCommand.reconcile(codemap: true))['codemap'], isTrue);
      expect(fields(EngineCommand.classifyTask('Fix the crash')), {
        'cmd': 'classify_task',
        'req': 'r1',
        'text': 'Fix the crash',
      });
      expect(fields(EngineCommand.getImpact('REQ-0004')), {'cmd': 'get_impact', 'req': 'r1', 'request': 'REQ-0004'});
      expect(fields(EngineCommand.runFlow(request: 'REQ-0003')), {
        'cmd': 'run_flow',
        'req': 'r1',
        'request': 'REQ-0003',
      });
      expect(fields(EngineCommand.runFlow(text: 'Add caps', review: true))..remove('req'), {
        'cmd': 'run_flow',
        'text': 'Add caps',
        'review': true,
      });
      expect(fields(EngineCommand.adoptDiscover()), {'cmd': 'adopt_discover', 'req': 'r1'});
      expect(fields(EngineCommand.adoptDiscover(refresh: true))['refresh'], isTrue);
      expect(fields(EngineCommand.getAdoptProposal()), {'cmd': 'get_adopt_proposal', 'req': 'r1'});
      expect(fields(EngineCommand.decideAdopt('approve')), {'cmd': 'decide_adopt', 'req': 'r1', 'decision': 'approve'});
      expect(
        fields(
          EngineCommand.decideAdopt('approve_with_edits', nasaqMd: '# Rules\n', comment: '  tidy  ', by: 'user:local'),
        )..remove('req'),
        {
          'cmd': 'decide_adopt',
          'decision': 'approve_with_edits',
          'nasaq_md': '# Rules\n',
          'comment': 'tidy',
          'by': 'user:local',
        },
      );
      expect(fields(EngineCommand.timeline()), {'cmd': 'timeline', 'req': 'r1'});
      expect(
        fields(EngineCommand.timeline(kinds: ['plan', 'gate'], request: 'REQ-0001', since: 5, until: 9))..remove('req'),
        {
          'cmd': 'timeline',
          'kinds': ['plan', 'gate'],
          'request': 'REQ-0001',
          'since': 5,
          'until': 9,
        },
      );
      expect(fields(EngineCommand.historyAt(42)), {'cmd': 'timeline_at', 'req': 'r1', 'at': 42});
      expect(fields(EngineCommand.compareRevisions('env', 1, 2)), {
        'cmd': 'compare_revisions',
        'req': 'r1',
        'kind': 'env',
        'from': 1,
        'to': 2,
      });
      expect(fields(EngineCommand.planFacets()), {'cmd': 'plan_facets', 'req': 'r1'});
      expect(fields(EngineCommand.planFacets(rev: 2))['rev'], 2);
    });
  });

  group('reconcile', () {
    test('an existing project: git, the plan, bricks in flight, stale assignments, drift', () {
      final m = ask(link, 'reconcile');
      expect(m, isA<ReconcileMessage>());
      final st = (m as ReconcileMessage).state;
      expect(st.existing, isTrue);
      expect(st.git.repo, isTrue);
      expect(st.git.branch, 'main');
      expect(st.git.shortHead, '4be1c2d');
      expect(st.git.behind, 2);
      expect(st.git.uncommitted.map((c) => c.path), contains('src/gateway/limits.rs'));
      expect(st.plan!.liveRev, 2);
      expect(st.inFlight.single.code, '1.1.1.2');
      expect(st.inFlight.single.touches, contains('src/gateway/**'));
      expect(st.assignment!.stale.single.brick, '1.2.1.1');
      expect(st.env!.drift.single.what, contains('node'));
      expect(st.drift, isNotEmpty);
      expect(st.stale, isNotEmpty);
      expect(st.ready, isFalse);
      expect(st.issues, isNotEmpty);
    });

    test('a folder NASAQ has never seen is unknown', () {
      link.existing.adopted = false;
      final st = (ask(link, 'reconcile') as ReconcileMessage).state;
      expect(st.unknown, isTrue);
      expect(st.existing, isFalse);
    });

    test('tolerant: missing parts parse to empty values', () {
      final m = parse({
        'type': 'reconcile',
        'req': 'r1',
        'state': {'project': 'existing'},
      }) as ReconcileMessage;
      expect(m.state.existing, isTrue);
      expect(m.state.git.repo, isFalse);
      expect(m.state.plan, isNull);
      expect(m.state.inFlight, isEmpty);
      final odd = parse({
        'type': 'reconcile',
        'state': {
          'project': 'existing',
          'git': {'repo': true, 'head': 'abc', 'uncommitted': 'none'},
          'in_flight': 'x',
        },
      }) as ReconcileMessage;
      expect(odd.state.git.uncommitted, isEmpty);
      expect(odd.state.inFlight, isEmpty);
    });
  });

  group('classification and impact', () {
    test('a hotfix on the fast lane, decided by the rules, with matches', () {
      final m = ask(link, 'classify_task', {'text': 'Hotfix: the gateway crashes when a key has no cap.'});
      expect(m, isA<ClassificationMessage>());
      final c = (m as ClassificationMessage).classification;
      expect(c.type, 'hotfix');
      expect(c.fastLane, isTrue);
      expect(c.byModel, isFalse);
      expect(c.laneWhy, isNotEmpty);
      expect(c.decidedBy, 'rules');
    });

    test('lane_why as one string is split into reasons', () {
      final m = parse({
        'type': 'classification',
        'classification': {'type': 'change', 'lane': 'normal', 'lane_why': 'touches the foundation; risk high'},
      });
      final c = (m as ClassificationMessage).classification;
      expect(c.laneWhy, ['touches the foundation', 'risk high']);
      expect(c.fastLane, isFalse);
    });

    test('impact: nodes, files, contracts and conflicts with in-flight bricks', () {
      final m = ask(link, 'get_impact', {'request': 'REQ-0004'});
      expect(m, isA<ImpactMessage>());
      final imp = (m as ImpactMessage).impact!;
      expect(imp.request, 'REQ-0004');
      expect(imp.nodes, isNotEmpty);
      expect(imp.files, isNotEmpty);
      expect(imp.conflicts.map((c) => c.brick), ['1.3.1.1', '1.3.1.2']);
      expect(imp.conflicts.first.inFlight, '1.1.1.2');
      expect(imp.conflicts.first.open, isTrue);
      expect(imp.conflicts.last.resolution, 'depend');
      expect(imp.conflicts.last.open, isFalse);
      final hot = (ask(link, 'get_impact', {'request': 'REQ-0003'}) as ImpactMessage).impact!;
      expect(hot.conflicts, isEmpty);
    });

    test('impact with no plan yet is null', () {
      final m = parse({'type': 'impact', 'request': 'REQ-0009', 'impact': null}) as ImpactMessage;
      expect(m.impact, isNull);
    });
  });

  group('delta gates', () {
    test('G1, G2 and G3 of a delta revision carry their diffs', () {
      final g1 = parse(
        link.existing.decorate({
          ...link.plan.answer('get_plan_gate', {'request': 'REQ-0001'}, 'r1')!,
          'rev': 2,
        })!,
      );
      expect(g1, isA<PlanGateMessage>());
      final d1 = (g1 as PlanGateMessage).gate.delta;
      expect(d1, isNotNull);
      expect(d1!.from, 1);
      expect(d1.diff.isEmpty, isFalse);
      expect(d1.conflicts, isNotEmpty);
      final d2 = link.existing.assignDelta;
      final a = AssignGateDelta.parse(d2)!;
      expect(a.bricks.added, isNotEmpty);
      expect(a.addedUsd, greaterThan(0));
      expect(a.newRequirements, isNotEmpty);
      expect(AssignGateDelta.parse({'from': 1, 'new_requirements': {}})!.nothingNew, isTrue);
      final env = parse({
        'type': 'env_plan',
        'plan': {'rev': 2, 'steps': <Object>[]},
        'diff': link.existing.envDiff,
      });
      expect((env as EnvPlanMessage).plan!.diff, isNotEmpty);
      expect(env.plan!.diff.first.sign, isNotEmpty);
    });

    test('a gate without delta has none', () {
      expect(PlanGateDelta.parse(null), isNull);
      expect(PlanGateDelta.parse('x'), isNull);
      expect(AssignGateDelta.parse([1]), isNull);
    });
  });

  group('flow', () {
    test('flow_step and flow: stages, timings, cost, where it stopped', () {
      final steps = parse({
        'type': 'flow_step',
        'run': 'FLOW-1',
        'request': 'REQ-0004',
        'step': {
          'stage': 'plan',
          'outcome': 'waiting',
          'ms': 3200,
          'model_ms': 2900,
          'cost_usd': 0.0123,
          'gate': {'id': 'G1', 'status': 'awaiting', 'auto': false},
        },
      });
      expect(steps, isA<FlowStepMessage>());
      steps as FlowStepMessage;
      expect(steps.step.stage, 'plan');
      expect(steps.step.gate!.id, 'G1');
      expect(steps.step.costUsd, closeTo(0.0123, 1e-9));
      final f = parse({
        'type': 'flow',
        'req': 'r1',
        'flow': {
          'id': 'FLOW-1',
          'request': 'REQ-0004',
          'lane': 'normal',
          'outcome': 'waiting',
          'waiting': {'gate': 'G1', 'stage': 'plan', 'why': 'a conflict waits for a person'},
          'steps': [
            {'stage': 'istilam', 'outcome': 'ok', 'ms': 10},
            {
              'stage': 'plan',
              'outcome': 'waiting',
              'ms': 3200,
              'gate': {'id': 'G1', 'status': 'awaiting'},
            },
          ],
          'ms': 3210,
          'model_ms': 2900,
          'cost_usd': 0.02,
        },
      });
      expect(f, isA<FlowMessage>());
      final run = (f as FlowMessage).flow;
      expect(run.ready, isFalse);
      expect(run.waiting!.gate, 'G1');
      expect(run.steps.length, 2);
      expect(run.ms, 3210);
    });
  });

  group('adoption', () {
    test('discovery, the draft and the plan of a proposal', () async {
      link.existing.adopted = false;
      expect(ask(link, 'adopt_discover'), isA<OkMessage>());
      await pumpEventQueue();
      final m = ask(link, 'get_adopt_proposal');
      expect(m, isA<AdoptProposalMessage>());
      final p = (m as AdoptProposalMessage).proposal!;
      expect(p.nasaqMd, contains('#'));
      expect(p.discovery.languages, isNotEmpty);
      expect(p.discovery.testCommands, isNotEmpty);
      expect(p.discovery.envNames, isNotNull);
      expect(p.discovery.suspicious, isNotEmpty);
      expect(p.writes, isNotEmpty);
      final none = parse({'type': 'adopt_proposal', 'proposal': null}) as AdoptProposalMessage;
      expect(none.proposal, isNull);
    });

    test('approving after the repository changed is a conflict; adopted after', () async {
      link.existing
        ..adopted = false
        ..changeAfterDiscover = true;
      ask(link, 'adopt_discover');
      await pumpEventQueue();
      final c = link.existing.answer('decide_adopt', {'decision': 'approve'}, 'r1')!;
      expect(parse(c), isA<ErrorMessage>());
      expect((parse(c) as ErrorMessage).code, 'conflict');
      ask(link, 'adopt_discover', {'refresh': true});
      await pumpEventQueue();
      final ok = parse(link.existing.answer('decide_adopt', {'decision': 'approve'}, 'r1')!);
      expect(ok, isNot(isA<ErrorMessage>()));
    });

    test('adopted', () {
      final m = parse({
        'type': 'adopted',
        'adopted': {
          'commit': 'abc1234',
          'written': ['NASAQ.md', '.nasaq/policy.toml'],
          'plan_rev': 1,
        },
      });
      expect(m, isA<AdoptedMessage>());
    });
  });

  group('timeline', () {
    test('the conversation keeps `history`; the project timeline is `timeline`', () {
      final conv = parse({'type': 'history', 'conversation': 'c1', 'messages': <Object>[]});
      expect(conv, isNot(isA<TimelineMessage>()));
      final t = ask(link, 'timeline');
      expect(t, isA<TimelineMessage>());
      final items = (t as TimelineMessage).items;
      expect(items.length, greaterThanOrEqualTo(10));
      expect(items.map((i) => i.kind).toSet(), containsAll(['plan', 'assign', 'env', 'gate', 'request', 'flow']));
      expect(items.first.at, greaterThanOrEqualTo(fakeHistoryStart));
    });

    test('timeline_at: the revisions and gates at a moment', () {
      final items = (ask(link, 'timeline') as TimelineMessage).items;
      final m = ask(link, 'timeline_at', {'at': items[1].at});
      expect(m, isA<HistoryStateMessage>());
      final st = m as HistoryStateMessage;
      expect(st.planRev, 1);
      expect(st.gates.keys, containsAll(['G1', 'G2', 'G3']));
    });

    test('compare_revisions of the plan, MIMAR+ and the environment', () {
      final p = ask(link, 'compare_revisions', {'kind': 'plan', 'from': 1, 'to': 2}) as RevisionCompareMessage;
      expect(p.kind, 'plan');
      expect(p.planDiff.isEmpty, isFalse);
      final e = ask(link, 'compare_revisions', {'kind': 'env', 'from': 1, 'to': 2}) as RevisionCompareMessage;
      expect(e.envDiff.isEmpty, isFalse);
    });

    test('plan_facets: counts and the items they filter', () {
      final f = ask(link, 'plan_facets') as PlanFacetsMessage;
      expect(f.facets['status'], isNotEmpty);
      expect(f.items, isNotEmpty);
      expect(f.items.first.valueOf('risk'), isNotEmpty);
    });
  });
}
