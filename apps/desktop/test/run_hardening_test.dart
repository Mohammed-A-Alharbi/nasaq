import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/execution_model.dart';
import 'package:nasaq_desktop/state/notifications_model.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/notifications_view.dart';
import 'package:nasaq_desktop/ui/workspace/run_hardening.dart';
import 'package:nasaq_desktop/ui/workspace/run_reviews.dart' show ReviewCapacityBar;
import 'package:nasaq_desktop/ui/workspace/run_widgets.dart';

import 'fake_link.dart';
import 'plan_test.dart' show key, lastSent, tapKey, type;
import 'run_delivery_test.dart' show buildAndApprove, deliveryLink, directionIn, pumpDelivery, textOf;
import 'run_test.dart' show build, runOn;
import 'run_waves_test.dart' show run, settle;
import 'session_test.dart' show pumpEvents, started;
import 'settings_test.dart' show openSettings, reveal, setting;

// M11 in the desktop app: the tier a brick's attempt runs in with its egress and the note when it
// falls back to the host, the guard's and compaction's steps and the evidence's guard section, the
// run's costs, a waves run waiting for the next UTC day, the notices with the bell, and the notify
// setting, in both languages and both themes.

/// A project whose bricks run in [tier] (`host`, `container`, `fallback`), with G4 Delivery.
FakeLink hardeningLink({String tier = 'container', bool reviewDay = false, Set<String> done = const {}}) {
  final link = deliveryLink(done: done);
  link.execution
    ..tier = tier
    ..reviewDay = reviewDay;
  return link;
}

/// Wraps [child] in the app's themes and strings.
Widget themed(Widget child, {Language language = Language.en, ThemeChoice theme = ThemeChoice.night}) => NasaqApp(
  settings: AppSettings(language: language)..theme = theme,
  home: Scaffold(body: SingleChildScrollView(child: child)),
);

