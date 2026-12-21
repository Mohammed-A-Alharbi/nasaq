import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_assign.dart';
import 'fake_link.dart';
import 'plan_test.dart' show key, lastSent, settle, tapKey, type;

/// A link with requests, the plan (G1 approved) and MIMAR+ revs 1 and 2 (G2 waiting).
FakeLink assignLink({bool seed = true}) {
  final link = FakeLink();
  link.intake.seed();
  link.plan.seed();
  link.plan.gates['REQ-0001']!['status'] = 'approved';
  if (seed) link.assign.seed();
  return link;
}

/// Opens the workspace on [fake] (an [assignLink] by default) and goes to the Assignment view.
Future<(WorkspaceSession, FakeLink)> pumpAssign(
  WidgetTester tester, {
  Language language = Language.en,
  FakeLink? fake,
  bool open = true,
  Size size = const Size(2400, 1600),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? assignLink();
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
    await tester.tap(key('rail-assign'));
    await settle(tester);
  }
  return (session, link);
}

/// Selects brick [code] on the canvas (or in the table).
Future<void> pick(WidgetTester tester, String code) async {
  final node = key('assign-node-$code').evaluate().isNotEmpty ? key('assign-node-$code') : key('assign-row-$code');
  await tester.ensureVisible(node);
  await tester.pump();
  await tester.tap(node, warnIfMissed: false);
  await settle(tester);
  if (key('assign-panel-$code').evaluate().isEmpty) {
    await tester.tap(key('assign-fit'));
    await settle(tester);
    await tester.tap(node, warnIfMissed: false);
    await settle(tester);
  }
  expect(key('assign-panel-$code'), findsOneWidget, reason: 'the side panel shows $code');
}

Finder inPanel(String code, String text) =>
    find.descendant(of: key('assign-panel-$code'), matching: find.textContaining(text));

EngineMessage parse(Map<String, dynamic> j) => EngineMessage.fromJson(j);

