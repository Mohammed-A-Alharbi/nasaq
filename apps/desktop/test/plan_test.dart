import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_link.dart';

/// Opens the workspace on a [FakeLink] with requests (and a plan, with [seed]) and goes to the Plan view.
Future<(WorkspaceSession, FakeLink)> pumpPlan(
  WidgetTester tester, {
  Language language = Language.en,
  FakeLink? fake,
  bool seed = true,
  bool open = true,
  Size size = const Size(2400, 1600),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? FakeLink();
  link.intake.seed();
  if (seed) link.plan.seed();
  final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  await tester.pumpWidget(
    NasaqApp(
      settings: AppSettings(language: language),
      home: WorkspaceScreen(project: project, session: session),
    ),
  );
  await session.start();
  link.emit(readyMessage());
  await tester.pump();
  if (open) {
    await tester.tap(find.byKey(const ValueKey('rail-plan')));
    await settle(tester);
  }
  return (session, link);
}

/// Lets replies and frames run (the Plan view has live dots, so no pumpAndSettle while planning).
Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 8; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
}

Finder key(String k) => find.byKey(ValueKey(k));

/// Types [text] into the field with key [k] and lets the view rebuild.
Future<void> type(WidgetTester tester, String k, String text) async {
  await tester.ensureVisible(key(k));
  await tester.enterText(key(k), text);
  await tester.pump();
}

/// Taps the widget with key [k] after scrolling it into view.
Future<void> tapKey(WidgetTester tester, String k) async {
  await tester.ensureVisible(key(k));
  await tester.pump();
  await tester.tap(key(k));
  await tester.pump();
}

/// Selects node [code] on the canvas.
Future<void> select(WidgetTester tester, String code) async {
  await tester.tap(key('plan-node-$code'), warnIfMissed: false);
  await settle(tester);
  if (key('plan-panel-$code').evaluate().isEmpty) {
    // Out of view at the opening zoom: fit the tree and click again.
    await tester.tap(key('plan-fit'));
    await settle(tester);
    await tester.tap(key('plan-node-$code'), warnIfMissed: false);
    await settle(tester);
  }
  expect(key('plan-panel-$code'), findsOneWidget, reason: 'the side panel shows $code');
}

Map<String, dynamic> lastSent(FakeLink link, String cmd) => link.sent.lastWhere((c) => c.cmd == cmd).fields;