void main() {
  group('the container tier', () {
    testWidgets('a brick in the container: its runtime, image, network and secrets', (tester) async {
      final (session, link) = await pumpDelivery(tester, fake: hardeningLink(done: {'1.1.1.1'}));
      await build(tester, '1.1.2.1');
      // 1.1.2.1 waits at approve_before: nothing runs yet, so no tier.
      expect(textOf(tester, 'isolation-card'), contains('Shows once an attempt starts.'));
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      final b = session.execution.run!.brick('1.1.2.1')!;
      expect(b.isolation!.container, isTrue);
      expect(key('isolation-view'), findsOneWidget);
      expect(find.text("In the project's container"), findsOneWidget);
      expect(key('tier-chip-container'), findsWidgets);
      expect(find.text('mcr.microsoft.com/devcontainers/rust:1'), findsOneWidget);
      expect(find.text('/workspace'), findsOneWidget);
      expect(textOf(tester, 'isolation-egress'), 'Off: no network · asked for: Only the listed hosts');
      expect(textOf(tester, 'isolation-egress-reason'), contains("docker can't filter by host name"));
      expect(find.text('crates.io'), findsOneWidget);
      expect(textOf(tester, 'isolation-secrets'), 'SUPABASE_KEY SUPABASE_URL');
      expect(key('isolation-fallback'), findsNothing);
      // The builder asks before its command: the notice is in the list and on a toast.
      expect(session.notifications.items.map((n) => n.kind), contains('approval'));
      expect(link.execution.last.isEmpty, isFalse);
      expect(tester.takeException(), isNull);
    });

    testWidgets('no container runtime: the attempt runs on the host, and says what that means', (tester) async {
      final (session, _) = await pumpDelivery(tester, fake: hardeningLink(tier: 'fallback'));
      await build(tester, '0.1.1.1');
      final iso = session.execution.run!.brick('0.1.1.1')!.isolation!;
      expect(iso.fellBack, isTrue);
      expect(key('isolation-fallback'), findsOneWidget);
      expect(find.text('This attempt runs on your computer, not in the container'), findsOneWidget);
      expect(textOf(tester, 'isolation-fallback'), contains('(A40)'));
      expect(textOf(tester, 'isolation-fallback-why'), 'Why: no container runtime answers (docker, podman)');
      expect(key('tier-chip-fallback'), findsWidgets, reason: 'on the brick and in the run list');
      expect(find.text('The project asks for: Container'), findsOneWidget);
      expect(textOf(tester, 'isolation-egress'), 'Open · asked for: Only the listed hosts');
      expect(tester.takeException(), isNull);
    });
  });

  group('the guard, compaction and costs', () {
    testWidgets("a rework's compaction live, the guard's denial in the evidence, and the run's costs", (tester) async {
      final (session, _) = await pumpDelivery(tester, fake: hardeningLink(tier: 'host'));
      await build(tester, '1.1.1.1');
      final b = session.execution.run!.brick('1.1.1.1')!;
      expect(b.attempt, 2);
      expect(key('compacted-step'), findsOneWidget);
      expect(find.text('Older tool output was cut to stay within the context'), findsOneWidget);
      expect(find.textContaining('about 81000 → 40000 tokens'), findsOneWidget);
      // The evidence keeps what the guard did in every attempt of the run.
      final ev = session.execution.evidence['1.1.1.1']!.evidence!;
      expect(ev.guard.single.kind, 'denied');
      expect(ev.isolation!.tier, 'host');
      expect(ev.cost.cache, isNotNull);
      await tester.ensureVisible(key('guard-records'));
      expect(find.text('What the guard did'), findsOneWidget);
      expect(textOf(tester, 'guard-record-0'), contains('Denied by a rule'));
      expect(find.text('shell_run rm -rf ../shared'), findsOneWidget);
      expect(textOf(tester, 'evidence-cache'), 'Cache: 80 % of input');
      expect(key('evidence-isolation'), findsOneWidget);
      // The run's costs: in a single run, a line in the header (nothing is done yet).
      expect(session.execution.run!.costs!.doneBricks, 0);
      expect(textOf(tester, 'run-costs-line'), 'cache 80 %');
      expect(tester.takeException(), isNull);
    });

    testWidgets('the report shows the costs once a brick is done', (tester) async {
      final (session, _) = await pumpDelivery(tester, fake: hardeningLink(tier: 'host'));
      await build(tester, '0.1.1.1');
      await type(tester, 'review-minutes', '7');
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      await tapKey(tester, 'gate-approve');
      await runOn(tester);
      expect(session.execution.run!.status, 'done');
      final c = session.execution.run!.costs!;
      expect(c.doneBricks, 1);
      expect(c.perDoneBrickUsd, isNotNull);
      await tapKey(tester, 'run-report-row');
      await runOn(tester);
      expect(key('report-costs'), findsOneWidget);
      expect(textOf(tester, 'cost-per-done'), contains('1 done, failed attempts included'));
      expect(textOf(tester, 'cost-cache'), contains('80 %'));
      expect(textOf(tester, 'run-costs-line'), contains('per done brick'));
      // Finished and ready to deliver: both in the list.
      expect(session.notifications.items.map((n) => n.kind), containsAll(['finished', 'delivery']));
      expect(tester.takeException(), isNull);
    });

    testWidgets('each guard kind and compaction as a build step', (tester) async {
      tester.view.physicalSize = const Size(1200, 1600);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final steps = [
        for (final g in ['denied', 'approved', 'declined', 'injection', 'redacted'])
          BuildStep.fromJson({
            'kind': 'guard',
            'guard': g,
            'tool': 'shell_run',
            'subject': 'rm -rf ../shared',
            'detail': 'it deletes `../shared`, outside the workspace',
          }),
        BuildStep.fromJson({'kind': 'compacted', 'detail': 'cut 12 earlier parts'}),
        BuildStep.fromJson({
          'kind': 'approval_decided',
          'id': 'a1',
          'tool': 'shell_run',
          'subject': 'cargo add governor',
          'decision': 'once',
        }),
      ];
      await tester.pumpWidget(themed(BuildStepList(steps: steps)));
      for (final g in ['denied', 'approved', 'declined', 'injection', 'redacted']) {
        expect(key('guard-step-$g'), findsOneWidget, reason: g);
      }
      expect(find.text('Instructions in the output, kept as data'), findsOneWidget);
      expect(find.text('A secret was hidden from the model'), findsOneWidget);
      expect(find.text('Allowed once'), findsOneWidget);
      expect(find.text('shell_run cargo add governor'), findsOneWidget);
      expect(key('compacted-step'), findsOneWidget);
      expect(find.text('guard'), findsNothing, reason: 'no raw kind shows');
    });
  });

  group('runs across days', () {
    Future<(WorkspaceSession, FakeLink)> toNextDay(
      WidgetTester tester, {
      Language language = Language.en,
      ThemeChoice theme = ThemeChoice.night,
    }) async {
      final (session, link) = await pumpDelivery(
        tester,
        fake: hardeningLink(tier: 'container', reviewDay: true),
        language: language,
        theme: theme,
      );
      await tapKey(tester, 'whole-plan-preview');
      await runOn(tester);
      await tapKey(tester, 'waves-start');
      await settle(tester, () => session.execution.run?.paused ?? false);
      await tapKey(tester, 'budget-resume');
      await settle(tester, () => session.execution.run?.waitingForDay ?? false);
      return (session, link);
    }

    testWidgets("today's review minutes are used: the run waits for the next UTC day, then goes on", (tester) async {
      final (session, link) = await toNextDay(tester);
      final c = run(session).cycle!;
      expect(c.held, ['1.1.2.1']);
      expect(run(session).status, 'waiting');
      expect(key('next-day-card'), findsOneWidget);
      expect(find.text("Today's review minutes are used: the run goes on tomorrow"), findsOneWidget);
      expect(textOf(tester, 'next-day-resume'), contains('${utcStamp(c.resumeUnix!)} UTC'));
      expect(key('held-1.1.2.1'), findsOneWidget);
      expect(textOf(tester, 'next-day-days'), contains('1 day so far'));
      expect(key('run-status-next_day'), findsOneWidget);
      expect(find.text('Goes on tomorrow'), findsWidgets);
      expect(textOf(tester, 'run-cycle'), startsWith('Day 1 · '));
      expect(textOf(tester, 'side-next-day'), contains('RUN-0001 goes on tomorrow'));
      // The notice is in the list (the bell counts it) and on a toast that leads to the run.
      final day = session.notifications.items.firstWhere((n) => n.kind == 'review_day');
      expect(day.brick, isNull);
      expect(day.os, 'shown');
      expect(key('notifications-badge'), findsOneWidget);
      // The engine service turns the day: day 2, and the held brick is built and waits for review.
      link.execution.coordinator.turnDay();
      await settle(tester, () => run(session).brick('1.1.2.1')?.awaitingGate != null);
      expect(run(session).cycle!.days, 2);
      expect(run(session).waitingForDay, isFalse);
      expect(key('next-day-card'), findsNothing);
      expect(textOf(tester, 'run-cycle'), startsWith('Day 2 · '));
      expect(session.notifications.items.first.kind, 'review');
      expect(link.log.map((e) => e['kind']), containsAll(['run.next_day', 'run.new_day', 'run.notice']));
      expect(tester.takeException(), isNull);
    });

    testWidgets('the review queue says the run goes on tomorrow', (tester) async {
      final (session, _) = await toNextDay(tester);
      await tapKey(tester, 'open-review-queue');
      await runOn(tester);
      expect(key('review-queue-panel'), findsOneWidget);
      expect(find.descendant(of: key('review-queue-panel'), matching: key('next-day-card')), findsOneWidget);
      expect(session.execution.selected, reviewQueueKey);
      // A held brick opens from the card.
      await tapKey(tester, 'held-1.1.2.1');
      await runOn(tester);
      expect(session.execution.selected, '1.1.2.1');
      expect(key('next-day-card'), findsOneWidget, reason: 'the held brick says why it waits');
      expect(tester.takeException(), isNull);
    });
  });

  group('one toast when a run ends', () {
    Map<String, dynamic> finished(String run) => {
      'type': 'run_notice',
      'id': '$run:finished:-:9',
      'source': 'run',
      'run': run,
      'brick': null,
      'kind': 'finished',
      'unix': 9,
      'os': 'shown',
    };

    test('no delivery alert (auto-delivered, or no delivery step): the finished notice is toasted', () async {
      final (s, link) = await started();
      final alerts = <WorkspaceAlert>[];
      s.alerts.listen(alerts.add);
      link.emitJson(finished('RUN-0003'));
      await pumpEvents();
      expect(alerts.whereType<NoticeAlert>().single.notice.kind, 'finished');
      expect(s.notifications.items.single.kind, 'finished');
      s.dispose();
    });

    test("G4's alert already showed: the finished notice only goes in the list", () async {
      final (s, link) = await started();
      final alerts = <WorkspaceAlert>[];
      s.alerts.listen(alerts.add);
      link.emitJson({
        'type': 'delivery',
        'run': 'RUN-0001',
        'change': 'opened',
        'delivery': {'status': 'awaiting'},
      });
      link.emitJson(finished('RUN-0001'));
      await pumpEvents();
      expect(alerts.whereType<DeliveryAlert>(), hasLength(1));
      expect(alerts.whereType<NoticeAlert>(), isEmpty);
      expect(s.notifications.items.single.kind, 'finished');
      // Another run without G4 still gets its toast.
      link.emitJson(finished('RUN-0002'));
      await pumpEvents();
      expect(alerts.whereType<NoticeAlert>().single.notice.run, 'RUN-0002');
      s.dispose();
    });

    test('the rule on its own', () {
      const done = RunNotice(run: 'R', kind: 'finished');
      expect(toastsNotice(done, deliveryAlerted: false), isTrue);
      expect(toastsNotice(done, deliveryAlerted: true), isFalse);
      expect(toastsNotice(const RunNotice(run: 'R', kind: 'review'), deliveryAlerted: false), isFalse);
      expect(toastsNotice(const RunNotice(run: 'R', kind: 'review_day'), deliveryAlerted: true), isTrue);
    });
  });

  group("the review capacity's day", () {
    testWidgets('capacity.day when present, else the run cycle\'s day', (tester) async {
      await tester.pumpWidget(
        themed(
          const Column(
            children: [
              KeyedSubtree(
                key: ValueKey('own'),
                child: ReviewCapacityBar(
                  capacity: ReviewCapacity(day: '2025-12-23'),
                  fallbackDay: '2025-12-22',
                ),
              ),
              KeyedSubtree(
                key: ValueKey('cycle'),
                child: ReviewCapacityBar(capacity: ReviewCapacity(), fallbackDay: '2025-12-22'),
              ),
              KeyedSubtree(
                key: ValueKey('none'),
                child: ReviewCapacityBar(capacity: ReviewCapacity()),
              ),
            ],
          ),
        ),
      );
      Finder day(String k) => find.descendant(of: key(k), matching: key('capacity-day'));
      expect(tester.widget<Text>(day('own')).data, 'Counted for 2025-12-23 (UTC)');
      expect(tester.widget<Text>(day('cycle')).data, 'Counted for 2025-12-22 (UTC)');
      expect(day('none'), findsNothing);
    });

    testWidgets('a waves run whose queue has no day shows the cycle\'s', (tester) async {
      final (session, link) = await pumpDelivery(tester, fake: hardeningLink(reviewDay: true));
      await tapKey(tester, 'whole-plan-preview');
      await runOn(tester);
      await tapKey(tester, 'waves-start');
      await settle(tester, () => session.execution.run?.paused ?? false);
      link.execution.delivery.dropCapacityDay = true;
      await tapKey(tester, 'budget-resume');
      await settle(tester, () => session.execution.run?.waitingForDay ?? false);
      await tapKey(tester, 'open-review-queue');
      await runOn(tester);
      expect(session.execution.capacity!.day, isEmpty);
      expect(textOf(tester, 'capacity-day'), contains(run(session).cycle!.day));
      expect(tester.takeException(), isNull);
    });
  });

  group('notifications', () {
    testWidgets('the bell lists the notices; one leads to its review in the queue', (tester) async {
      final (session, link) = await pumpDelivery(tester, fake: hardeningLink(tier: 'host'));
      expect(key('notifications-bell'), findsOneWidget);
      expect(key('notifications-badge'), findsNothing);
      await tapKey(tester, 'notifications-bell');
      await tester.pumpAndSettle();
      expect(key('notifications-empty'), findsOneWidget);
      await tapKey(tester, 'notifications-bell');
      await tester.pumpAndSettle();
      await build(tester, '0.1.1.1');
      // Waiting for review: the brick-gate alert already says so; the notice goes in the list.
      expect(session.notifications.unreadCount, 1);
      expect(key('notifications-badge'), findsOneWidget);
      session.execution.select(null);
      await runOn(tester);
      await tapKey(tester, 'notifications-bell');
      await tester.pumpAndSettle();
      expect(key('notifications-panel'), findsOneWidget);
      expect(textOf(tester, 'notice-0'), contains('0.1.1.1 waits for your review'));
      expect(textOf(tester, 'notice-0'), contains('Shown on your desktop'));
      expect(textOf(tester, 'notice-0'), contains('waits for your review.'), reason: "the engine's own words");
      await tapKey(tester, 'notice-0');
      await runOn(tester);
      expect(key('notifications-panel'), findsNothing);
      expect(session.execution.selected, reviewQueueKey);
      expect(session.execution.reviewing, '0.1.1.1');
      expect(lastSent(link, 'get_review')['brick'], '0.1.1.1');
      expect(session.notifications.unreadCount, 0);
      expect(key('notifications-badge'), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a delivery that conflicts: a failed notice of the delivery, which opens the report', (tester) async {
      final (session, _) = await pumpDelivery(tester, fake: deliveryLink(conflict: 'src/shared.rs'));
      await buildAndApprove(tester, session);
      await tapKey(tester, 'run-report-row');
      await runOn(tester);
      await tapKey(tester, 'deliver-merge');
      await runOn(tester);
      final failed = session.notifications.items.first;
      expect((failed.kind, failed.source, failed.ofDelivery), ('failed', 'delivery', true));
      expect(failed.id, startsWith('RUN-0001:failed:-:'));
      session.execution.select(null);
      await runOn(tester);
      await tapKey(tester, 'notifications-bell');
      await tester.pumpAndSettle();
      expect(textOf(tester, 'notice-0'), contains('The delivery of RUN-0001 did not go through'));
      await tapKey(tester, 'notice-0');
      await runOn(tester);
      expect(session.execution.selected, runReportKey);
      expect(tester.takeException(), isNull);
    });

    testWidgets('notifications off: the notices still come, marked as not shown', (tester) async {
      final fake = hardeningLink(tier: 'host', done: {'1.1.1.1', '1.1.1.2'});
      fake.execution.notify = 'off';
      final (session, _) = await pumpDelivery(tester, fake: fake);
      await build(tester, '1.2.1.1');
      final kinds = session.notifications.items.map((n) => n.kind).toList();
      expect(kinds, containsAll(['blocked', 'failed']));
      expect(session.notifications.items.every((n) => n.os == 'off'), isTrue);
      await tapKey(tester, 'notifications-bell');
      await tester.pumpAndSettle();
      expect(key('notice-os-off'), findsWidgets);
      expect(find.textContaining('off for this kind'), findsWidgets);
      expect(tester.takeException(), isNull);
    });

    testWidgets('the notification settings: every kind, none, or the kinds picked', (tester) async {
      final link = FakeLink();
      await openSettings(tester, fake: link);
      await reveal(tester, setting('notify'));
      expect(find.text('Desktop notifications'), findsOneWidget);
      expect(find.descendant(of: setting('notify'), matching: find.text('On, every kind')), findsOneWidget);
      await tapKey(tester, 'change-notify');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Only these kinds'));
      await tester.pumpAndSettle();
      expect(find.text('Pick at least one kind, or turn them off.'), findsOneWidget);
      expect(tester.widget<FilledButton>(key('notify-save')).onPressed, isNull);
      await tapKey(tester, 'notify-kind-review');
      await tapKey(tester, 'notify-kind-delivery');
      await tester.pumpAndSettle();
      await tapKey(tester, 'notify-save');
      await tester.pumpAndSettle();
      final set = lastSent(link, 'set_setting');
      expect((set['key'], set['scope'], set['value']), ('notify', 'project', 'review,delivery'));
      expect(link.execution.notify, 'review,delivery');
      expect(find.descendant(of: setting('notify'), matching: find.text('Only: Review, Delivery')), findsOneWidget);
      await tapKey(tester, 'change-notify');
      await tester.pumpAndSettle();
      await tester.tap(find.descendant(of: key('notify-mode'), matching: find.text('Off')));
      await tester.pumpAndSettle();
      await tapKey(tester, 'notify-save');
      await tester.pumpAndSettle();
      expect(lastSent(link, 'set_setting')['value'], 'off');
      expect(tester.takeException(), isNull);
    });

    testWidgets("a computer that can't show OS notifications says so, in the row and the dialog", (tester) async {
      final link = FakeLink();
      link.execution
        ..os = 'unavailable'
        ..osReason = "notify-send isn't installed";
      await openSettings(tester, fake: link);
      await reveal(tester, setting('notify'));
      expect(
        find.descendant(of: setting('notify'), matching: find.textContaining("notify-send isn't installed")),
        findsOneWidget,
      );
      await tapKey(tester, 'change-notify');
      await tester.pumpAndSettle();
      expect(key('notify-os-note'), findsOneWidget);
    });

    testWidgets('an engine without the notify setting shows no row', (tester) async {
      final link = FakeLink()..notifySetting = false;
      await openSettings(tester, fake: link);
      expect(setting('notify'), findsNothing);
    });

    testWidgets("the bell's link opens the settings", (tester) async {
      await pumpDelivery(tester, fake: hardeningLink());
      await tapKey(tester, 'notifications-bell');
      await tester.pumpAndSettle();
      await tapKey(tester, 'notifications-settings');
      await tester.pumpAndSettle();
      expect(setting('notify'), findsOneWidget);
    });
  });

  group('both languages and both themes', () {
    for (final language in Language.values) {
      for (final theme in [ThemeChoice.night, ThemeChoice.day]) {
        testWidgets('the tier, the notices, a day ahead and the costs: ${language.name}, ${theme.name}', (
          tester,
        ) async {
          final ar = language == Language.ar;
          final (session, _) = await pumpDelivery(
            tester,
            fake: hardeningLink(tier: 'fallback'),
            language: language,
            theme: theme,
          );
          await build(tester, '0.1.1.1');
          final ctx = tester.element(key('isolation-card'));
          expect(Directionality.of(ctx), ar ? TextDirection.rtl : TextDirection.ltr);
          expect(Theme.of(ctx).brightness, theme == ThemeChoice.day ? Brightness.light : Brightness.dark);
          expect(
            find.text(
              ar
                  ? 'تعمل هذه المحاولة على حاسوبك، لا في الحاوية'
                  : 'This attempt runs on your computer, not in the container',
            ),
            findsOneWidget,
          );
          expect(find.text(ar ? 'بديل المضيف' : 'Host fallback'), findsWidgets);
          expect(directionIn(tester, 'isolation-view'), ar ? TextDirection.rtl : TextDirection.ltr);
          await tapKey(tester, 'notifications-bell');
          await tester.pumpAndSettle();
          expect(find.text(ar ? 'الإشعارات' : 'Notifications'), findsWidgets);
          expect(find.text(ar ? 'تنتظر 0.1.1.1 مراجعتك' : '0.1.1.1 waits for your review'), findsOneWidget);
          expect(find.textContaining(ar ? 'ظهر على سطح المكتب' : 'Shown on your desktop'), findsOneWidget);
          expect(directionIn(tester, 'notice-0'), ar ? TextDirection.rtl : TextDirection.ltr);
          await tapKey(tester, 'notifications-read-all');
          await tester.pumpAndSettle();
          expect(session.notifications.unreadCount, 0);
          await tester.tapAt(const Offset(10, 900));
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        });

        testWidgets('a day ahead and the costs, standalone: ${language.name}, ${theme.name}', (tester) async {
          tester.view.physicalSize = const Size(1400, 1600);
          tester.view.devicePixelRatio = 1;
          addTearDown(tester.view.reset);
          final ar = language == Language.ar;
          const cycle = RunCycle(
            state: 'next_day',
            day: '2025-12-22',
            days: 1,
            resumeUnix: 1766448000,
            held: ['1.1.1.2'],
          );
          final costs = RunCosts.fromJson({
            'done_bricks': 2,
            'total_usd': 0.08,
            'done_usd': 0.06,
            'per_done_brick_usd': 0.04,
            'input_tokens': 120000,
            'output_tokens': 8000,
            'cache': {'input_tokens': 100000, 'read_tokens': 81000, 'write_tokens': 0, 'calls': 9},
            'cache_hit_ratio': 0.81,
          });
          await tester.pumpWidget(
            themed(
              Column(
                children: [
                  const NextDayCard(cycle: cycle),
                  const CycleChip(cycle),
                  RunCostsView(costs: costs),
                  GuardRecordList(
                    records: [
                      GuardRecord.fromJson({
                        'attempt': 1,
                        'kind': 'injection',
                        'tool': 'source_read',
                        'subject': 'SRC1',
                        'detail': 'the page told an agent to approve its own gate',
                      }),
                    ],
                  ),
                ],
              ),
              language: language,
              theme: theme,
            ),
          );
          expect(
            find.text(
              ar
                  ? 'نفدت دقائق المراجعة اليوم: يكمل التشغيل غدًا'
                  : "Today's review minutes are used: the run goes on tomorrow",
            ),
            findsOneWidget,
          );
          expect(textOf(tester, 'next-day-resume'), contains('2025-12-23 00:00 UTC'));
          expect(textOf(tester, 'run-cycle'), ar ? 'اليوم 1 · 2025-12-22 UTC' : 'Day 1 · 2025-12-22 UTC');
          expect(directionIn(tester, 'held-1.1.1.2'), TextDirection.ltr, reason: 'codes stay left to right');
          expect(textOf(tester, 'cost-per-done'), contains(r'$0.04'));
          expect(textOf(tester, 'cost-cache'), contains('81 %'));
          expect(textOf(tester, 'cost-cache'), contains(ar ? '81000 من 100000' : '81000 of 100000'));
          expect(
            find.textContaining(ar ? 'تعليمات في المخرجات، عوملت كبيانات' : 'Instructions in the output, kept as data'),
            findsOneWidget,
          );
          final ctx = tester.element(key('next-day-card'));
          expect(Directionality.of(ctx), ar ? TextDirection.rtl : TextDirection.ltr);
          expect(tester.takeException(), isNull);
        });

        testWidgets('the notice list on its own: ${language.name}, ${theme.name}', (tester) async {
          tester.view.physicalSize = const Size(1200, 1200);
          tester.view.devicePixelRatio = 1;
          addTearDown(tester.view.reset);
          final ar = language == Language.ar;
          final model = NotificationsModel();
          for (final (i, k) in noticeKinds.indexed) {
            model.add(
              RunNotice(
                run: 'RUN-0005',
                brick: k == 'review' || k == 'gate' || k == 'approval' || k == 'blocked' ? '1.1.1.1' : null,
                kind: k,
                title: 'NASAQ · $k',
                body: 'Body of $k.',
                unix: 1766300000 + i,
                os: i.isEven ? 'shown' : 'unavailable',
              ),
            );
          }
          RunNotice? opened;
          await tester.pumpWidget(
            themed(
              NotificationsPanel(model: model, onOpen: (n) => opened = n),
              language: language,
              theme: theme,
            ),
          );
          expect(find.byType(NoticeRow), findsNWidgets(noticeKinds.length));
          expect(find.text(ar ? 'يكمل RUN-0005 غدًا' : 'RUN-0005 goes on tomorrow'), findsOneWidget);
          expect(find.text(ar ? 'RUN-0005 جاهز للتسليم' : 'RUN-0005 is ready to deliver'), findsOneWidget);
          expect(
            find.textContaining(ar ? 'لا يستطيع هذا الحاسوب' : "This computer can't show"),
            findsNWidgets(noticeKinds.length ~/ 2),
          );
          await tester.tap(find.byType(NoticeRow).first);
          await tester.pump();
          expect(opened!.kind, 'failed', reason: 'newest first');
          expect(model.isUnread(opened!), isFalse);
          expect(tester.takeException(), isNull);
        });
      }
    }
  });
}
