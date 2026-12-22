import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/execution_model.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_link.dart';
import 'plan_test.dart' show key, lastSent, tapKey, type;
import 'run_test.dart' show build, runLink, runOn;

// M10 in the Run view: the `approve_after` gate with review minutes, the review queue with today's
// capacity, the run report and its metrics, and G4 Delivery, in both languages and both themes.

/// A project whose brick 0.1.1.1 also waits at `approve_after` after its merge.
FakeLink deliveryLink({bool github = true, String? conflict, bool approveAfter = true, Set<String> done = const {}}) {
  final link = runLink(done: done);
  if (approveAfter) link.execution.approveAfter.add('0.1.1.1');
  link.execution
    ..github = github
    ..deliveryConflict = conflict;
  return link;
}

/// Opens the workspace on [fake] in [language] and [theme], on the Run view.
Future<(WorkspaceSession, FakeLink)> pumpDelivery(
  WidgetTester tester, {
  FakeLink? fake,
  Language language = Language.en,
  ThemeChoice theme = ThemeChoice.night,
}) async {
  tester.view.physicalSize = const Size(2400, 1800);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? deliveryLink();
  final session = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  final settings = AppSettings(language: language)..theme = theme;
  await tester.pumpWidget(
    NasaqApp(
      settings: settings,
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

/// Builds 0.1.1.1, approves its review with [minutes], then approves its outcome after the merge:
/// the run ends done and G4 opens.
Future<void> buildAndApprove(WidgetTester tester, WorkspaceSession session, {String minutes = '7'}) async {
  await build(tester, '0.1.1.1');
  expect(session.execution.run!.brick('0.1.1.1')!.awaitingGate!.gate, 'review');
  if (minutes.isNotEmpty) await type(tester, 'review-minutes', minutes);
  await tapKey(tester, 'gate-approve');
  await runOn(tester);
  expect(session.execution.run!.brick('0.1.1.1')!.awaitingGate!.gate, 'approve_after');
  await tapKey(tester, 'gate-approve');
  await runOn(tester);
}

/// All the text under the widget with key [k], itself included.
String textOf(WidgetTester tester, String k) => [
  for (final e in find.descendant(of: key(k), matching: find.byType(RichText), matchRoot: true).evaluate())
    (e.widget as RichText).text.toPlainText(),
].join(' ');

/// The direction the first text under the widget with key [k] is laid out in.
TextDirection directionIn(WidgetTester tester, String k) => Directionality.of(
  tester.element(
    find.descendant(of: key(k), matching: find.byWidgetPredicate((w) => w is RichText || w is EditableText)).first,
  ),
);

void main() {
  group('approve_after', () {
    testWidgets('a merged brick waits for its outcome to be approved; minutes go with each decision', (tester) async {
      final (session, link) = await pumpDelivery(tester);
      await build(tester, '0.1.1.1');
      // At the review: the minutes field, and a number out of range keeps the decision back.
      expect(key('review-minutes'), findsOneWidget);
      await type(tester, 'review-minutes', '900');
      expect(find.text('Between 1 and 600 minutes'), findsOneWidget);
      expect(tester.widget<FilledButton>(key('gate-approve')).onPressed, isNull);
      await type(tester, 'review-minutes', '7');
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      final review = lastSent(link, 'decide_brick_gate');
      expect(review['gate'], 'review');
      expect(review['minutes'], 7);
      expect(review['by'], 'user:local');
      // Merged into the run branch, and waiting at approve_after.
      final b = session.execution.run!.brick('0.1.1.1')!;
      expect(b.state, 'in_review');
      expect(b.merge, isNotNull);
      expect(key('brick-gate-approve_after-awaiting'), findsWidgets);
      expect(find.text('Approve the outcome'), findsWidgets);
      expect(key('approve-after-lead'), findsOneWidget);
      expect(textOf(tester, 'approve-after-lead'), contains('nasaq/run-0001'));
      expect(key('gate-skip'), findsNothing, reason: 'the change is in the run branch: it can\'t be cancelled');
      expect(find.text('Send back for a follow-up'), findsOneWidget);
      expect(
        find.descendant(of: key('decision-card'), matching: find.byType(FilledButton)),
        findsOneWidget,
        reason: 'one primary action',
      );
      // The review's decision is in the brick's history with its minutes.
      expect(key('gate-history-review-0'), findsOneWidget);
      expect(textOf(tester, 'gate-history-review-0'), contains('7 min (as you said)'));
      expect(session.execution.gateReviewOf('0.1.1.1', 'review')!.source, 'reported');
      // Approving the outcome ends the brick: the run is done and G4 opens.
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      final after = lastSent(link, 'decide_brick_gate');
      expect(after['gate'], 'approve_after');
      expect(after['decision'], 'approve');
      expect(after.containsKey('minutes'), isFalse, reason: 'empty: the engine measures it');
      expect(session.execution.run!.status, 'done');
      expect(session.execution.delivery!.status, 'awaiting');
      expect(session.execution.queue, isEmpty);
      expect(find.text('RUN-0001 is done and waits for you to deliver it'), findsOneWidget, reason: 'the G4 alert');
      expect(tester.takeException(), isNull);
    });

    testWidgets('sending it back after the merge starts a follow-up that waits again', (tester) async {
      final (session, link) = await pumpDelivery(tester);
      await build(tester, '0.1.1.1');
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      await tapKey(tester, 'gate-send-back');
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField).last, 'Mention the rate limits too');
      await tester.pump();
      await tester.tap(find.text('Send back for a follow-up').last);
      await runOn(tester);
      final sent = lastSent(link, 'decide_brick_gate');
      expect(sent['gate'], 'approve_after');
      expect(sent['decision'], 'send_back');
      expect(sent['comment'], 'Mention the rate limits too');
      final b = session.execution.run!.brick('0.1.1.1')!;
      expect(b.attempt, 2);
      expect(b.state, 'in_review');
      expect(b.awaitingGate!.gate, 'review', reason: 'the follow-up is reviewed again, then merged and approved');
      expect(b.gate('approve_after')!.status, 'sent_back');
      expect(tester.takeException(), isNull);
    });
  });

  group('review queue', () {
    testWidgets('capacity, the diff, the evidence and the verdict; a decision from the queue', (tester) async {
      final (session, link) = await pumpDelivery(tester);
      await build(tester, '0.1.1.1');
      expect(key('side-capacity'), findsOneWidget);
      expect(textOf(tester, 'side-capacity'), contains('0 of 90 min'));
      await tapKey(tester, 'queue-0.1.1.1');
      await runOn(tester);
      expect(key('review-queue-panel'), findsOneWidget);
      expect(lastSent(link, 'get_review')['brick'], '0.1.1.1');
      expect(lastSent(link, 'list_reviews')['day'], utcDay());
      // Today's capacity, the queue, and the review opened.
      expect(key('capacity-bar'), findsOneWidget);
      expect(textOf(tester, 'capacity-used'), contains('0 of 90 min'));
      expect(key('review-opened'), findsOneWidget);
      expect(key('review-verdict'), findsOneWidget);
      expect(find.text('Passed the review'), findsWidgets);
      expect(key('review-evidence'), findsOneWidget);
      expect(key('patch-text'), findsOneWidget, reason: 'the diff is open');
      expect(key('review-checks'), findsOneWidget);
      expect(key('reviews-today-empty'), findsOneWidget);
      // Approve from the queue, with the minutes.
      await type(tester, 'review-minutes', '12');
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      final sent = lastSent(link, 'decide_brick_gate');
      expect(sent['gate'], 'review');
      expect(sent['minutes'], 12);
      expect(sent['run'], 'RUN-0001');
      // The decision is today's; the brick waits at approve_after now, and the capacity counts it.
      await tapKey(tester, 'open-review-queue');
      await runOn(tester);
      expect(key('review-record-0'), findsOneWidget);
      expect(session.execution.reviewsToday!.first.minutes, 12);
      expect(session.execution.capacity!.reviewedTodayMin, 12);
      expect(session.execution.queue!.single.gate, 'approve_after');
      expect(session.execution.queue!.single.merge, isNotNull);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a review that doesn\'t fit today is marked, and over capacity is said', (tester) async {
      final link = deliveryLink();
      link.execution.minutesPerDay = 5;
      final (session, _) = await pumpDelivery(tester, fake: link);
      await build(tester, '0.1.1.1');
      expect(session.execution.capacity!.over, isTrue);
      expect(key('queue-over-0.1.1.1'), findsOneWidget);
      await tapKey(tester, 'open-review-queue');
      await runOn(tester);
      expect(key('capacity-over'), findsOneWidget);
      expect(find.text('Select a brick to open its review.'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('no review time today when the allowance is 0', (tester) async {
      final link = deliveryLink();
      link.execution.minutesPerDay = 0;
      final (session, _) = await pumpDelivery(tester, fake: link);
      await build(tester, '0.1.1.1');
      expect(session.execution.capacity!.none, isTrue);
      expect(session.execution.queue!.single.fitsToday, isFalse);
      await tapKey(tester, 'open-review-queue');
      await runOn(tester);
      expect(textOf(tester, 'capacity-used'), 'No review time today (minutes_per_day = 0)');
      expect(key('queue-over-0.1.1.1'), findsWidgets);
      expect(tester.takeException(), isNull);
    });
  });

  group('G4 Delivery and the run report', () {
    testWidgets('the report, then a pull request with its steps and link', (tester) async {
      final (session, link) = await pumpDelivery(tester);
      await buildAndApprove(tester, session);
      await tapKey(tester, 'run-report-row');
      await runOn(tester);
      expect(key('run-report-panel'), findsOneWidget);
      expect(key('delivery-card'), findsOneWidget);
      expect(find.descendant(of: key('delivery-card'), matching: key('delivery-status-awaiting')), findsOneWidget);
      expect(find.text('nasaq/run-0001 → main'), findsOneWidget);
      expect(key('delivery-option-pr'), findsOneWidget);
      expect(key('delivery-option-merge'), findsOneWidget);
      expect(find.text('Recommended'), findsOneWidget);
      expect(
        find.descendant(of: key('delivery-card'), matching: find.byType(FilledButton)),
        findsOneWidget,
        reason: 'one primary action: the recommended option',
      );
      expect(find.text('Open a pull request into main'), findsOneWidget);
      expect(find.text('Merge into main here'), findsOneWidget);
      // The metrics: for the run and per brick.
      expect(key('run-metrics-view'), findsOneWidget);
      for (final m in ['fpy', 'cost', 'review', 'attempts', 'escape', 'touch-set', 'time']) {
        expect(key('metric-$m'), findsOneWidget, reason: m);
      }
      expect(key('metrics-row-0.1.1.1'), findsOneWidget);
      expect(key('first-pass-0.1.1.1'), findsOneWidget);
      expect(find.descendant(of: key('metric-fpy'), matching: find.text('100 %')), findsOneWidget);
      final minutes = link.execution.delivery.reviews.fold<int>(0, (a, r) => a + (r['minutes'] as int));
      expect(minutes, greaterThanOrEqualTo(7), reason: 'the review as said, and the outcome measured or estimated');
      expect(find.descendant(of: key('metric-review'), matching: find.text('$minutes min')), findsOneWidget);
      await tapKey(tester, 'toggle-report-md');
      expect(key('report-markdown'), findsOneWidget);
      // Open a pull request, as a draft with a title.
      await type(tester, 'pr-title', 'Spend caps');
      await tapKey(tester, 'pr-draft');
      await tapKey(tester, 'deliver-pr');
      await runOn(tester);
      final sent = lastSent(link, 'decide_delivery');
      expect(sent['decision'], 'pr');
      expect(sent['title'], 'Spend caps');
      expect(sent['draft'], isTrue);
      expect(sent['by'], 'user:local');
      expect(sent['run'], 'RUN-0001');
      final d = session.execution.delivery!;
      expect(d.delivered, isTrue);
      for (final st in ['sync', 'checks', 'records', 'push', 'pr', 'prune']) {
        expect(key('delivery-step-$st-ok'), findsOneWidget, reason: st);
      }
      expect(key('delivered-pr'), findsOneWidget);
      expect(find.text('Draft pull request #12 opened'), findsOneWidget);
      expect(find.text('https://github.com/org/shop/pull/12'), findsWidgets);
      expect(key('open-pr'), findsOneWidget);
      expect(key('delivery-pruned'), findsOneWidget);
      expect(key('deliver-pr'), findsNothing, reason: 'delivered: nothing more to decide');
      expect(session.execution.report!.markdown, contains('Delivered by pr'));
      expect(tester.takeException(), isNull);
    });

    testWidgets('without GitHub only a local merge is offered; it ends with the merge commit', (tester) async {
      final (session, link) = await pumpDelivery(tester, fake: deliveryLink(github: false));
      await buildAndApprove(tester, session);
      await tapKey(tester, 'run-report-row');
      await runOn(tester);
      expect(key('delivery-unavailable-pr'), findsOneWidget);
      expect(find.text('gh is not signed in (gh auth status exits 1)'), findsOneWidget);
      expect(key('deliver-pr'), findsNothing);
      expect(key('pr-title'), findsNothing);
      expect(find.text('gh is not signed in'), findsOneWidget);
      await tapKey(tester, 'deliver-merge');
      await runOn(tester);
      expect(lastSent(link, 'decide_delivery')['decision'], 'merge');
      expect(key('delivery-step-merge-ok'), findsOneWidget);
      expect(key('delivery-step-push-ok'), findsNothing);
      expect(key('delivered-merge'), findsOneWidget);
      expect(find.text('Merged into main'), findsOneWidget);
      expect(key('merge-sha'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a conflict with the target says which files, then delivers on the next decision', (tester) async {
      final (session, link) = await pumpDelivery(tester, fake: deliveryLink(conflict: 'src/shared.rs'));
      await buildAndApprove(tester, session);
      await tapKey(tester, 'run-report-row');
      await runOn(tester);
      await tapKey(tester, 'deliver-merge');
      await runOn(tester);
      expect(session.execution.delivery!.status, 'conflict');
      expect(find.descendant(of: key('delivery-card'), matching: key('delivery-status-conflict')), findsOneWidget);
      expect(key('delivery-conflict'), findsOneWidget);
      expect(key('delivery-conflict-src/shared.rs'), findsOneWidget);
      expect(key('delivery-step-sync-failed'), findsOneWidget);
      expect(key('decide-again'), findsOneWidget);
      expect(key('deliver-pr'), findsOneWidget, reason: 'decide again');
      // The new decision brings its own note; delivery starts over from sync.
      await type(tester, 'delivery-comment', 'Resolved src/shared.rs on the run branch');
      await tapKey(tester, 'deliver-pr');
      await runOn(tester);
      expect(lastSent(link, 'decide_delivery')['comment'], 'Resolved src/shared.rs on the run branch');
      final d = session.execution.delivery!;
      expect(d.delivered, isTrue);
      expect(d.steps.where((s) => s.step == 'sync').single.ok, isTrue, reason: 'the steps are replaced');
      expect(key('delivery-step-sync-ok'), findsOneWidget);
      expect(textOf(tester, 'delivery-comment-text'), 'Resolved src/shared.rs on the run branch');
      expect(session.execution.deliveryStep, isNull);
      expect(link.sent.where((c) => c.cmd == 'decide_delivery').length, 2);
      expect(tester.takeException(), isNull);
    });

    testWidgets('the step that has begun shows as running; auto-delivery says it decided', (tester) async {
      final (session, link) = await pumpDelivery(tester);
      await buildAndApprove(tester, session);
      await tapKey(tester, 'run-report-row');
      await runOn(tester);
      final d = link.execution.runs.first['delivery'] as Map<String, dynamic>;
      Map<String, dynamic> pushed(String change, Map<String, dynamic> delivery, [Map<String, dynamic>? step]) => {
        'type': 'delivery',
        'run': 'RUN-0001',
        'change': change,
        'step': ?step,
        'delivery': delivery,
      };
      final going = {
        ...d,
        'status': 'delivering',
        'method': 'merge',
        'by': 'policy:auto-delivery',
        'automatic': true,
        'steps': [
          {'step': 'sync', 'ok': true, 'note': "main hasn't moved", 'unix': 1766300600},
        ],
      };
      link.emitJson(pushed('step_started', going, {'step': 'checks', 'ok': true, 'note': '', 'unix': 1766300601}));
      await tester.pump();
      expect(session.execution.deliveryStep, 'checks');
      expect(key('delivery-step-sync-ok'), findsOneWidget);
      expect(key('delivery-step-checks-running'), findsOneWidget);
      expect(key('delivery-step-records-todo'), findsOneWidget, reason: 'not started: not guessed');
      expect(key('delivery-automatic'), findsOneWidget);
      expect(key('delivery-decided-by'), findsNothing);
      link.emitJson(
        pushed('step', going, {'step': 'checks', 'ok': true, 'note': '1 project check passed', 'unix': 1766300604}),
      );
      await tester.pump();
      expect(session.execution.deliveryStep, isNull);
      expect(key('delivery-step-checks-running'), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('hold, and a refusal shows on the card', (tester) async {
      final (session, link) = await pumpDelivery(tester);
      await buildAndApprove(tester, session);
      await tapKey(tester, 'run-report-row');
      await runOn(tester);
      await tapKey(tester, 'deliver-hold');
      await runOn(tester);
      expect(lastSent(link, 'decide_delivery')['decision'], 'hold');
      expect(find.descendant(of: key('delivery-card'), matching: key('delivery-status-held')), findsOneWidget);
      expect(key('deliver-hold'), findsNothing);
      expect(find.text('You held it. Decide when you are ready.'), findsOneWidget);
      // The engine moved on elsewhere: a conflict is shown and the delivery read again.
      link.execution.runs.first['delivery']['status'] = 'delivered';
      await tapKey(tester, 'deliver-merge');
      await runOn(tester);
      expect(key('delivery-error-conflict'), findsOneWidget);
      expect(session.execution.delivery!.status, 'delivered');
      expect(tester.takeException(), isNull);
    });

    testWidgets('a blocked run has no delivery, and says so', (tester) async {
      final (session, _) = await pumpDelivery(
        tester,
        fake: deliveryLink(approveAfter: false, done: {'1.1.1.1', '1.1.1.2'}),
      );
      await build(tester, '1.2.1.1');
      expect(session.execution.run!.status, 'blocked');
      session.execution.select(null);
      await runOn(tester);
      expect(key('run-report-panel'), findsOneWidget);
      expect(key('delivery-none'), findsOneWidget);
      expect(find.textContaining('has no delivery'), findsOneWidget);
      expect(session.execution.report!.metrics!.status, 'blocked');
      expect(key('metric-touch-set'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  });

  group('both languages and both themes', () {
    for (final language in Language.values) {
      for (final theme in [ThemeChoice.night, ThemeChoice.day]) {
        testWidgets('the delivery card, the report and the review queue: ${language.name}, ${theme.name}', (
          tester,
        ) async {
          final (session, _) = await pumpDelivery(tester, language: language, theme: theme);
          final ar = language == Language.ar;
          await build(tester, '0.1.1.1');
          await tapKey(tester, 'queue-0.1.1.1');
          await runOn(tester);
          expect(key('review-queue-panel'), findsOneWidget);
          expect(find.text(ar ? 'قائمة المراجعة' : 'Review queue'), findsOneWidget);
          expect(find.text(ar ? '0 من 90 د استُخدمت اليوم' : '0 of 90 min used today'), findsOneWidget);
          final ctx = tester.element(key('review-queue-panel'));
          expect(Directionality.of(ctx), ar ? TextDirection.rtl : TextDirection.ltr);
          expect(Theme.of(ctx).brightness, theme == ThemeChoice.day ? Brightness.light : Brightness.dark);
          // Diffs and codes stay left to right inside Arabic.
          expect(directionIn(tester, 'patch-text'), TextDirection.ltr);
          await tapKey(tester, 'gate-approve');
          await runOn(tester);
          session.execution.select('0.1.1.1');
          await runOn(tester);
          expect(find.text(ar ? 'اعتماد النتيجة' : 'Approve the outcome'), findsWidgets);
          await tapKey(tester, 'gate-approve');
          await runOn(tester);
          await tapKey(tester, 'run-report-row');
          await runOn(tester);
          expect(key('delivery-card'), findsOneWidget);
          expect(find.text(ar ? 'تسليم RUN-0001' : 'Deliver RUN-0001'), findsOneWidget);
          expect(find.text(ar ? 'فتح طلب دمج إلى main' : 'Open a pull request into main'), findsOneWidget);
          expect(find.text(ar ? 'النجاح من أول مرة' : 'First-pass yield'), findsWidgets);
          expect(
            directionIn(tester, 'delivery-branches'),
            TextDirection.ltr,
            reason: 'branches are Mono, left to right',
          );
          await tapKey(tester, 'deliver-pr');
          await runOn(tester);
          expect(find.text(ar ? 'فُتح طلب الدمج #12' : 'Pull request #12 opened'), findsOneWidget);
          expect(tester.takeException(), isNull);
        });
      }
    }
  });

  group('the model', () {
    test('utcDay is the UTC date', () {
      expect(utcDay(DateTime.utc(2026, 12, 22, 23, 59)), '2026-12-22');
      expect(utcDay(DateTime.utc(2027, 1, 3)), '2027-01-03');
    });

    test('a delivery message updates the run on screen and alerts when G4 opens', () {
      final opened = <String>[];
      final m = ExecutionModel((c, t) async => const OkMessage(null), onDelivery: (run, _) => opened.add(run));
      m.apply(RunMessage(run: ExecutionRun.fromJson(const {'id': 'RUN-0001', 'status': 'done'})));
      m.apply(
        EngineMessage.parseLine(
          '{"type":"delivery","run":"RUN-0001","change":"opened","delivery":{"status":"awaiting"}}',
        ),
      );
      expect(m.delivery!.status, 'awaiting');
      expect(m.run!.delivery!.status, 'awaiting');
      expect(opened, ['RUN-0001']);
      m.apply(
        EngineMessage.parseLine('{"type":"delivery","run":"RUN-0009","change":"held","delivery":{"status":"held"}}'),
      );
      expect(m.deliveries['RUN-0009']!.status, 'held');
      expect(m.delivery!.status, 'awaiting', reason: 'another run');
      expect(opened, ['RUN-0001'], reason: 'a held G4 is not new');
    });
  });
}