void main() {
  group('protocol', () {
    late FakeLink link;
    setUp(() => link = assignLink());

    test('assignment: MIMAR+ with waves, W0, coordinator, budget, assignments, requirements', () {
      final m = link.assign.reply(EngineCommand.getAssignment(), 'r1') as AssignmentMessage;
      expect(m.req, 'r1');
      expect(m.rev, 2);
      expect(m.planRev, 1);
      expect(m.livePlanRev, 2);
      expect(m.gate, 'awaiting');
      expect(m.stale, ['1.1.1.2']);
      final p = m.mimarPlus!;
      expect(p.meta.rev, 2);
      expect(p.meta.parentRev, 1);
      expect(p.meta.cause.kind, 'pin');
      expect([for (final w in p.waves) w.id], ['W0', 'W1', 'W2', 'W3']);
      expect(p.waves.first.foundation, isTrue);
      expect(p.waves.first.bricks, ['0.1.1.1', '0.1.1.2']);
      expect(p.waveOf('1.1.2.1'), 'W3');
      expect(p.addedDependencies.single.brick, '1.1.2.1');
      expect(p.addedDependencies.single.after, '1.1.1.2');
      expect(p.addedDependencies.single.reason, contains('touch'));
      final a = p.assignments['1.1.2.1']!;
      expect(a.model.pin, fakeRouteModels['smart']);
      expect(a.model.pinned, isTrue);
      expect(a.model.resolved, fakeRouteModels['smart']);
      expect(a.difficulty.score, inInclusiveRange(1, 10));
      expect(a.difficulty.factors.keys, containsAll(['reasoning', 'blast', 'risk']));
      expect(a.verifier, isNotNull);
      expect(a.estimate.aiCostUsd, greaterThan(0));
      expect(p.budget.capUsd, 5.0);
      expect(p.budget.over, isTrue);
      expect([for (final o in p.budget.options) o.id], ['O1', 'O2']);
      expect(p.budget.options.first.kind, 'cheaper_routes');
      expect(p.budget.options.first.withinCap, isTrue);
      expect(p.budget.options.first.changes, isNotEmpty);
      expect(p.budget.options.last.kind, 'raise_cap');
      expect(p.budget.options.last.capUsd, 6.0);
      expect(p.unassignable.single.brick, '1.2.1.1');
      expect([for (final x in p.unassignable.single.actions) x.kind], ['install_hirfa', 'mark_human', 'change_plan']);
      expect(p.unassignable.single.actions[1].engineCommand?.cmd, 'pin_assign_model');
      expect(p.unassignable.single.actions[1].engineCommand?.fields['binding'], 'human');
      expect(p.requirements.count, greaterThan(0));
      expect(p.coordinator.reason, isNotEmpty);
      expect(m.pool, isEmpty, reason: 'the protocol lists no pool: the model falls back to routes and MIMAR+');
    });

    test('brick_assignment, assign_revisions, assign_diff, assign_stale, assign_gate', () {
      final b = link.assign.reply(EngineCommand.getAssignment(brick: '1.1.1.2'), 'r2') as BrickAssignmentMessage;
      expect(b.brick, '1.1.1.2');
      expect(b.wave, 'W2');
      expect(b.stale, isTrue);
      expect(b.staleReasons, isNotEmpty);
      expect(b.assignment, isNotNull);

      final r = link.assign.reply(EngineCommand.listAssignRevisions(), 'r3') as AssignRevisionsMessage;
      expect(r.currentRev, 2);
      expect([for (final x in r.items) x.rev], [2, 1]);
      expect(r.items.first.current, isTrue);
      expect(r.items.first.cause.kind, 'pin');
      expect(r.items.first.estimatedUsd, isNotNull);

      final d = link.assign.reply(EngineCommand.diffAssignment(1, 2), 'r4') as AssignDiffMessage;
      expect(d.diff.from, 1);
      expect(d.diff.to, 2);
      expect(d.diff.bricks, ['1.1.2.1']);
      expect(d.diff.changed.single.fields.map((f) => f.field), contains('model.pin'));

      final st = link.assign.reply(EngineCommand.listAssignStale(), 'r5') as AssignStaleMessage;
      expect(st.rev, 2);
      expect(st.planRev, 1);
      expect(st.livePlanRev, 2);
      expect(st.items.single.brick, '1.1.1.2');
      expect(st.reasonsFor('1.1.1.2'), isNotEmpty);

      final g = link.assign.reply(EngineCommand.getAssignGate(), 'r6') as AssignGateMessage;
      expect(g.gate.gate, 'G2');
      expect(g.gate.request, 'REQ-0001');
      expect(g.gate.awaiting, isTrue);
      expect(g.gate.blocked, hasLength(3));
    });

    test('assign_edited after a pin changes only that brick', () {
      final e = link.assign.reply(
        EngineCommand.pinAssignModel('1.1.1.1', 'route:smart', baseRev: 2),
        'r7',
      ) as AssignEditedMessage;
      expect(e.rev, 3);
      expect(e.parentRev, 2);
      expect(e.cause.kind, 'pin');
      expect(e.diff.bricks, ['1.1.1.1']);
      expect(e.budget?.estimatedUsd, isNotNull);
      final refused = link.assign.reply(EngineCommand.pinAssignModel('1.1.1.1', 'openai:gpt-x'), 'r8') as ErrorMessage;
      expect(refused.code, 'not_allowed');
      final stale = link.assign.reply(EngineCommand.unpinAssignModel('1.1.1.1', baseRev: 1), 'r9') as ErrorMessage;
      expect(stale.code, 'conflict');
    });

    test('tolerant: unknown fields are ignored, optional fields optional, odd types survive', () {
      final m = parse({
        'type': 'assignment',
        'rev': 4,
        'future_field': {'x': 1},
        'mimar_plus': {
          'mimar_plus': 1,
          'meta': {'rev': 4, 'cause': 'not an object', 'assigner': null},
          'waves': [
            {
              'id': 'W0',
              'kind': 'foundation',
              'bricks': ['0.1.1.1'],
              'colour': 'blue',
            },
            'junk',
          ],
          'assignments': {
            '0.1.1.1': {
              'difficulty': {
                'score': 3.0,
                'factors': {'reasoning': 1, 'new_factor': 2},
              },
              'model': {'route': 'fast', 'escalate': null},
              'hiraf': ['core', 7],
            },
            'bad': 'not an object',
          },
          'budget': {'estimated_usd': '1.5', 'options': 'none'},
          'unassignable': [
            {
              'brick': '9',
              'problem': 'new_kind',
              'reason': 'r',
              'actions': [{}],
            },
          ],
        },
      }) as AssignmentMessage;
      expect(m.rev, 4);
      expect(m.state, 'ready');
      expect(m.gate, 'none');
      expect(m.stale, isEmpty);
      final p = m.mimarPlus!;
      expect(p.waves.single.foundation, isTrue);
      expect(p.assignments.keys, ['0.1.1.1']);
      final a = p.assignments['0.1.1.1']!;
      expect(a.difficulty.score, 3);
      expect(a.difficulty.factors['new_factor'], 2);
      expect(a.model.route, 'fast');
      expect(a.model.escalate.isEmpty, isTrue);
      expect(a.model.pin, isNull);
      expect(a.hiraf, ['core', '7']);
      expect(a.verifier, isNull);
      expect(p.budget.capUsd, isNull);
      expect(p.budget.options, isEmpty);
      expect(p.unassignable.single.actions.single.engineCommand, isNull);
      expect(p.coordinator.single, isTrue);

      final g = parse({'type': 'assign_gate', 'gate': 'G2'}) as AssignGateMessage;
      expect(g.gate.status, 'none');
      expect(g.gate.blocked, isEmpty);
      final d = parse({'type': 'assign_diff', 'from': 1, 'to': 2, 'waves': null}) as AssignDiffMessage;
      expect(d.diff.isEmpty, isTrue);
      expect(d.diff.wavesChanged, isFalse);
      final e = parse({'type': 'assign_edited', 'rev': 5}) as AssignEditedMessage;
      expect(e.diff.isEmpty, isTrue);
      final s = parse({
        'type': 'assign_stale',
        'items': [
          {'brick': '1', 'reasons': 'x'},
        ],
      }) as AssignStaleMessage;
      expect(s.items.single.brick, '1');
      final r = parse({
        'type': 'assign_revisions',
        'items': [
          {'rev': 1},
        ],
      }) as AssignRevisionsMessage;
      expect(r.items.single.cause.kind, isEmpty);
      final b = parse({'type': 'brick_assignment', 'brick': '1', 'assignment': null}) as BrickAssignmentMessage;
      expect(b.assignment, isNull);
      expect(b.unassignable, isEmpty);
      // An assignment without a pool field: the pool comes from routes and the models MIMAR+ names.
      expect(
        parse({
          'type': 'assignment',
          'pool': [
            'a:b',
            {'model': 'c:d'},
            3,
          ],
        }) is AssignmentMessage,
        isTrue,
      );
      expect(
        (parse({
          'type': 'assignment',
          'pool': [
            'a:b',
            {'model': 'c:d'},
          ],
        }) as AssignmentMessage).pool,
        ['a:b', 'c:d'],
      );
    });

    test('commands carry the protocol names', () {
      expect(EngineCommand.assignPlan(review: false, dryRun: true).fields, {'review': false, 'dry_run': true});
      expect(EngineCommand.getAssignment(rev: 2, brick: '1.1').fields, {'rev': 2, 'brick': '1.1'});
      expect(EngineCommand.diffAssignment(1, 3).fields, {'from': 1, 'to': 3});
      expect(EngineCommand.pinAssignModel('1.1', 'human', baseRev: 2).fields, {
        'brick': '1.1',
        'binding': 'human',
        'base_rev': 2,
      });
      expect(EngineCommand.unpinAssignModel('1.1').cmd, 'unpin_assign_model');
      expect(EngineCommand.reassignBrick('1.1', baseRev: 4).fields, {'brick': '1.1', 'base_rev': 4});
      expect(EngineCommand.chooseAssignOption('O1', baseRev: 2).fields, {'option': 'O1', 'base_rev': 2});
      expect(EngineCommand.listAssignStale().cmd, 'list_assign_stale');
      expect(EngineCommand.getAssignGate().cmd, 'get_assign_gate');
      final d = EngineCommand.decideAssignGate(
        'approve_with_edits',
        edits: const AssignGateEdits(option: 'O1', pins: {'1.1': 'route:fast', '1.2': null}),
      );
      expect(d.cmd, 'decide_assign_gate');
      expect(d.fields['decision'], 'approve_with_edits');
      expect(d.fields['edits'], {
        'option': 'O1',
        'pins': {'1.1': 'route:fast', '1.2': null},
      });
    });
  });

  group('waves canvas (C6)', () {
    testWidgets('lanes per wave with W0 apart, brick cards with their fields, conflicts, stale and pinned', (
      tester,
    ) async {
      final (_, link) = await pumpAssign(tester);
      final cmds = link.sent.map((c) => c.cmd);
      expect(cmds, containsAll(['get_assignment', 'list_assign_revisions', 'list_assign_stale', 'get_assign_gate']));
      for (final w in ['W0', 'W1', 'W2', 'W3', 'off']) {
        expect(key('wave-lane-$w'), findsOneWidget, reason: 'lane $w');
      }
      expect(find.text('Asas: foundation'), findsOneWidget);
      expect(key('wave-reasons-W2'), findsOneWidget, reason: 'W2 says why 1.1.2.1 moved out');
      for (final c in ['0.1.1.1', '0.1.1.2', '1.1.1.1', '1.1.1.2', '1.1.2.1', '1.2.1.1']) {
        expect(key('assign-card-$c'), findsOneWidget, reason: '$c is drawn');
      }
      expect(key('conflict-1.1.1.2-1.1.2.1'), findsOneWidget);
      expect(key('stale-1.1.1.2'), findsOneWidget);
      expect(key('pinned-1.1.2.1'), findsOneWidget);
      expect(key('stale-1.1.1.1'), findsNothing);
      expect(key('difficulty-1.1.2.1'), findsOneWidget);
      expect(find.descendant(of: key('assign-card-1.1.2.1'), matching: find.text('smart')), findsOneWidget);
      expect(find.descendant(of: key('assign-card-1.1.2.1'), matching: find.text('claude-opus-5-5')), findsOneWidget);
      expect(
        find.descendant(of: key('assign-card-1.2.1.1'), matching: find.textContaining('email')),
        findsWidgets,
        reason: 'the unassignable card says why',
      );
      expect(key('waves-minimap'), findsOneWidget);
      expect(key('assign-coordinator'), findsOneWidget);
      expect(key('g2-status-awaiting'), findsWidgets);
      expect(tester.takeException(), isNull);
    });

    testWidgets('the difficulty tooltip lists its factors; dependency edges toggle; the table sorts', (tester) async {
      await pumpAssign(tester);
      final tip = tester.widget<Tooltip>(
        find.ancestor(of: key('difficulty-1.1.2.1'), matching: find.byType(Tooltip)).first,
      );
      expect(tip.message, contains('Risk'));
      expect(tip.message, contains('Reasoning'));
      expect(tester.widget<FilterChip>(key('assign-toggle-deps')).selected, isTrue);
      await tester.tap(key('assign-toggle-deps'));
      await settle(tester);
      expect(tester.widget<FilterChip>(key('assign-toggle-deps')).selected, isFalse);

      await tester.tap(find.text('Table'));
      await settle(tester);
      expect(key('assign-table'), findsOneWidget);
      List<String> rows() => [
        for (final e
            in find
                .byWidgetPredicate((w) => w.key is ValueKey && '${(w.key as ValueKey).value}'.startsWith('assign-row-'))
                .evaluate())
          '${(e.widget.key as ValueKey).value}'.substring('assign-row-'.length),
      ];
      expect(rows().first, '0.1.1.1', reason: 'by wave first');
      await tester.tap(key('sort-cost'));
      await settle(tester);
      expect(rows().first, '1.1.2.1', reason: 'the dearest first');
      await tester.tap(key('sort-difficulty'));
      await settle(tester);
      final order = rows();
      expect(order.length, 6);
      // Keyboard: ↓ selects the first row, then the next.
      await tester.tap(key('assign-row-${order.first}'));
      await settle(tester);
      expect(key('assign-panel-${order.first}'), findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await settle(tester);
      expect(key('assign-panel-${order[1]}'), findsOneWidget);
    });

    testWidgets('dragging a lane header saves the layout as assign:<wave>', (tester) async {
      final (session, _) = await pumpAssign(tester);
      final header = key('wave-stats-W1');
      await tester.drag(header, const Offset(120, 40));
      await settle(tester);
      expect(session.layout?.nodes['assign:W1'], isNotNull);
    });
  });

  group('side panel', () {
    testWidgets('the assignment in full, reasons, plan fields and the link to the Plan view', (tester) async {
      await pumpAssign(tester);
      await pick(tester, '1.1.2.1');
      expect(inPanel('1.1.2.1', 'claude-opus-5-5'), findsWidgets);
      expect(key('panel-fallback'), findsOneWidget);
      expect(key('panel-factors'), findsOneWidget);
      expect(key('panel-cost'), findsOneWidget);
      expect(inPanel('1.1.2.1', 'In the plan'), findsOneWidget);
      expect(inPanel('1.1.2.1', 'Unpin'), findsOneWidget);
      await tapKey(tester, 'open-in-plan');
      await settle(tester);
      expect(key('plan-panel-1.1.2.1'), findsOneWidget, reason: 'the Plan view selected the brick');
    });

    testWidgets('a stale brick says why and re-assigns: only that brick changes', (tester) async {
      final (_, link) = await pumpAssign(tester);
      await pick(tester, '1.1.1.2');
      expect(key('panel-stale'), findsOneWidget);
      await tapKey(tester, 'reassign-brick');
      await settle(tester);
      expect(lastSent(link, 'reassign_brick'), {'brick': '1.1.1.2', 'base_rev': 2});
      expect(key('assign-edit-result'), findsOneWidget);
      expect(key('only-one-brick'), findsOneWidget);
      expect(find.descendant(of: key('assign-edit-result'), matching: key('adiff-changed-1.1.1.2')), findsOneWidget);
      expect(find.text('Now MIMAR+ rev 3'), findsOneWidget);
      expect(key('stale-1.1.1.2'), findsNothing, reason: 'no longer stale');
    });

    testWidgets('pin offers only routes and pool models, sends the binding, then unpin', (tester) async {
      final (session, link) = await pumpAssign(tester);
      await pick(tester, '1.1.1.1');
      await tapKey(tester, 'pin-model');
      await settle(tester);
      for (final m in session.assign.pool) {
        expect(key('pin-option-$m'), findsOneWidget, reason: '$m is in the pool');
      }
      expect(key('pin-option-route:fast'), findsOneWidget);
      expect(key('pin-option-human'), findsOneWidget);
      expect(key('pin-option-openai:gpt-x'), findsNothing);
      await tester.tap(key('pin-option-route:smart'));
      await tester.pump();
      await tester.tap(key('pin-confirm'));
      await settle(tester);
      expect(lastSent(link, 'pin_assign_model'), {'brick': '1.1.1.1', 'binding': 'route:smart', 'base_rev': 2});
      expect(key('only-one-brick'), findsOneWidget);
      expect(key('pinned-1.1.1.1'), findsOneWidget);
      await tapKey(tester, 'unpin-model');
      await settle(tester);
      expect(lastSent(link, 'unpin_assign_model'), {'brick': '1.1.1.1', 'base_rev': 3});
      expect(key('pinned-1.1.1.1'), findsNothing);
    });

    testWidgets('a refused pin shows the engine\'s reason', (tester) async {
      final (session, link) = await pumpAssign(tester);
      link.reply = (c, req) => c.cmd == 'pin_assign_model'
          ? ErrorMessage(req: req, code: 'not_allowed', message: 'not in the pool')
          : link.answer(c, req);
      await pick(tester, '1.1.1.1');
      await session.assign.pin('1.1.1.1', 'openai:gpt-x');
      await settle(tester);
      expect(key('assign-edit-refused'), findsOneWidget);
      expect(find.text('not in the pool'), findsOneWidget);
    });
  });

  group('budget, requirements, unassignable', () {
    testWidgets('over budget: per wave and route, options with estimates, apply one', (tester) async {
      final (_, link) = await pumpAssign(tester);
      expect(key('budget-over'), findsOneWidget);
      expect(key('budget-wave-W0'), findsOneWidget);
      expect(key('budget-route-smart'), findsOneWidget);
      expect(key('budget-option-O1'), findsOneWidget);
      expect(key('budget-option-O2'), findsOneWidget);
      expect(tester.widget<Text>(key('option-estimate-O1')).data, contains(r'New estimate $4.29'));
      expect(key('option-change-O1-1.1.1.1'), findsOneWidget);
      expect(find.text(r'Raise the cap to $6.00'), findsOneWidget);
      await tapKey(tester, 'apply-option-O1');
      await settle(tester);
      expect(lastSent(link, 'choose_assign_option'), {'option': 'O1', 'base_rev': 2});
      expect(key('budget-within'), findsOneWidget);
      expect(key('budget-option-O1'), findsNothing, reason: 'within the cap: no options');
    });

    testWidgets('requirements, and unassignable actions send their command', (tester) async {
      final (_, link) = await pumpAssign(tester);
      expect(key('needs-card'), findsOneWidget);
      expect(key('req-isolation'), findsOneWidget);
      expect(key('unassignable-1.2.1.1'), findsOneWidget);
      expect(key('action-1.2.1.1-install_hirfa'), findsOneWidget);
      expect(find.textContaining('nasaq hirfa install email'), findsOneWidget);
      await tapKey(tester, 'action-1.2.1.1-mark_human');
      await settle(tester);
      expect(lastSent(link, 'pin_assign_model'), containsPair('binding', 'human'));
      expect(lastSent(link, 'pin_assign_model'), containsPair('brick', '1.2.1.1'));
      expect(key('unassignable-1.2.1.1'), findsNothing);
    });

    testWidgets('install a Hirfa opens the Toolchain view', (tester) async {
      await pumpAssign(tester);
      await tapKey(tester, 'action-1.2.1.1-install_hirfa');
      await settle(tester);
      expect(find.byKey(const ValueKey('tab-view:toolchain')), findsOneWidget);
    });
  });

  group('gate G2', () {
    testWidgets('summary, why Approve waits, then approve once it can', (tester) async {
      final (session, link) = await pumpAssign(tester);
      expect(key('assign-gate'), findsOneWidget);
      expect(find.descendant(of: key('g2-bricks'), matching: find.text('6')), findsOneWidget);
      expect(find.descendant(of: key('g2-waves'), matching: find.text('4')), findsOneWidget);
      expect(find.descendant(of: key('g2-unassignable'), matching: find.text('1')), findsOneWidget);
      expect(key('g2-blocked'), findsOneWidget);
      expect(tester.widget<FilledButton>(key('g2-approve')).onPressed, isNull);
      await session.assign.reassign('1.1.1.2');
      await session.assign.pin('1.2.1.1', 'human');
      await settle(tester);
      expect(key('g2-blocked'), findsNothing);
      await tapKey(tester, 'g2-approve');
      await settle(tester);
      expect(lastSent(link, 'decide_assign_gate'), {'decision': 'approve'});
      expect(key('g2-status-approved'), findsWidgets);
    });

    testWidgets('approve with changes keeps pins and an option and sends them as edits', (tester) async {
      final (_, link) = await pumpAssign(tester);
      await tapKey(tester, 'g2-with-changes');
      await settle(tester);
      await pick(tester, '1.2.1.1');
      await tapKey(tester, 'pin-model');
      await settle(tester);
      await tester.tap(key('pin-option-human'));
      await tester.pump();
      await tester.tap(key('pin-confirm'));
      await settle(tester);
      expect(key('pin-staged'), findsOneWidget);
      expect(link.sent.where((c) => c.cmd == 'pin_assign_model'), isEmpty, reason: 'kept, not sent');
      await tapKey(tester, 'apply-option-O1');
      await settle(tester);
      expect(key('staged-option'), findsOneWidget);
      expect(key('staged-pin-1.2.1.1'), findsOneWidget);
      await tapKey(tester, 'g2-approve-edits');
      await settle(tester);
      final sent = lastSent(link, 'decide_assign_gate');
      expect(sent['decision'], 'approve_with_edits');
      expect(sent['edits'], {
        'option': 'O1',
        'pins': {'1.2.1.1': 'human'},
      });
    });

    testWidgets('send back asks for a reason and follows the planner', (tester) async {
      final (_, link) = await pumpAssign(tester);
      await tapKey(tester, 'g2-send-back');
      await settle(tester);
      await type(tester, 'comment-text', 'Split 1.1.2.1');
      await tester.tap(key('comment-confirm'));
      await settle(tester);
      expect(lastSent(link, 'decide_assign_gate'), {'decision': 'send_back', 'comment': 'Split 1.1.2.1'});
      expect(key('g2-status-sent_back'), findsWidgets);
    });

    testWidgets('cancel asks first; an agent that can\'t decide is told why', (tester) async {
      final link = assignLink();
      link.assign.agentDecider = true;
      await pumpAssign(tester, fake: link);
      await tapKey(tester, 'g2-cancel');
      await settle(tester);
      await tester.tap(key('confirm-cancel-assign'));
      await settle(tester);
      expect(lastSent(link, 'decide_assign_gate'), {'decision': 'cancel'});
      expect(key('g2-error'), findsOneWidget);
      expect(find.text('This decision isn\'t yours to make'), findsOneWidget);
      expect(find.textContaining('agent:ci-bot'), findsOneWidget);
    });

    testWidgets('a G2 notice opens the Assignment view', (tester) async {
      final link = assignLink(seed: false);
      final (session, _) = await pumpAssign(tester, fake: link, open: false);
      expect(session.assign.plus, isNull);
      // The assigner runs; G2 opens while the Board is shown.
      link.assign.seed();
      link.emitJson(link.assign.answer('get_assign_gate', const {}, null)!);
      await settle(tester);
      expect(find.textContaining('waits for you at G2'), findsOneWidget);
      await tester.tap(find.text('Review assignment'));
      await settle(tester);
      expect(key('assign-gate'), findsOneWidget);
    });
  });

  group('running the assigner', () {
    testWidgets('needs G1; then the steps show live and MIMAR+ follows', (tester) async {
      final link = assignLink(seed: false);
      link.plan.gates['REQ-0001']!['status'] = 'awaiting';
      final hold = Completer<void>();
      link.assign.runGate = hold;
      final (session, _) = await pumpAssign(tester, fake: link);
      expect(key('assign-start'), findsOneWidget);
      expect(tester.widget<FilledButton>(key('start-assigning')).onPressed, isNull, reason: 'G1 waits');
      link.plan.gates['REQ-0001']!['status'] = 'approved';
      await session.plan.loadGate();
      await settle(tester);
      await tapKey(tester, 'start-assigning');
      await settle(tester);
      expect(lastSent(link, 'assign_plan'), {'review': true});
      expect(key('assign-progress'), findsOneWidget);
      expect(find.textContaining('Step 1 of 4'), findsOneWidget);
      hold.complete();
      await settle(tester);
      await settle(tester);
      expect(key('assign-progress'), findsNothing);
      expect(key('wave-lane-W0'), findsOneWidget);
      expect(key('assign-gate'), findsOneWidget);
    });
  });

  group('board', () {
    testWidgets('the assign stage shows MIMAR+, waves, cost and G2, and opens the Assignment view', (tester) async {
      await pumpAssign(tester, open: false);
      await settle(tester);
      expect(key('node-assign:summary'), findsOneWidget);
      expect(find.descendant(of: key('node-assign:summary'), matching: find.text('MIMAR+ rev 2')), findsOneWidget);
      expect(key('assign-summary-waves'), findsOneWidget);
      expect(find.text('4 waves'), findsOneWidget);
      expect(key('assign-summary-cost'), findsOneWidget);
      expect(key('board-g2'), findsOneWidget);
      await tester.tap(key('board-g2'));
      await settle(tester);
      expect(key('assign-gate'), findsOneWidget);
    });
  });

  group('Arabic', () {
    testWidgets('right to left, codes and models stay left to right, no overflow', (tester) async {
      await pumpAssign(tester, language: Language.ar);
      expect(find.text('التوزيع'), findsWidgets);
      expect(find.text('أساس'), findsOneWidget);
      expect(Directionality.of(tester.element(find.text('البوابة G2: اعتماد التوزيع'))), TextDirection.rtl);
      expect(Directionality.of(tester.element(key('assign-card-1.1.2.1'))), TextDirection.ltr);
      await pick(tester, '1.1.2.1');
      expect(tester.takeException(), isNull);
    });

    testWidgets('narrow window: the panel goes under the waves without overflow', (tester) async {
      await pumpAssign(tester, size: const Size(1100, 1400));
      await pick(tester, '1.1.1.2');
      expect(tester.takeException(), isNull);
    });
  });
}
