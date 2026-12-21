import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

import '../tool/fake_planning.dart';

EngineMessage parse(Map<String, dynamic> j) => EngineMessage.parseLine(jsonEncode(j));

Map<String, dynamic> fields(EngineCommand c) => (jsonDecode(c.encode(req: 'r1')) as Map).cast<String, dynamic>();

void main() {
  group('plan', () {
    test('a realistic plan: every level, Asas, brick fields, counts and budget', () {
      final p = fakePlanJson(rev: 3);
      final m = parse({
        'type': 'plan',
        'req': 'r1',
        'rev': 3,
        'live_rev': 3,
        'state': 'valid',
        'request': 'REQ-0001',
        'gate': 'awaiting',
        'plan': p,
        'validation': fakeValidate(p),
        'tree': {'nodes': <Object>[]},
        'future': true,
      });
      expect(m, isA<PlanMessage>());
      m as PlanMessage;
      expect(m.req, 'r1');
      expect(m.isLive, isTrue);
      expect(m.gate, 'awaiting');
      final plan = m.plan!;
      expect(plan.meta.rev, 3);
      expect(plan.meta.mode, 'mufassal');
      expect(plan.meta.planner?.model, 'anthropic:claude-opus-5-5');
      expect(plan.project.title, 'Spend caps per API key');
      expect(plan.project.outcomes.single.metric, 'overspend events = 0');
      expect(plan.project.assumptions, ['Caps are monthly (Q1 skipped)']);
      expect(plan.project.sources.single.id, 'SRC1');
      expect(plan.cycles.single.reviewCapacityMin, 600);
      expect(plan.tree.map((n) => n.id), ['0', '1']);
      expect(plan.tree.first.asas, isTrue);
      expect(plan.node('0.1.1.1')!.inAsas, isTrue);
      expect(plan.node('1.1.1.1')!.inAsas, isFalse);
      expect(plan.parentOf('1.1.2.1'), '1.1.2');
      expect(plan.parentOf('1'), isNull);
      expect(plan.count('pillar'), 2);
      expect(plan.count('feature'), 3);
      expect(plan.count('story'), 4);
      expect(plan.count('brick'), 6, reason: 'the superseded brick is left out');
      expect(plan.reviewMinutes, 10 + 15 + 20 + 30 + 70 + 15);

      final b = plan.node('1.1.2.1')!;
      expect(b.isBrick, isTrue);
      expect(b.kind, 'infra');
      expect(b.risk, 'high');
      expect(b.humanGate, ['approve_before', 'review']);
      expect(b.estimate.reviewMin, 70);
      expect(b.estimate.aiTurns, 60);
      expect(b.estimate.confidence, 'medium');
      expect(b.deliverable, 'Deliverable of Billing sync');
      expect(b.acceptance.single.check, 'cargo test -p shop 1.1.2.1');
      expect(b.context.files, ['src/lib.rs']);
      expect(b.context.contracts, ['openapi/keys.yaml']);
      expect(b.context.notes, contains('limits.rs'));
      expect(b.dependsOn, ['1.1.1.1']);
      expect(b.hints.suggestedRole, 'implementer');
      expect(plan.node('0.1.1.1')!.humanGate, ['review'], reason: 'a single gate string is a list of one');
      expect(plan.node('1.1.1.3')!.superseded, isTrue);
      expect(plan.node('1.1.1.3')!.supersededReason, 'Folded into 1.1.1.2');
      expect(plan.node('1.1')!.priority, 'must');
      expect(plan.node('1.1.1')!.acceptance.single.text, contains('calls stop'));

      final v = m.validation;
      expect(v.errors, 0);
      expect(v.warnings, 2);
      expect(v.on('1.1.2.1').single.rule, 'W01');
      expect(v.on('1.1.2.1').single.hard, isTrue);
      expect(v.on('1.2.1.1').single.rule, 'W03');
    });

    test('tolerant: no plan yet, missing fields, odd values', () {
      final none = parse({'type': 'plan', 'rev': null, 'plan': null}) as PlanMessage;
      expect(none.plan, isNull);
      expect(none.rev, isNull);
      expect(none.isLive, isFalse);
      expect(none.gate, 'none');
      expect(none.validation.findings, isEmpty);

      final odd = parse({
        'type': 'plan',
        'rev': '2',
        'plan': {
          'tree': [
            {
              'id': '0',
              'type': 'pillar',
              'children': [
                {'id': '0.1', 'type': 'feature', 'children': 'nope'},
              ],
            },
            {'id': '1', 'type': 'pillar', 'title': 7, 'unknown': {}},
          ],
        },
        'validation': {
          'findings': [
            {'rule': 'W05', 'node': ''},
            {'rule': 'E04', 'node': '1', 'message': 'bad'},
          ],
        },
      }) as PlanMessage;
      final plan = odd.plan!;
      expect(plan.tree.first.asas, isTrue, reason: 'pillar 0 is Asas even without the flag');
      expect(plan.node('0.1')!.children, isEmpty);
      expect(plan.node('1')!.title, '7');
      expect(plan.meta.rev, 0);
      expect(odd.validation.errors, 1, reason: 'counted from the findings when missing');
      expect(odd.validation.warnings, 1);
      expect(odd.validation.findings.first.node, isNull);
      expect(odd.validation.findings.first.severity, 'warning');
    });
  });

  test('plan_questions, with and without optional fields', () {
    final m = parse({
      'type': 'plan_questions',
      'req': 'r2',
      'request': 'REQ-0001',
      'mode': 'mufassal',
      'limit': 5,
      'questions': [
        {'id': 'Q1', 'text': 'Monthly or rolling caps?', 'why': 'changes the schema', 'default': 'Monthly'},
        {'id': 'Q2', 'text': 'Email or in-app?'},
      ],
    }) as PlanQuestionsMessage;
    expect(m.request, 'REQ-0001');
    expect(m.limit, 5);
    expect(m.questions.map((q) => q.id), ['Q1', 'Q2']);
    expect(m.questions.first.defaultText, 'Monthly');
    expect(m.questions.last.why, '');
    expect(m.questions.last.defaultText, '');
    final bare = parse({'type': 'plan_questions'}) as PlanQuestionsMessage;
    expect(bare.questions, isEmpty);
    expect(bare.request, '');
  });

  test('plan_validation, plan_revisions and plan_diff', () {
    final v = parse({
      'type': 'plan_validation',
      'rev': 2,
      'validation': {
        'errors': 1,
        'warnings': 0,
        'findings': [
          {'rule': 'E07', 'severity': 'error', 'node': '1.1.2.1', 'message': 'needs approve_before'},
        ],
      },
    }) as PlanValidationMessage;
    expect(v.rev, 2);
    expect(v.validation.on('1.1.2.1').single.isError, isTrue);

    final r = parse({
      'type': 'plan_revisions',
      'live_rev': 2,
      'items': [
        {
          'rev': 3,
          'parent_rev': 2,
          'request': 'REQ-0001',
          'state': 'draft',
          'errors': 1,
          'warnings': 0,
          'cause': {'kind': 'edit', 'by': 'user:local', 'summary': 'Edit 1.1'},
          'created_unix': 5,
          'live': false,
        },
        {'rev': 2, 'cause': 'planner', 'live': true},
      ],
    }) as PlanRevisionsMessage;
    expect(r.liveRev, 2);
    expect(r.items.first.state, 'draft');
    expect(r.items.first.cause.summary, 'Edit 1.1');
    expect(r.items.last.cause.kind, 'planner', reason: 'a bare cause string is its kind');
    expect(r.items.last.live, isTrue);

    final d = parse({
      'type': 'plan_diff',
      'req': 'r3',
      'from': 1,
      'to': 2,
      'added': [
        {'code': '1.3', 'type': 'feature', 'title': 'Audit', 'parent': '1'},
      ],
      'changed': [
        {
          'code': '1.1.1.2',
          'fields': [
            {'field': 'title', 'from': 'A', 'to': 'B'},
          ],
        },
      ],
      'moved': [
        {'code': '1.2.1', 'from': '1.2', 'to': '1.1'},
      ],
      'superseded': [
        {'code': '1.1.1.3', 'reason': null},
      ],
      'other': [
        {
          'field': 'project.assumptions',
          'from': <String>[],
          'to': ['x'],
        },
      ],
    }) as PlanDiffMessage;
    expect(d.diff.from, 1);
    expect(d.diff.to, 2);
    expect(d.diff.added.single.parent, '1');
    expect(d.diff.changed.single.fields.single.to, 'B');
    expect(d.diff.moved.single.to, '1.1');
    expect(d.diff.superseded.single.reason, '');
    expect(d.diff.other.single.field, 'project.assumptions');
    expect(d.diff.marks, {'1.1.1.2': 'changed', '1.2.1': 'moved', '1.3': 'added', '1.1.1.3': 'superseded'});
    final nested = parse({
      'type': 'plan_diff',
      'diff': {'from': 4, 'to': 5, 'added': <Object>[]},
    }) as PlanDiffMessage;
    expect(nested.diff.from, 4);
    expect(nested.diff.isEmpty, isTrue);
  });

  test('plan_edited: valid and draft', () {
    final ok = parse({
      'type': 'plan_edited',
      'rev': 4,
      'state': 'valid',
      'live_rev': 4,
      'validation': {'errors': 0, 'warnings': 1, 'findings': <Object>[]},
      'diff': {
        'from': 3,
        'to': 4,
        'changed': [
          {'code': '1', 'fields': <Object>[]},
        ],
      },
    }) as PlanEditedMessage;
    expect(ok.draft, isFalse);
    expect(ok.diff.changed.single.code, '1');
    final draft = parse({'type': 'plan_edited', 'rev': 5, 'state': 'draft', 'live_rev': 4}) as PlanEditedMessage;
    expect(draft.draft, isTrue);
    expect(draft.liveRev, 4);
  });

  test('plan_proposal and plan_proposals', () {
    final p = parse({
      'type': 'plan_proposal',
      'proposal': {
        'id': 'P-0001',
        'base_rev': 2,
        'instruction': 'Split 1.1.1.2',
        'nodes': ['1.1.1.2'],
        'status': 'open',
        'rationale': 'Too big',
        'patch': {'patch': 1, 'ops': <Object>[]},
        'validation': {'errors': 0, 'warnings': 0},
        'diff': {
          'added': [
            {'code': '1.1.1.4', 'type': 'brick', 'title': 'Read path', 'parent': '1.1.1'},
          ],
        },
        'model': 'm',
        'cost_usd': 0.04,
        'created_unix': 9,
        'extra': 1,
      },
    }) as PlanProposalMessage;
    expect(p.proposal.id, 'P-0001');
    expect(p.proposal.open, isTrue);
    expect(p.proposal.nodes, ['1.1.1.2']);
    expect(p.proposal.diff.added.single.code, '1.1.1.4');
    expect(p.proposal.costUsd, 0.04);
    expect(p.proposal.patch, isNotNull);
    final list = parse({
      'type': 'plan_proposals',
      'items': [
        {'id': 'P-0002', 'status': 'accepted', 'accepted_rev': 5, 'decided_unix': 10},
        {'id': 'P-0001', 'status': 'rejected', 'comment': 'no'},
      ],
    }) as PlanProposalsMessage;
    expect(list.items.first.acceptedRev, 5);
    expect(list.items.last.comment, 'no');
    expect(list.items.first.open, isFalse);
  });

  test('plan_gate and planning_modes', () {
    final g = parse({
      'type': 'plan_gate',
      'req': 'r4',
      'gate': 'G1',
      'request': 'REQ-0001',
      'rev': 2,
      'status': 'sent_back',
      'auto': false,
      'decisions': [
        {'decision': 'send_back', 'rev': 2, 'by': 'user:local', 'comment': 'Split the billing brick', 'unix': 7},
      ],
    }) as PlanGateMessage;
    expect(g.req, 'r4');
    expect(g.gate.status, 'sent_back');
    expect(g.gate.awaiting, isFalse);
    expect(g.gate.decisions.single.comment, 'Split the billing brick');
    final bare = parse({'type': 'plan_gate'}) as PlanGateMessage;
    expect(bare.gate.status, 'none');
    expect(bare.gate.gate, 'G1');

    final modes = parse({
      'type': 'planning_modes',
      'items': [
        {
          'id': 'mufassal',
          'display': {'en': 'Mufassal', 'ar': 'مفصّل'},
          'questions': 5,
          'critic': true,
          'depth': 'bricks',
          'bricks': {'min': 8, 'max': 40},
          'pillars': [1, 5],
          'rolling_wave': false,
          'route': 'smart',
          'max_tokens': 32000,
          'fix_rounds': 2,
          'source': 'builtin',
        },
        {'id': 'custom'},
      ],
    }) as PlanningModesMessage;
    expect(modes.items.first.ar, 'مفصّل');
    expect(modes.items.first.bricksMax, 40);
    expect(modes.items.first.critic, isTrue);
    expect(modes.items.last.questions, 0);
    expect(modes.items.last.source, 'builtin');
  });

  group('commands', () {
    test('plan_request and answer_plan_questions', () {
      expect(fields(EngineCommand.planRequest('REQ-0001', mode: 'mujaz', clarification: 'ask')), {
        'cmd': 'plan_request',
        'request': 'REQ-0001',
        'mode': 'mujaz',
        'clarification': 'ask',
        'req': 'r1',
      });
      expect(fields(EngineCommand.planRequest('REQ-0001', feedback: '  ')).containsKey('feedback'), isFalse);
      expect(fields(EngineCommand.answerPlanQuestions('REQ-0001', answers: {'Q1': 'Monthly'}, skip: ['Q2'])), {
        'cmd': 'answer_plan_questions',
        'request': 'REQ-0001',
        'answers': {'Q1': 'Monthly'},
        'skip': ['Q2'],
        'req': 'r1',
      });
      expect(fields(EngineCommand.answerPlanQuestions('REQ-0001', skipAll: true))['skip'], true);
    });

    test('reads, diffs and proposals', () {
      expect(fields(EngineCommand.getPlan()), {'cmd': 'get_plan', 'req': 'r1'});
      expect(fields(EngineCommand.getPlan(rev: 2))['rev'], 2);
      expect(fields(EngineCommand.validatePlan(rev: 1))['rev'], 1);
      expect(fields(EngineCommand.listPlanRevisions())['cmd'], 'list_plan_revisions');
      expect(fields(EngineCommand.diffPlan(1, 2)), {'cmd': 'diff_plan', 'from': 1, 'to': 2, 'req': 'r1'});
      expect(fields(EngineCommand.proposePlanEdit('Split it', nodes: ['1.1'])), {
        'cmd': 'propose_plan_edit',
        'instruction': 'Split it',
        'nodes': ['1.1'],
        'req': 'r1',
      });
      expect(fields(EngineCommand.proposePlanEdit('All')).containsKey('nodes'), isFalse);
      expect(fields(EngineCommand.listPlanProposals(status: 'open'))['status'], 'open');
      expect(fields(EngineCommand.acceptPlanProposal('P-0001'))['id'], 'P-0001');
      expect(fields(EngineCommand.rejectPlanProposal('P-0001', comment: ' no ')).containsValue('no'), isTrue);
      expect(fields(EngineCommand.listPlanningModes())['cmd'], 'list_planning_modes');
      expect(fields(EngineCommand.getPlanGate(request: 'REQ-0001'))['request'], 'REQ-0001');
    });

    test('a patch with every op, for edit_plan and decide_plan_gate', () {
      const patch = PlanPatch(
        baseRev: 2,
        summary: 'Rework caps',
        ops: [
          AddOp(parent: '1.1.1', ref: 'a', node: {'type': 'brick', 'title': 'New'}),
          UpdateOp(
            code: '1.1.1.2',
            set: {
              'title': 'T',
              'depends_on': ['@a'],
            },
          ),
          MoveOp(code: '1.2.1', to: '1.1'),
          SupersedeOp(code: '1.1.1.3', reason: 'Old'),
        ],
      );
      final edit = fields(EngineCommand.editPlan(patch));
      expect(edit['cmd'], 'edit_plan');
      expect(edit['patch'], {
        'patch': 1,
        'base_rev': 2,
        'summary': 'Rework caps',
        'ops': [
          {
            'op': 'add',
            'parent': '1.1.1',
            'ref': 'a',
            'node': {'type': 'brick', 'title': 'New'},
          },
          {
            'op': 'update',
            'code': '1.1.1.2',
            'set': {
              'title': 'T',
              'depends_on': ['@a'],
            },
          },
          {'op': 'move', 'code': '1.2.1', 'to': '1.1'},
          {'op': 'supersede', 'code': '1.1.1.3', 'reason': 'Old'},
        ],
      });
      expect(
        fields(EngineCommand.decidePlanGate('approve_with_edits', request: 'REQ-0001', patch: patch))['patch'],
        edit['patch'],
      );
      expect(fields(EngineCommand.decidePlanGate('send_back', comment: 'Split it')), {
        'cmd': 'decide_plan_gate',
        'decision': 'send_back',
        'comment': 'Split it',
        'req': 'r1',
      });
      expect(fields(EngineCommand.decidePlanGate('approve')).keys, unorderedEquals(['cmd', 'decision', 'req']));
    });
  });
}
