import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/context.dart';

import 'fake_link.dart';
import 'plan_test.dart' show key, lastSent, tapKey, type;
import 'run_test.dart' show pumpRun, runLink, runOn;

/// Pumps until [done] holds (the fake coordinator plays its waves on zero-length pauses).
Future<void> settle(WidgetTester tester, bool Function() done, {int max = 400}) async {
  for (var i = 0; i < max && !done(); i++) {
    await tester.pump(const Duration(milliseconds: 20));
  }
  await tester.pump();
  expect(done(), isTrue, reason: 'the run did not get there');
}

ExecutionRun run(WorkspaceSession s) => s.execution.run!;

/// Opens the Run view, previews a run of the whole plan and starts it, until it pauses at 80 %.
Future<(WorkspaceSession, FakeLink)> startPlan(
  WidgetTester tester, {
  Language language = Language.en,
  FakeLink? fake,
  Size size = const Size(2400, 1800),
  bool Function(WorkspaceSession)? until,
}) async {
  final (session, link) = await pumpRun(tester, language: language, fake: fake, size: size);
  await tapKey(tester, 'whole-plan-preview');
  await runOn(tester);
  expect(key('waves-start-panel'), findsOneWidget);
  await tapKey(tester, 'waves-start');
  await settle(tester, () => until?.call(session) ?? (session.execution.run?.paused ?? false));
  return (session, link);
}