void main() {
  group('plan tree (C3)', () {
    testWidgets('draws every level of the plan, Asas apart, with badges and estimates', (tester) async {
      final (_, link) = await pumpPlan(tester);
      final cmds = link.sent.map((c) => c.cmd);
      expect(cmds, containsAll(['get_plan', 'list_plan_revisions', 'list_plan_proposals', 'list_planning_modes']));
      expect(cmds, contains('get_plan_gate'));
      for (final code in ['project', '0', '0.1', '0.1.1', '0.1.1.1', '1', '1.1', '1.1.1', '1.1.1.2', '1.2.1.1']) {
        expect(key('plan-card-$code'), findsOneWidget, reason: '$code is drawn');
      }
      expect(find.text('Asas · Wave 0'), findsWidgets);
      expect(find.text('Spend caps per API key'), findsWidgets);
      expect(find.text('Enforce the cap in the API gateway'), findsWidgets, reason: 'the live revision (2)');
      // W01 (70 review minutes) and W03 (no check) as badges on their bricks.
      expect(key('warnings-1.1.2.1'), findsOneWidget);
      expect(key('warnings-1.2.1.1'), findsOneWidget);
      expect(key('errors-1.1.2.1'), findsNothing);
      expect(find.descendant(of: key('plan-card-1.1.2.1'), matching: find.text('infra')), findsOneWidget);
      expect(find.descendant(of: key('plan-card-1.1.2.1'), matching: find.text('High risk')), findsOneWidget);
      expect(find.descendant(of: key('plan-card-1.1.2.1'), matching: find.text('Approve before')), findsOneWidget);
      expect(
        find.descendant(of: key('plan-card-1.1.2.1'), matching: find.text('70 min review · 60 turns')),
        findsOneWidget,
      );
      expect(find.descendant(of: key('plan-card-1.1.1.3'), matching: find.text('Superseded')), findsOneWidget);
      expect(find.text('Rev 2'), findsWidgets);
      expect(key('validator-valid'), findsWidgets);
      expect(key('gate-status-awaiting'), findsWidgets);
      expect(key('plan-minimap'), findsOneWidget);
    });

    testWidgets('levels collapse, dependency edges toggle, the outline lists the same tree', (tester) async {
      await pumpPlan(tester);
      await tester.tap(key('toggle-1.1'), warnIfMissed: false);
      await settle(tester);
      expect(key('plan-card-1.1.1.2'), findsNothing, reason: 'collapsed under 1.1');
      expect(key('plan-card-1.1'), findsOneWidget);
      await tester.tap(key('toggle-1.1'), warnIfMissed: false);
      await settle(tester);
      expect(key('plan-card-1.1.1.2'), findsOneWidget);

      final deps = tester.widget<FilterChip>(key('toggle-deps'));
      expect(deps.selected, isTrue);
      await tester.tap(key('toggle-deps'));
      await settle(tester);
      expect(tester.widget<FilterChip>(key('toggle-deps')).selected, isFalse);
      await tester.tap(key('plan-fit'));
      await settle(tester);

      await tester.tap(find.text('Outline'));
      await settle(tester);
      expect(key('plan-outline'), findsOneWidget);
      expect(key('outline-0'), findsOneWidget);
      expect(key('outline-1.1.1.1'), findsOneWidget);
      await tester.tap(key('outline-1.1'));
      await settle(tester);
      expect(key('plan-panel-1.1'), findsOneWidget);
      await tester.tap(key('outline-toggle-1'));
      await settle(tester);
      expect(key('outline-1.1'), findsNothing);
    });
  });

  group('side panel (C4)', () {
    testWidgets('a brick shows all its fields, findings and history', (tester) async {
      final (_, link) = await pumpPlan(tester);
      link.record('plan.node.changed', {'node': '1.1.2.1', 'rev': 2});
      await select(tester, '1.1.2.1');
      final panel = key('plan-panel-1.1.2.1');
      Finder inPanel(String text) => find.descendant(of: panel, matching: find.textContaining(text));
      expect(inPanel('Deliverable of Billing sync'), findsOneWidget);
      expect(inPanel('Billing sync works'), findsOneWidget);
      expect(inPanel('cargo test -p shop 1.1.2.1'), findsOneWidget);
      expect(inPanel('src/lib.rs'), findsOneWidget);
      expect(inPanel('SRC1'), findsWidgets);
      expect(inPanel('openapi/keys.yaml'), findsOneWidget);
      expect(inPanel('Follow the pattern in src/limits.rs'), findsOneWidget);
      expect(inPanel('src/'), findsWidgets);
      expect(find.descendant(of: panel, matching: key('dep-1.1.1.1')), findsOneWidget);
      expect(inPanel('implementer'), findsOneWidget);
      expect(inPanel('High risk'), findsOneWidget);
      expect(inPanel('Approve before'), findsOneWidget);
      expect(find.descendant(of: panel, matching: key('estimate-long')), findsOneWidget);
      expect(inPanel('70 min to review'), findsOneWidget);
      expect(find.descendant(of: panel, matching: key('finding-W01-1.1.2.1')), findsOneWidget);
      await settle(tester);
      expect(find.descendant(of: panel, matching: key('node-history')), findsOneWidget);
      expect(inPanel('Changed · Rev 2'), findsOneWidget);

      // A dependency link selects that brick.
      await tester.tap(find.descendant(of: panel, matching: key('dep-1.1.1.1')));
      await settle(tester);
      expect(key('plan-panel-1.1.1.1'), findsOneWidget);
    });

    testWidgets('the project block shows vision, assumptions, open questions and cycles', (tester) async {
      await pumpPlan(tester);
      await select(tester, 'project');
      final panel = key('plan-panel-project');
      Finder inPanel(String text) => find.descendant(of: panel, matching: find.textContaining(text));
      expect(inPanel('every key has a cap'), findsOneWidget);
      expect(inPanel('Caps are monthly'), findsOneWidget);
      expect(inPanel('Should admins override a cap?'), findsOneWidget);
      expect(inPanel('Caps enforced'), findsOneWidget);
      expect(inPanel('overspend events = 0'), findsOneWidget);
    });
  });

  group('editing (C5)', () {
    testWidgets('an edit is sent as a patch with only what changed, and makes a new revision', (tester) async {
      final (session, link) = await pumpPlan(tester);
      await select(tester, '1.1.1.2');
      await tester.tap(key('edit-node'));
      await settle(tester);
      expect(key('node-editor'), findsOneWidget);
      await type(tester, 'field-title', 'Enforce caps at the gateway');
      await tapKey(tester, 'gate-approve_before');
      await type(tester, 'field-review_min', '25');
      await tester.ensureVisible(key('save-node'));
      await tester.tap(key('save-node'));
      await settle(tester);
      final patch = lastSent(link, 'edit_plan')['patch'] as Map;
      expect(patch['base_rev'], 2);
      expect(patch['patch'], 1);
      expect(patch['ops'], [
        {
          'op': 'update',
          'code': '1.1.1.2',
          'set': {
            'title': 'Enforce caps at the gateway',
            'human_gate': ['approve_before', 'review'],
            'estimate': {'ai_turns': 40, 'review_min': 25, 'human_hours': 0.0, 'confidence': 'medium'},
          },
        },
      ]);
      expect(key('node-editor'), findsNothing);
      expect(session.plan.liveRev, 3);
      expect(find.text('Enforce caps at the gateway'), findsWidgets);
    });

    testWidgets('a change the validator refuses shows its errors inline and stays a draft', (tester) async {
      final (session, link) = await pumpPlan(tester);
      await select(tester, '1.2.1.1');
      await tester.tap(key('edit-node'));
      await settle(tester);
      await type(tester, 'field-depends_on', '9.9.9.9');
      await tester.ensureVisible(key('save-node'));
      await tester.tap(key('save-node'));
      await settle(tester);
      expect((lastSent(link, 'edit_plan')['patch'] as Map)['ops'], [
        {
          'op': 'update',
          'code': '1.2.1.1',
          'set': {
            'depends_on': ['9.9.9.9'],
          },
        },
      ]);
      expect(key('edit-refused'), findsOneWidget);
      expect(find.textContaining('Not applied: the change breaks 1 error.'), findsOneWidget);
      expect(find.textContaining('depends on 9.9.9.9'), findsOneWidget);
      expect(key('node-editor'), findsOneWidget, reason: 'the editor stays open to fix it');
      expect(session.plan.liveRev, 2, reason: 'the draft is not live');
    });

    testWidgets('add a child, move and supersede send their ops', (tester) async {
      final (_, link) = await pumpPlan(tester);
      await select(tester, '1.2.1');
      await tester.tap(key('node-menu'));
      await tester.pumpAndSettle();
      await tester.tap(key('menu-add'));
      await tester.pumpAndSettle();
      await type(tester, 'add-title', 'Warning in the dashboard');
      await type(tester, 'add-main', 'A banner at 80%');
      await type(tester, 'add-acceptance', 'The banner shows at 80%');
      await type(tester, 'add-touches', 'web/src/banner/');
      await tester.tap(key('add-confirm'));
      await settle(tester);
      final add = ((lastSent(link, 'edit_plan')['patch'] as Map)['ops'] as List).single as Map;
      expect(add['op'], 'add');
      expect(add['parent'], '1.2.1');
      expect((add['node'] as Map)['type'], 'brick');
      expect((add['node'] as Map)['title'], 'Warning in the dashboard');
      expect(key('plan-card-1.2.1.2'), findsOneWidget, reason: 'the engine gave it the next code');

      await select(tester, '1.2.1');
      await tester.tap(key('node-menu'));
      await tester.pumpAndSettle();
      await tester.tap(key('menu-move'));
      await tester.pumpAndSettle();
      await tester.tap(key('move-to'));
      await tester.pumpAndSettle();
      await tester.tap(find.textContaining('1.1  ').last);
      await tester.pumpAndSettle();
      await tester.tap(key('move-confirm'));
      await settle(tester);
      expect((lastSent(link, 'edit_plan')['patch'] as Map)['ops'], [
        {'op': 'move', 'code': '1.2.1', 'to': '1.1'},
      ]);

      await select(tester, '1.1.1.1');
      await tester.tap(key('node-menu'));
      await tester.pumpAndSettle();
      await tester.tap(key('menu-supersede'));
      await tester.pumpAndSettle();
      await type(tester, 'supersede-reason', 'Billing owns the table');
      await tester.tap(key('supersede-confirm'));
      await settle(tester);
      expect((lastSent(link, 'edit_plan')['patch'] as Map)['ops'], [
        {'op': 'supersede', 'code': '1.1.1.1', 'reason': 'Billing owns the table'},
      ]);
      expect(find.descendant(of: key('plan-card-1.1.1.1'), matching: find.text('Superseded')), findsOneWidget);
    });
  });

  group('AI edit proposals', () {
    testWidgets('ask about a node, see the diff with its rationale, accept it', (tester) async {
      final (session, link) = await pumpPlan(tester);
      await select(tester, '1.1.2.1');
      await tester.tap(key('ask-node'));
      await tester.pumpAndSettle();
      await type(tester, 'ask-text', 'Split this brick in two');
      await tester.tap(key('ask-send'));
      await settle(tester);
      expect(lastSent(link, 'propose_plan_edit'), {
        'instruction': 'Split this brick in two',
        'nodes': ['1.1.2.1'],
      });
      expect(key('proposal-P-0001'), findsOneWidget);
      expect(tester.widget<Text>(key('rationale-P-0001')).data, contains('review budget'));
      final diff = find.descendant(of: key('proposal-P-0001'), matching: key('plan-diff'));
      expect(diff, findsOneWidget);
      expect(find.descendant(of: diff, matching: key('diff-added-1.1.2.2')), findsOneWidget);
      expect(find.descendant(of: diff, matching: key('diff-added-1.1.2.3')), findsOneWidget);
      expect(find.descendant(of: diff, matching: key('diff-superseded-1.1.2.1')), findsOneWidget);

      await tapKey(tester, 'accept-P-0001');
      await settle(tester);
      expect(lastSent(link, 'accept_plan_proposal'), {'id': 'P-0001'});
      expect(session.plan.liveRev, 3);
      expect(key('plan-card-1.1.2.2'), findsOneWidget);
      expect(key('proposal-P-0001'), findsNothing, reason: 'accepted, no longer open');
    });

    testWidgets('reject a proposal for the whole plan, with a comment', (tester) async {
      final (session, link) = await pumpPlan(tester);
      await tester.tap(key('ask-plan'));
      await tester.pumpAndSettle();
      await type(tester, 'ask-text', 'Rename the project');
      await tester.tap(key('ask-send'));
      await settle(tester);
      expect(lastSent(link, 'propose_plan_edit'), {'instruction': 'Rename the project'});
      final p = key('proposal-P-0001');
      expect(p, findsOneWidget);
      expect(find.descendant(of: p, matching: key('diff-changed-1.1.1.2')), findsOneWidget);
      await tapKey(tester, 'reject-P-0001');
      await tester.pumpAndSettle();
      await type(tester, 'comment-text', 'Not now');
      await tester.tap(key('comment-confirm'));
      await settle(tester);
      expect(lastSent(link, 'reject_plan_proposal'), {'id': 'P-0001', 'comment': 'Not now'});
      expect(key('proposal-P-0001'), findsNothing);
      expect(session.plan.liveRev, 2, reason: 'nothing changed');
      expect(link.sent.where((c) => c.cmd == 'accept_plan_proposal'), isEmpty);
    });
  });

  testWidgets('revisions: pick an older one read-only, compare two', (tester) async {
    final (_, link) = await pumpPlan(tester);
    await tester.tap(key('rev-picker'));
    await tester.pumpAndSettle();
    expect(key('rev-1'), findsOneWidget);
    expect(key('rev-2'), findsOneWidget);
    await tester.tap(key('rev-1'));
    await settle(tester);
    expect(lastSent(link, 'get_plan'), {'rev': 1});
    expect(key('read-only'), findsOneWidget);
    expect(find.text('Enforce the cap in the gateway'), findsWidgets, reason: 'rev 1 title');
    expect(key('plan-gate'), findsNothing, reason: 'no gate on an old revision');
    await tester.tap(key('back-to-live'));
    await settle(tester);
    expect(key('read-only'), findsNothing);

    await tester.tap(key('compare-revs'));
    await tester.pumpAndSettle();
    await tester.tap(key('compare-go'));
    await settle(tester);
    expect(lastSent(link, 'diff_plan'), {'from': 1, 'to': 2});
    final compare = key('compare');
    expect(compare, findsOneWidget);
    expect(find.descendant(of: compare, matching: key('diff-changed-1.1.1.2')), findsOneWidget);
    expect(
      find.descendant(of: compare, matching: find.textContaining('Enforce the cap in the API gateway')),
      findsWidgets,
    );
    expect(find.descendant(of: compare, matching: find.textContaining('Warnings go by email')), findsOneWidget);
    await tester.tap(key('close-compare'));
    await settle(tester);
    expect(key('compare'), findsNothing);
  });

  group('planner run and questions', () {
    Future<(WorkspaceSession, FakeLink)> askFor(WidgetTester tester) async {
      final link = FakeLink();
      link.plan.questions['REQ-0002'] = [
        {'id': 'Q1', 'text': 'Monthly or rolling caps?', 'why': 'It changes the schema', 'default': 'Monthly caps'},
        {'id': 'Q2', 'text': 'Who gets the warning?', 'why': 'It adds a role', 'default': 'The key owner'},
        {'id': 'Q3', 'text': 'Block or only warn at 100%?', 'why': 'Enforcement', 'default': 'Block'},
      ];
      final r = await pumpPlan(tester, fake: link, seed: false);
      expect(key('plan-start'), findsOneWidget);
      expect(find.text('Plan REQ-0002'), findsOneWidget, reason: 'the ready request is picked');
      await tester.tap(key('mode-mufassal'));
      await settle(tester);
      await tester.tap(key('start-planning'));
      await settle(tester);
      expect(lastSent(link, 'plan_request'), {'request': 'REQ-0002', 'mode': 'mufassal', 'clarification': 'ask'});
      expect(key('plan-questions'), findsOneWidget);
      return r;
    }

    testWidgets('answer one, skip one, leave one: the skipped become assumptions', (tester) async {
      final (_, link) = await askFor(tester);
      expect(find.text('The planner has 3 questions about REQ-0002'), findsOneWidget);
      expect(find.text('Why it matters: It changes the schema'), findsOneWidget);
      await type(tester, 'answer-Q1', 'Rolling 30 days');
      await tester.tap(key('skip-Q2'));
      await settle(tester);
      expect(key('skipped-Q2'), findsOneWidget);
      expect(find.text('The planner will assume: The key owner'), findsOneWidget);
      await tester.tap(key('send-answers'));
      await settle(tester);
      expect(lastSent(link, 'answer_plan_questions'), {
        'request': 'REQ-0002',
        'answers': {'Q1': 'Rolling 30 days'},
        'skip': ['Q2', 'Q3'],
      });
      expect(key('plan-questions'), findsNothing);
      expect(key('plan-card-1.1.1.1'), findsOneWidget, reason: 'the plan arrived');
      expect(key('plan-gate'), findsOneWidget);
      await tester.tap(key('g1-details'));
      await settle(tester);
      final assumptions = key('g1-assumption-list');
      expect(find.descendant(of: assumptions, matching: find.textContaining('The key owner')), findsOneWidget);
      expect(find.descendant(of: assumptions, matching: find.textContaining('Block')), findsOneWidget);
      expect(find.descendant(of: assumptions, matching: find.textContaining('Monthly caps')), findsNothing);
    });

    testWidgets('skip all: the planner assumes every answer', (tester) async {
      final (_, link) = await askFor(tester);
      await tester.tap(key('skip-all'));
      await settle(tester);
      expect(lastSent(link, 'answer_plan_questions'), {'request': 'REQ-0002', 'skip': true});
      expect(key('plan-questions'), findsNothing);
      expect(
        link.plan.revisions.last['project']['assumptions'],
        containsAll(['Monthly caps', 'The key owner', 'Block']),
      );
    });

    testWidgets('progress shows live while the planner runs; a failure says why', (tester) async {
      final link = FakeLink();
      link.plan.runGate = Completer<void>();
      await pumpPlan(tester, fake: link, seed: false);
      await tester.tap(key('plan-ask'));
      await settle(tester);
      await tester.tap(key('start-planning'));
      await settle(tester);
      expect(lastSent(link, 'plan_request')['clarification'], 'skip');
      expect(key('plan-progress'), findsOneWidget);
      expect(find.text('Step 1 of 4'), findsOneWidget);
      expect(find.text('Reading the request and its sources'), findsOneWidget);
      link.emitJson({
        'type': 'stage_finished',
        'run': 'run-plan',
        'stage': 'plan',
        'outcome': 'failed',
        'error': 'model refused',
      });
      await settle(tester);
      expect(key('plan-progress'), findsNothing);
      expect(key('plan-run-error'), findsOneWidget);
    });
  });

  group('gate G1', () {
    testWidgets('the summary and Approve', (tester) async {
      final (session, link) = await pumpPlan(tester);
      final gate = key('plan-gate');
      expect(gate, findsOneWidget);
      expect(
        find.descendant(of: key('g1-tree'), matching: find.text('2 pillars · 3 features · 4 stories · 6 bricks')),
        findsOneWidget,
      );
      expect(find.descendant(of: key('g1-assumptions'), matching: find.text('2')), findsOneWidget);
      expect(find.descendant(of: key('g1-questions'), matching: find.text('1')), findsOneWidget);
      expect(find.descendant(of: key('g1-budget'), matching: find.text('160 min · 163 turns')), findsOneWidget);
      expect(find.descendant(of: key('g1-validator'), matching: find.text('Valid · 2 warnings')), findsOneWidget);
      await tester.tap(key('g1-approve'));
      await settle(tester);
      expect(lastSent(link, 'decide_plan_gate'), {'decision': 'approve', 'request': 'REQ-0001'});
      expect(session.plan.gate?.status, 'approved');
      expect(key('g1-approve'), findsNothing);
      expect(find.descendant(of: gate, matching: key('gate-status-approved')), findsOneWidget);
    });

    testWidgets('Approve with edits keeps the edits and sends them with the approval', (tester) async {
      final (session, link) = await pumpPlan(tester);
      await tester.tap(key('g1-with-edits'));
      await settle(tester);
      expect(session.plan.staging, isTrue);
      await select(tester, '1.1');
      await tester.tap(key('edit-node'));
      await settle(tester);
      await type(tester, 'field-title', 'Hard cap per key');
      await tester.ensureVisible(key('save-node'));
      await tester.tap(key('save-node'));
      await settle(tester);
      expect(link.sent.where((c) => c.cmd == 'edit_plan'), isEmpty, reason: 'kept, not sent');
      expect(key('staged-0'), findsOneWidget);
      await tester.tap(key('g1-approve-edits'));
      await settle(tester);
      final f = lastSent(link, 'decide_plan_gate');
      expect(f['decision'], 'approve_with_edits');
      expect((f['patch'] as Map)['base_rev'], 2);
      expect((f['patch'] as Map)['ops'], [
        {
          'op': 'update',
          'code': '1.1',
          'set': {'title': 'Hard cap per key'},
        },
      ]);
      expect(session.plan.gate?.status, 'approved');
      expect(session.plan.liveRev, 3);
      expect(session.plan.staging, isFalse);
    });

    testWidgets('Send back asks for a comment and the planner runs again', (tester) async {
      final (session, link) = await pumpPlan(tester);
      link.plan.runGate = Completer<void>();
      await tester.tap(key('g1-send-back'));
      await tester.pumpAndSettle();
      await type(tester, 'comment-text', 'Split the billing brick');
      await tester.tap(key('comment-confirm'));
      await settle(tester);
      expect(lastSent(link, 'decide_plan_gate'), {
        'decision': 'send_back',
        'request': 'REQ-0001',
        'comment': 'Split the billing brick',
      });
      expect(session.plan.gate?.status, 'sent_back');
      expect(key('plan-progress'), findsOneWidget, reason: 'the planner runs again');
      link.plan.runGate!.complete();
      await settle(tester);
      expect(session.plan.gate?.status, 'awaiting');
      expect(session.plan.liveRev, 3);
    });

    testWidgets('Send back when the planner cannot start again says why', (tester) async {
      final (session, link) = await pumpPlan(tester);
      link.plan.replanError = 'a stage is already running';
      await tester.tap(key('g1-send-back'));
      await tester.pumpAndSettle();
      await type(tester, 'comment-text', 'Split the billing brick');
      await tester.tap(key('comment-confirm'));
      await settle(tester);
      expect(session.plan.gate?.status, 'sent_back');
      expect(session.plan.planning, isFalse);
      expect(key('plan-progress'), findsNothing);
      expect(key('plan-run-error'), findsOneWidget);
      expect(find.textContaining('a stage is already running'), findsOneWidget);
    });

    testWidgets('Cancel asks first', (tester) async {
      final (session, link) = await pumpPlan(tester);
      await tester.tap(key('g1-cancel'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Keep plan'));
      await tester.pumpAndSettle();
      expect(link.sent.where((c) => c.cmd == 'decide_plan_gate'), isEmpty);
      await tester.tap(key('g1-cancel'));
      await tester.pumpAndSettle();
      await tester.tap(key('confirm-cancel-plan'));
      await settle(tester);
      expect(lastSent(link, 'decide_plan_gate'), {'decision': 'cancel', 'request': 'REQ-0001'});
      expect(session.plan.gate?.status, 'cancelled');
    });

    testWidgets('an agent submitter cannot decide: the view says why', (tester) async {
      final link = FakeLink();
      link.plan.agentDecider = true;
      final (session, _) = await pumpPlan(tester, fake: link);
      await tester.tap(key('g1-approve'));
      await settle(tester);
      expect(key('g1-error'), findsOneWidget);
      expect(find.text("This decision isn't yours to make"), findsOneWidget);
      expect(find.textContaining('agent:ci-bot submitted REQ-0001'), findsOneWidget);
      expect(session.plan.gate?.status, 'awaiting');
    });

    testWidgets('G1 waiting raises an alert that opens the plan', (tester) async {
      final (_, link) = await pumpPlan(tester, seed: false, open: false);
      link.plan.seed();
      link.emitJson({'type': 'plan_gate', 'gate': 'G1', 'request': 'REQ-0001', 'rev': 2, 'status': 'awaiting'});
      await settle(tester);
      expect(find.text('The plan for REQ-0001 (rev 2) waits for you at G1'), findsOneWidget);
      await tester.tap(find.text('Review plan'));
      await settle(tester);
      expect(key('plan-gate'), findsOneWidget);
    });
  });

  testWidgets('the request opens its plan, the board shows the plan and G1', (tester) async {
    final (_, link) = await pumpPlan(tester, open: false);
    await tester.tap(key('rail-requests'));
    await settle(tester);
    await tester.tap(key('request-REQ-0002'));
    await settle(tester);
    expect(key('plan-this'), findsOneWidget);
    await tester.tap(key('plan-this'));
    await settle(tester);
    expect(key('plan-start'), findsOneWidget);
    expect(find.text('Plan REQ-0002'), findsOneWidget);

    await tester.tap(key('rail-board'));
    await settle(tester);
    expect(key('node-plan:summary'), findsOneWidget);
    expect(find.descendant(of: key('node-plan:summary'), matching: find.text('REQ-0001')), findsOneWidget);
    expect(key('board-g1'), findsOneWidget);
    await tester.tap(key('node-plan:summary'));
    await settle(tester);
    expect(key('plan-gate'), findsOneWidget);
    expect(link.sent.map((c) => c.cmd), contains('get_plan'));
  });

  testWidgets('Arabic: the tree, panel and gate read right to left', (tester) async {
    await pumpPlan(tester, language: Language.ar);
    expect(find.text('الخطة'), findsWidgets);
    expect(find.text('أساس · الموجة 0'), findsWidgets);
    expect(find.text('G1 · اعتماد الخطة'), findsOneWidget);
    expect(find.text('اعتماد الخطة'), findsWidgets);
    final dir = Directionality.of(tester.element(key('plan-gate')));
    expect(dir, TextDirection.rtl);
    await select(tester, '1.1.2.1');
    expect(find.descendant(of: key('plan-panel-1.1.2.1'), matching: find.text('المُخرَج')), findsOneWidget);
    expect(tester.takeException(), isNull);
  });
}
