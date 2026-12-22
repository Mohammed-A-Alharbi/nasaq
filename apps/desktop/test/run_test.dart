import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/context.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_link.dart';
import 'plan_test.dart' show key, lastSent, select, tapKey, type;

/// A project with a plan, MIMAR+ and the execution commands; [singleModel]: one model is
/// connected; [done]: bricks finished in earlier runs.
FakeLink runLink({bool singleModel = false, Set<String> done = const {}}) {
  final link = FakeLink();
  link.intake.seed();
  link.plan.seed();
  link.assign.seed();
  link.execution
    ..enabled = true
    ..singleModel = singleModel
    ..done.addAll(done);
  return link;
}

/// Opens the workspace on [fake] (a [runLink] by default), on the Run view.
Future<(WorkspaceSession, FakeLink)> pumpRun(
  WidgetTester tester, {
  Language language = Language.en,
  FakeLink? fake,
  Size size = const Size(2400, 1600),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? runLink();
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
  await tapKey(tester, 'rail-run');
  await runOn(tester);
  return (session, link);
}

/// Lets the fake engine play a brick's steps (each a zero-length pause) and the view rebuild.
Future<void> runOn(WidgetTester tester) async {
  for (var i = 0; i < 30; i++) {
    await tester.pump(const Duration(milliseconds: 20));
  }
}

/// Selects [brick] in a list of the Run view (the ready list, the run, or the queue).
Future<void> pick(WidgetTester tester, String listKey) async {
  await tapKey(tester, listKey);
  await runOn(tester);
}

/// Builds ready brick [brick] from the Run view until it waits, ends or is blocked.
Future<void> build(WidgetTester tester, String brick) async {
  await pick(tester, 'ready-$brick');
  expect(key('start-panel-$brick'), findsOneWidget);
  await tapKey(tester, 'build-start');
  await runOn(tester);
}

void main() {
  group('run view', () {
    testWidgets('a ready brick: what it would do, then its build, checks, review and gate', (tester) async {
      final (session, link) = await pumpRun(tester);
      expect(link.sent.map((c) => c.cmd), containsAll(['get_run', 'list_review_queue']));
      expect(key('no-run'), findsOneWidget);
      expect(key('queue-empty'), findsOneWidget);
      expect(key('ready-0.1.1.1'), findsOneWidget);
      expect(key('ready-1.1.1.3'), findsNothing, reason: 'a superseded brick is not offered');

      await pick(tester, 'ready-0.1.1.1');
      expect(lastSent(link, 'run_start')['dry_run'], isTrue);
      expect(key('models-row'), findsOneWidget);
      expect(find.descendant(of: key('builder-model'), matching: find.text('groq:llama-4-scout')), findsOneWidget);
      expect(
        find.descendant(of: key('reviewer-model'), matching: find.text('anthropic:claude-sonnet-5-5')),
        findsOneWidget,
      );
      expect(find.text('Secret scan'), findsOneWidget);
      expect(find.text('False-fix detection'), findsOneWidget);
      expect(find.text('Build 0.1.1.1 on nasaq/run-0001'), findsOneWidget);

      await tapKey(tester, 'build-start');
      await runOn(tester);
      final start = lastSent(link, 'run_start');
      expect(start['dry_run'], isNull);
      expect(start['by'], 'user:local');
      expect(key('brick-panel-0.1.1.1'), findsOneWidget);
      expect(key('run-header'), findsOneWidget);
      expect(find.text('RUN-0001'), findsWidgets);
      expect(key('run-status-waiting'), findsOneWidget);
      expect(key('track-in_review-current'), findsOneWidget);
      // The live build: the model's text, the tool calls (ended), the commit and the hand-over.
      expect(key('build-steps'), findsOneWidget);
      expect(find.textContaining('fs_write NASAQ.md'), findsOneWidget);
      expect(find.textContaining('Committed'), findsOneWidget);
      expect(find.textContaining('Al-Banna handed it over'), findsOneWidget);
      // Limits used.
      expect(key('budget-turns'), findsOneWidget);
      expect(key('budget-cost'), findsOneWidget);
      expect(key('budget-time'), findsOneWidget);
      // Checks: the self-check, then the clean checkout.
      expect(key('check-self-acceptance:1'), findsOneWidget);
      for (final id in ['project:1', 'touch_set', 'forbidden_paths', 'secret_scan', 'false_fix', 'diff_size']) {
        expect(key('check-1-$id'), findsOneWidget, reason: id);
      }
      // The review, with the reviewer's model next to the builder's.
      expect(key('review-verdict-pass'), findsOneWidget);
      expect(
        find.textContaining('Built by groq:llama-4-scout · reviewed by anthropic:claude-sonnet-5-5'),
        findsOneWidget,
      );
      expect(key('same-model-note'), findsNothing);
      // The evidence.
      expect(key('evidence-panel'), findsOneWidget);
      expect(key('diff-file-NASAQ.md'), findsOneWidget);
      expect(key('evidence-cost'), findsOneWidget);
      // The gate waits for a person: one primary action.
      expect(key('decision-card'), findsOneWidget);
      expect(key('queue-0.1.1.1'), findsOneWidget);
      expect(
        find.descendant(of: key('decision-card'), matching: find.byType(FilledButton)),
        findsOneWidget,
        reason: 'one primary action per region',
      );
      expect(find.text('Approve and merge into nasaq/run-0001'), findsOneWidget);
      expect(find.text('Send back to Al-Banna'), findsOneWidget);

      await tapKey(tester, 'show-patch');
      await runOn(tester);
      expect(lastSent(link, 'get_evidence')['diff'], isTrue);
      expect(key('patch-text'), findsOneWidget);

      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      final decide = lastSent(link, 'decide_brick_gate');
      expect(decide['gate'], 'review');
      expect(decide['decision'], 'approve');
      expect(decide['by'], 'user:local');
      expect(key('track-done-current'), findsOneWidget);
      expect(key('run-status-done'), findsOneWidget);
      expect(key('decision-card'), findsNothing);
      expect(key('queue-empty'), findsOneWidget);
      expect(session.execution.run!.brick('0.1.1.1')!.state, 'done');
    });

    testWidgets('a false fix is caught and sent to rework; a person sends it back with a note', (tester) async {
      final (session, link) = await pumpRun(tester);
      await build(tester, '1.1.1.1');
      // Attempt 1 added #[ignore]: false_fix sent it to rework; attempt 2 passed.
      final b = session.execution.run!.brick('1.1.1.1')!;
      expect(b.attempt, 2);
      expect(b.state, 'in_review');
      expect(b.history.map((h) => h.state), containsAllInOrder(['rework', 'dispatched', 'in_review']));
      final pack = session.execution.evidence['1.1.1.1']!.evidence!;
      expect(pack.attempts.first.reason, contains('false_fix'));
      expect(find.textContaining('Attempt 2 of 3'), findsWidgets);
      expect(key('review-verdict-pass'), findsOneWidget);

      await tapKey(tester, 'gate-send-back');
      await tester.pump();
      expect(find.text('Send 1.1.1.1 back to Al-Banna'), findsOneWidget);
      await type(tester, 'reason-text', 'Add a test for a cap of 0');
      await tapKey(tester, 'reason-confirm');
      await runOn(tester);
      final d = lastSent(link, 'decide_brick_gate');
      expect(d['decision'], 'send_back');
      expect(d['comment'], 'Add a test for a cap of 0');
      final again = session.execution.run!.brick('1.1.1.1')!;
      expect(again.attempt, 3);
      expect(again.state, 'in_review');
      expect(again.gate('review')!.status, 'awaiting');
      // The next attempt read the note.
      expect(find.textContaining('The note says: Add a test for a cap of 0'), findsOneWidget);
    });

    testWidgets('the false-fix check shows its finding while the brick goes to rework', (tester) async {
      final slow = runLink()..execution.stepDelay = const Duration(milliseconds: 10);
      final (session, link) = await pumpRun(tester, fake: slow);
      await pick(tester, 'ready-1.1.1.1');
      await tapKey(tester, 'build-start');
      // Only the first attempt.
      for (var i = 0; i < 400; i++) {
        await tester.pump(const Duration(milliseconds: 2));
        if (session.execution.liveOf('1.1.1.1')?.verdict != null) break;
      }
      final v = session.execution.liveOf('1.1.1.1')!.verdict!;
      expect(v.ok, isFalse);
      expect(v.next, 'rework');
      expect(v.review!.skipped, 'layer 1 failed');
      final ff = session.execution.liveOf('1.1.1.1')!.layer('1').firstWhere((c) => c.id == 'false_fix');
      expect(ff.ok, isFalse);
      expect(ff.findings.single.message, contains('#[ignore]'));
      await tester.pump();
      expect(key('check-1-false_fix'), findsOneWidget);
      expect(find.textContaining('#[ignore] added to caps_stop_at_limit'), findsWidgets);
      expect(find.textContaining("outside the brick's touch set"), findsOneWidget);
      for (var i = 0; i < 100; i++) {
        await tester.pump(const Duration(milliseconds: 20));
      }
    });

    testWidgets('a failed check, then a secret blocks the brick; a new attempt merges it', (tester) async {
      final (session, link) = await pumpRun(tester, fake: runLink(done: {'1.1.1.1', '1.1.1.2'}));
      await build(tester, '1.2.1.1');
      final b = session.execution.run!.brick('1.2.1.1')!;
      expect(b.state, 'blocked');
      expect(b.attempt, 2);
      expect(key('run-status-blocked'), findsOneWidget);
      expect(key('track-blocked-current'), findsOneWidget);
      expect(key('decision-card'), findsOneWidget);
      expect(tester.widget<Text>(key('decision-reason')).data, startsWith('secret_scan: '));
      expect(find.textContaining('src/warn/email.rs:12'), findsOneWidget);
      final pack = session.execution.evidence['1.2.1.1']!.evidence!;
      expect(pack.outcome, 'blocked');
      expect(pack.attempts.first.reason, contains('acceptance:1'));
      expect(find.text('Start attempt 3'), findsOneWidget);

      await tapKey(tester, 'brick-retry');
      await runOn(tester);
      expect(lastSent(link, 'retry_brick')['brick'], '1.2.1.1');
      final after = session.execution.run!.brick('1.2.1.1')!;
      // No gate on a low-risk brick reviewed by another model: merged at once.
      expect(after.state, 'done');
      expect(after.merge, isNotNull);
      expect(key('run-status-done'), findsOneWidget);
    });

    testWidgets('one model connected: the review runs on it and the gate is raised to a person', (tester) async {
      final (session, link) = await pumpRun(tester, fake: runLink(singleModel: true, done: {'1.1.1.1', '1.1.1.2'}));
      await build(tester, '1.2.1.1');
      await tapKey(tester, 'brick-retry');
      await runOn(tester);
      final b = session.execution.run!.brick('1.2.1.1')!;
      expect(b.verifier.sameModel, isTrue);
      expect(b.state, 'in_review');
      final g = b.awaitingGate!;
      expect(g.source, 'same_model');
      expect(g.raisedForSameModel, isTrue);
      expect(key('same-model-note'), findsWidgets);
      expect(key('brick-gate-review-awaiting'), findsWidgets);
      expect(find.textContaining('raised: one model'), findsWidgets);
      expect(
        find.descendant(of: key('reviewer-model'), matching: find.text('anthropic:claude-sonnet-5-5')),
        findsOneWidget,
      );
      expect(find.text('Approve and merge into nasaq/run-0001'), findsOneWidget);
      expect(session.execution.queue!.single.sameModel, isTrue);
    });

    testWidgets('approve before the build, then answer the builder at autonomy 2', (tester) async {
      final (session, link) = await pumpRun(tester, fake: runLink(done: {'1.1.1.1'}));
      await build(tester, '1.1.2.1');
      expect(session.execution.run!.brick('1.1.2.1')!.state, 'ready');
      expect(key('brick-gate-approve_before-awaiting'), findsWidgets);
      expect(find.text('Approve and start the build'), findsOneWidget);
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      expect(lastSent(link, 'decide_brick_gate')['gate'], 'approve_before');
      expect(session.execution.run!.brick('1.1.2.1')!.state, 'building');
      expect(key('approval-a1'), findsOneWidget);
      expect(find.text('cargo add governor'), findsWidgets);
      await tapKey(tester, 'allow-once');
      await runOn(tester);
      final ans = lastSent(link, 'approve_build_step');
      expect(ans['id'], 'a1');
      expect(ans['decision'], 'once');
      expect(ans['run'], 'RUN-0001');
      expect(key('approval-a1'), findsNothing);
      expect(session.execution.run!.brick('1.1.2.1')!.state, 'in_review');
    });

    testWidgets('a brick that depends on an unfinished one says why it can\'t start', (tester) async {
      final (_, link) = await pumpRun(tester);
      await pick(tester, 'ready-1.1.1.2');
      expect(key('preflight-problem'), findsOneWidget);
      expect(find.textContaining('depends on 1.1.1.1'), findsOneWidget);
      expect(tester.widget<ButtonStyleButton>(key('build-start')).onPressed, isNull);
      expect(link.sent.where((c) => c.cmd == 'run_start' && c.fields['dry_run'] != true), isEmpty);
    });

    testWidgets('a gate already decided is read again and says so', (tester) async {
      final (session, link) = await pumpRun(tester);
      await build(tester, '0.1.1.1');
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      final reads = link.sent.where((c) => c.cmd == 'get_run').length;
      // A second decision on the same gate (as from a window that hadn't heard yet).
      final late = session.execution.decide('0.1.1.1', 'review', 'approve');
      await runOn(tester);
      await late;
      expect(lastSent(link, 'decide_brick_gate')['decision'], 'approve');
      expect(session.execution.results['0.1.1.1']?.conflict, isTrue);
      expect(link.sent.where((c) => c.cmd == 'get_run').length, greaterThan(reads));
      expect(session.execution.run!.brick('0.1.1.1')!.state, 'done');
    });

    testWidgets('an engine without execution says so', (tester) async {
      final link = FakeLink()
        ..intake.seed()
        ..plan.seed();
      await pumpRun(tester, fake: link);
      expect(find.textContaining("can't build bricks yet"), findsOneWidget);
    });
  });

  group('board and other views', () {
    testWidgets('the board shows the run with its brick card and gate badge; a click opens the brick', (tester) async {
      final (session, link) = await pumpRun(tester);
      await build(tester, '0.1.1.1');
      session.execution.select(null);
      await tapKey(tester, 'rail-board');
      await runOn(tester);
      expect(key('node-run:summary'), findsOneWidget);
      expect(key('run-card-0.1.1.1'), findsOneWidget);
      expect(key('run-card-gate-0.1.1.1'), findsOneWidget);
      await tester.tap(key('run-card-0.1.1.1'));
      await runOn(tester);
      expect(key('run-view'), findsOneWidget);
      expect(session.execution.selected, '0.1.1.1');
      expect(key('brick-panel-0.1.1.1'), findsOneWidget);
    });

    testWidgets('a gate that opens on another tab raises a toast that opens the brick', (tester) async {
      await pumpRun(tester);
      await pick(tester, 'ready-0.1.1.1');
      await tapKey(tester, 'build-start');
      await tapKey(tester, 'rail-board');
      await runOn(tester);
      expect(find.text('Brick 0.1.1.1 waits for your review'), findsOneWidget);
      await tester.tap(find.text('Review the brick'));
      await runOn(tester);
      expect(key('run-view'), findsOneWidget);
      expect(key('decision-card'), findsOneWidget);
    });

    testWidgets('the plan offers to build a ready brick in the Run view', (tester) async {
      final (session, link) = await pumpRun(tester);
      await tapKey(tester, 'rail-plan');
      await runOn(tester);
      await select(tester, '0.1.1.1');
      expect(find.text('Build this brick'), findsOneWidget);
      await tapKey(tester, 'open-in-run');
      await runOn(tester);
      expect(key('run-view'), findsOneWidget);
      expect(session.execution.selected, '0.1.1.1');
    });
  });

  group('Arabic', () {
    testWidgets('the Run view and review card read right to left; codes and branches stay left to right', (
      tester,
    ) async {
      await pumpRun(tester, language: Language.ar);
      expect(find.text('التنفيذ'), findsWidgets);
      expect(find.text('جاهزة للبناء'), findsOneWidget);
      await build(tester, '0.1.1.1');
      expect(find.text('اعتماد ودمج في nasaq/run-0001'), findsOneWidget);
      expect(find.text('إعادة إلى البنّاء'), findsOneWidget);
      expect(find.text('الفحوص'), findsOneWidget);
      expect(find.text('كشف الإصلاح الزائف'), findsOneWidget);
      expect(find.text('الأدلة'), findsOneWidget);
      final view = tester.element(key('run-view'));
      expect(Directionality.of(view), TextDirection.rtl);
      final branch = find.descendant(of: key('run-header'), matching: find.byType(MonoText)).first;
      expect(
        Directionality.of(tester.element(find.descendant(of: branch, matching: find.byType(Text)))),
        TextDirection.ltr,
      );
      final path = find.descendant(of: key('diff-file-NASAQ.md'), matching: find.byType(Text)).first;
      expect(Directionality.of(tester.element(path)), TextDirection.ltr);
      // The list sits at the start: on the right in Arabic.
      expect(tester.getCenter(key('review-queue')).dx, greaterThan(tester.getCenter(key('brick-panel-0.1.1.1')).dx));
      expect(tester.takeException(), isNull);
    });

    testWidgets('Arabic in a narrow window: the list goes above the brick, no overflow', (tester) async {
      await pumpRun(
        tester,
        language: Language.ar,
        size: const Size(1100, 1400),
        fake: runLink(done: {'1.1.1.1', '1.1.1.2'}),
      );
      await build(tester, '1.2.1.1');
      expect(find.text('بدء المحاولة 3'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  });
}