void main() {
  group('a run of the whole plan', () {
    testWidgets('the dry run shows the waves, budget, review capacity and coordinator', (tester) async {
      final (session, link) = await pumpRun(tester);
      await tapKey(tester, 'whole-plan-preview');
      await runOn(tester);
      final dry = lastSent(link, 'run_start');
      expect(dry['plan'], isTrue);
      expect(dry['dry_run'], isTrue);
      expect(key('waves-start-panel'), findsOneWidget);
      for (final w in ['W1', 'W2', 'W3', 'W4']) {
        expect(key('plan-wave-$w'), findsOneWidget, reason: w);
      }
      expect(find.text('2 builders at once'), findsOneWidget);
      expect(find.text('Run 6 bricks in 4 waves on nasaq/run-0001'), findsOneWidget);
      expect(tester.widget<Text>(key('plan-budget')).data, contains(r'$2.00'));
      expect(find.text('90 min of your review a day'), findsOneWidget);
      expect(find.text('anthropic:claude-sonnet-5-5'), findsWidgets);
      expect(
        find.descendant(of: key('waves-start-panel'), matching: find.byType(FilledButton)),
        findsOneWidget,
        reason: 'one primary action',
      );
      await tapKey(tester, 'parallel-plus');
      await runOn(tester);
      expect(lastSent(link, 'run_start')['max_parallel'], 3);
      expect(find.text('3 builders at once'), findsOneWidget);
      await tapKey(tester, 'parallel-minus');
      await runOn(tester);
      expect(lastSent(link, 'run_start')['max_parallel'], 2);
      expect(session.execution.run, isNull, reason: 'a dry run writes nothing');
    });

    testWidgets('waves as lanes: two builders, a conflict resolved by rebase, a fallback, the 80 % pause', (
      tester,
    ) async {
      final (session, link) = await startPlan(tester);
      final start = lastSent(link, 'run_start');
      expect(start['plan'], isTrue);
      expect(start['dry_run'], isNull);
      expect(start['by'], 'user:local');
      final r = run(session);
      expect(r.waved, isTrue);
      expect(r.pause!.reason, 'budget_80');
      expect(key('waves-panel'), findsOneWidget);
      // The header: the host, and that closing the window doesn't stop it.
      expect(find.text('Runs in the engine · pid 5012'), findsOneWidget);
      expect(key('detach-note'), findsOneWidget);
      expect(key('run-status-paused'), findsWidgets);
      // Waves as lanes, with a card per brick.
      expect(key('wave-W1-done'), findsOneWidget);
      expect(key('wave-W2-done'), findsOneWidget);
      expect(key('wave-W3-pending'), findsOneWidget);
      for (final b in ['0.1.1.1', '0.1.1.2', '1.1.1.1', '1.1.1.2', '1.1.2.1', '1.2.1.1']) {
        expect(key('lane-brick-$b'), findsOneWidget, reason: b);
      }
      expect(key('builder-lane-1'), findsOneWidget);
      expect(key('builder-lane-2'), findsOneWidget);
      // Both W1 bricks held a lane at once.
      final lanes = session.execution.waves!;
      expect(r.brick('0.1.1.1')!.history.where((h) => h.state == 'dispatched').length, 2);
      expect(r.brick('0.1.1.1')!.attempt, 2);
      // 0.1.1.2 merged first; 0.1.1.1 conflicted, was rebased and merged.
      expect(lanes.integration.where((m) => m.step == 'merged').map((m) => m.brick), ['0.1.1.2', '0.1.1.1', '1.1.1.1']);
      expect(key('integration-order'), findsOneWidget);
      expect(key('conflict-0.1.1.1-conflict'), findsOneWidget);
      expect(key('conflict-0.1.1.1-rebase'), findsOneWidget);
      expect(find.textContaining('first conflict: rebase and resolve'), findsOneWidget);
      // The coordinator's call, shown as the model's.
      expect(key('decision-0-conflict'), findsOneWidget);
      expect(find.descendant(of: key('decision-0-conflict'), matching: key('decided-by-model')), findsOneWidget);
      expect(find.descendant(of: key('conflict-0.1.1.1-conflict'), matching: key('decided-by-code')), findsOneWidget);
      // The fallback.
      expect(key('failure-1.1.1.1-1-fallback'), findsOneWidget);
      expect(find.text('openrouter:qwen/qwen-3-coder → anthropic:claude-sonnet-5-5'), findsOneWidget);
      expect(r.brick('1.1.1.1')!.modelsTried.last, 'anthropic:claude-sonnet-5-5');
      // The Git graph: the run branch and a row per brick.
      expect(key('git-graph'), findsOneWidget);
      expect(key('graph-run-row'), findsOneWidget);
      expect(key('graph-row-0.1.1.2'), findsOneWidget);
      expect(lanes.graph!.merges.length, 3);
      // The budget: the meter with its thresholds, and the decision.
      expect(key('run-budget-meter'), findsOneWidget);
      expect(tester.widget<Text>(key('budget-thresholds')).data, contains(r'$1.60'));
      expect(key('budget-decision-budget_80'), findsOneWidget);
      expect(
        find.descendant(of: key('budget-decision'), matching: find.byType(FilledButton)),
        findsOneWidget,
        reason: 'one primary action',
      );
      expect(find.text(r'Continue to the $2.00 cap'), findsOneWidget);
      expect(find.text(r'Raise the cap to $3.00 and continue'), findsOneWidget);
      expect(find.text('Stop the run'), findsOneWidget);
      expect(key('run-resume'), findsNothing, reason: 'a budget pause is decided on its card');
      expect(key('review-used'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('resume after 80 %, an engine restart, a send-back, then a review merges the last brick', (
      tester,
    ) async {
      final (session, link) = await startPlan(tester);
      await tapKey(tester, 'budget-resume');
      await settle(
        tester,
        () => run(session).brick('1.1.2.1')?.awaitingGate != null && run(session).sendBacks.isNotEmpty,
      );
      expect(lastSent(link, 'run_resume')['by'], 'user:local');
      final r = run(session);
      expect(r.budget!.acknowledged, isTrue);
      expect(key('budget-acknowledged'), findsOneWidget);
      // Resumed after a restart: another engine took the run over.
      expect(key('recovered-banner'), findsOneWidget);
      expect(find.text('Resumed after a restart'), findsOneWidget);
      expect(find.text('Runs in the engine · pid 6230'), findsOneWidget);
      expect(session.execution.waves!.recovered!.mergesConfirmed, ['1.1.1.1']);
      // 1.1.1.2: escalated once, then sent back to the planner.
      expect(r.brick('1.1.1.2')!.state, 'blocked');
      expect(r.brick('1.1.1.2')!.sentBack!.proposal, 'P-0004');
      expect(key('send-back-1.1.1.2'), findsOneWidget);
      expect(find.textContaining('proposal P-0004'), findsOneWidget);
      expect(find.text('Open P-0004 in the plan'), findsOneWidget);
      expect(key('failure-1.1.1.2-2-escalate'), findsOneWidget);
      expect(key('failure-1.1.1.2-3-send_back'), findsOneWidget);
      expect(link.sent.map((c) => c.cmd), contains('list_plan_proposals'));
      // The review waits for you: the lane card carries the gate.
      expect(key('lane-gate-1.1.2.1'), findsOneWidget);
      expect(key('run-status-waiting'), findsWidgets);
      await tester.tap(key('lane-brick-1.1.2.1'));
      await runOn(tester);
      expect(key('brick-panel-1.1.2.1'), findsOneWidget);
      expect(key('waves-brick-1.1.2.1'), findsOneWidget);
      expect(key('decision-card'), findsOneWidget);
      await tapKey(tester, 'gate-approve');
      await settle(tester, () => run(session).status == 'blocked');
      final d = lastSent(link, 'decide_brick_gate');
      expect(d['decision'], 'approve');
      expect(d['run'], r.id);
      expect(run(session).brick('1.1.2.1')!.state, 'done');
      expect(run(session).brick('1.2.1.1')!.state, 'ready', reason: 'it depends on the brick sent back');
      // Its own Git graph.
      expect(key('git-graph-1.1.2.1'), findsOneWidget);
      await tapKey(tester, 'back-to-run');
      await runOn(tester);
      expect(key('waves-panel'), findsOneWidget);
      expect(key('integration-1.1.2.1'), findsOneWidget);
      // The send-back opens the plan.
      await tapKey(tester, 'open-proposal-1.1.1.2');
      await runOn(tester);
      expect(key('waves-panel'), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a window that reattaches replays what it missed, and nothing twice', (tester) async {
      final (session, link) = await pumpRun(tester);
      await tapKey(tester, 'whole-plan-preview');
      await runOn(tester);
      await tapKey(tester, 'waves-start');
      await settle(tester, () => (session.execution.waves?.lastSeq ?? 0) > 3);
      // The window goes away while the run goes on in the engine.
      link.execution.coordinator.attached = false;
      final seen = session.execution.waves?.lastSeq ?? 0;
      for (var i = 0; i < 60; i++) {
        await tester.pump(const Duration(milliseconds: 20));
      }
      expect(link.execution.coordinator.run!['status'], 'paused', reason: 'the run went on without a window');
      // It opens again: it attaches after the last message it saw.
      session.execution.waves!.attached = false;
      await session.execution.load();
      await settle(tester, () => session.execution.run!.paused);
      final attach = lastSent(link, 'attach_run');
      expect(attach['after'], seen);
      final w = session.execution.waves!;
      expect(w.failures.where((f) => f.action == 'fallback').length, 1);
      expect(w.integration.where((m) => m.step == 'merged').length, 3);
      expect(w.decisions.length, 1);
      // A message seen already is dropped.
      final before = w.integration.length;
      final replay = link.execution.coordinator.live.firstWhere((m) => m['type'] == 'run_integration');
      link.emitJson(replay);
      await tester.pump();
      expect(w.integration.length, before);
    });

    testWidgets('at 100 % the cap is raised by a person; the other options are offered', (tester) async {
      final fake = runLink()..execution.wavesCap = 1.0;
      final (session, link) = await startPlan(tester, fake: fake);
      expect(run(session).pause!.reason, 'budget_100');
      expect(key('budget-decision-budget_100'), findsOneWidget);
      expect(key('budget-resume'), findsNothing);
      expect(key('budget-cheap'), findsOneWidget);
      expect(key('budget-stop'), findsOneWidget);
      expect(
        find.descendant(of: key('budget-decision'), matching: find.byType(FilledButton)),
        findsOneWidget,
        reason: 'raising the cap is the one primary action',
      );
      expect(find.text(r'Raise the cap to $2.00 and continue'), findsOneWidget);
      await type(tester, 'budget-cap-field', '0.5');
      expect(find.textContaining('must be above'), findsOneWidget);
      expect(tester.widget<ButtonStyleButton>(key('budget-raise')).onPressed, isNull);
      await type(tester, 'budget-cap-field', '3');
      expect(find.text(r'Raise the cap to $3.00 and continue'), findsOneWidget);
      await tapKey(tester, 'budget-raise');
      await settle(tester, () => run(session).brick('1.1.2.1')?.awaitingGate != null);
      final d = lastSent(link, 'decide_run_budget');
      expect(d['option'], 'raise_cap');
      expect(d['cap_usd'], 3.0);
      expect(d['by'], 'user:local');
      expect(run(session).budget!.capUsd, 3.0);
      expect(run(session).budget!.raised.single.to, 3.0);
      expect(find.textContaining(r'Cap raised from $1.00 to $3.00'), findsOneWidget);
    });

    testWidgets('a person pauses new bricks and resumes them; an integration brick shows as the coordinator\'s', (
      tester,
    ) async {
      final (session, link) = await pumpRun(tester);
      await tapKey(tester, 'whole-plan-preview');
      await runOn(tester);
      await tapKey(tester, 'waves-start');
      await tester.pump();
      await tester.pump();
      await tapKey(tester, 'run-pause');
      await settle(tester, () => session.execution.run?.pause?.reason == 'person');
      expect(lastSent(link, 'run_pause')['by'], 'user:local');
      expect(key('pause-person'), findsOneWidget);
      expect(key('run-pause'), findsNothing);
      expect(find.descendant(of: key('run-resume'), matching: find.text('Resume new bricks')), findsOneWidget);
      await tapKey(tester, 'run-resume');
      await settle(tester, () => session.execution.run!.pause?.reason == 'budget_80');
      expect(lastSent(link, 'run_resume'), isNotNull);
      // The coordinator adds an integration brick for a second conflict.
      link.emitJson({
        'type': 'run_integration',
        'run': run(session).id,
        'live_seq': 100000,
        'brick': '0.1.1.1',
        'step': 'integration_brick',
        'into': run(session).branch,
        'files': ['src/shared.rs'],
        'integration_brick': '0.1.1.1-int',
        'by': 'coordinator',
        'reason': 'It conflicted again: an integration brick resolves src/shared.rs',
      });
      await runOn(tester);
      expect(key('conflict-0.1.1.1-integration_brick'), findsOneWidget);
      expect(
        find.descendant(of: key('conflict-0.1.1.1-integration_brick'), matching: key('decided-by-model')),
        findsOneWidget,
      );
      expect(find.text('0.1.1.1-int'), findsOneWidget);
    });

    testWidgets('the board card shows the waves, the budget and what waits for you', (tester) async {
      final (session, link) = await startPlan(tester);
      session.execution.select('0.1.1.2');
      await tapKey(tester, 'rail-board');
      await runOn(tester);
      expect(key('node-run:summary'), findsOneWidget);
      expect(tester.widget<Text>(key('run-card-waves')).data, 'Wave 3 of 4 · 3 of 6 done');
      expect(key('run-card-budget'), findsOneWidget);
      expect(key('run-card-paused'), findsOneWidget);
      expect(find.text('Paused at 80 % of the cap'), findsOneWidget);
      await tester.tap(key('node-run:summary'));
      await runOn(tester);
      expect(key('waves-panel'), findsOneWidget, reason: 'a waves run opens as a whole');
      expect(session.execution.selected, isNull);
    });
  });

  group('Arabic', () {
    testWidgets('the waves read right to left; codes, branches and the Git graph stay left to right', (tester) async {
      final (session, _) = await startPlan(tester, language: Language.ar);
      expect(find.text('الموجات'), findsOneWidget);
      expect(find.text('إيقاف بدء لبنات جديدة'), findsNothing, reason: 'paused: no pause button');
      expect(find.textContaining('المتابعة حتى سقف'), findsOneWidget);
      expect(find.text('إيقاف التشغيل'), findsOneWidget);
      expect(find.text('قرّره نموذج المنسِّق'), findsWidgets);
      expect(find.text('قاعدة الشيفرة'), findsWidgets);
      final panel = tester.element(key('waves-panel'));
      expect(Directionality.of(panel), TextDirection.rtl);
      expect(Directionality.of(tester.element(key('git-graph'))), TextDirection.ltr);
      final branch = find.descendant(of: key('graph-run-row'), matching: find.byType(MonoText)).first;
      expect(
        Directionality.of(tester.element(find.descendant(of: branch, matching: find.byType(Text)))),
        TextDirection.ltr,
      );
      // Side by side in a parallel wave: the first brick sits at the start, on the right.
      expect(
        tester.getCenter(key('lane-brick-0.1.1.1')).dx,
        greaterThan(tester.getCenter(key('lane-brick-0.1.1.2')).dx),
      );
      expect(session.execution.run!.waved, isTrue);
      expect(tester.takeException(), isNull);
    });

    testWidgets('Arabic in a narrow window: the start panel, the lanes and the budget card fit', (tester) async {
      final (session, link) = await pumpRun(tester, language: Language.ar, size: const Size(1100, 1600));
      await tapKey(tester, 'whole-plan-preview');
      await runOn(tester);
      expect(find.text('تشغيل الخطة كاملة'), findsWidgets);
      expect(find.textContaining('تشغيل 6 لبنات في 4 موجات على nasaq/run-0001'), findsOneWidget);
      await tapKey(tester, 'waves-start');
      await settle(tester, () => session.execution.run?.paused ?? false);
      await tapKey(tester, 'budget-resume');
      await settle(
        tester,
        () => run(session).sendBacks.isNotEmpty && run(session).brick('1.1.2.1')?.awaitingGate != null,
      );
      expect(find.text('استُؤنف بعد إعادة تشغيل'), findsOneWidget);
      expect(find.textContaining('أُعيدت 1.1.1.2 إلى المخطِّط'), findsOneWidget);
      expect(link.sent.map((c) => c.cmd), contains('run_start'));
      expect(tester.takeException(), isNull);
    });
  });
}
