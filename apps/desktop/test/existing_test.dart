import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/app.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';
import 'package:nasaq_desktop/ui/workspace/workspace_screen.dart';

import 'chat_view_test.dart' show project;
import 'fake_link.dart';
import 'plan_test.dart' show key, lastSent, settle, tapKey, type;

/// An existing project: requests, the plan (G1 waiting on rev 2), MIMAR+, an environment plan, and
/// the existing-projects commands; with [adopted] false, a folder NASAQ has never seen.
FakeLink existingLink({bool adopted = true, bool conflict = false}) {
  final link = FakeLink();
  link.intake.seed();
  link.plan.seed();
  link.assign.seed();
  link.env.seed();
  link.existing
    ..adopted = adopted
    ..changeAfterDiscover = conflict
    ..seed();
  return link;
}

/// Opens the workspace on [fake] (an [existingLink] by default), on the Board.
Future<(WorkspaceSession, FakeLink)> pumpExisting(
  WidgetTester tester, {
  Language language = Language.en,
  FakeLink? fake,
  Size size = const Size(2400, 1600),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? existingLink();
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
  await tapKey(tester, 'rail-board');
  await settle(tester);
  return (session, link);
}

/// Opens request [id] from the Requests view.
Future<void> openRequest(WidgetTester tester, String id) async {
  await tapKey(tester, 'rail-requests');
  await settle(tester);
  await tapKey(tester, 'request-$id');
  await settle(tester);
}

void main() {
  group('reconcile', () {
    testWidgets('the Board shows the project as it is now, with details and refresh', (tester) async {
      final (_, link) = await pumpExisting(tester);
      expect(link.sent.map((c) => c.cmd), contains('reconcile'));
      expect(key('project-status'), findsOneWidget);
      expect(key('project-ready-false'), findsOneWidget);
      expect(key('status-git'), findsOneWidget);
      expect(find.text('main'), findsOneWidget);
      expect(find.text('4be1c2d'), findsOneWidget);
      expect(key('status-uncommitted'), findsOneWidget);
      expect(key('status-in-flight'), findsOneWidget);
      expect(key('status-drift'), findsOneWidget);
      expect(key('status-stale'), findsOneWidget);
      expect(key('in-flight-1.1.1.2'), findsNothing);
      await tapKey(tester, 'status-details');
      await settle(tester);
      expect(key('in-flight-1.1.1.2'), findsOneWidget);
      expect(key('change-src/gateway/limits.rs'), findsOneWidget);
      expect(key('stale-1.2.1.1'), findsOneWidget);
      expect(
        find.byWidgetPredicate((w) => w.key is ValueKey && '${(w.key as ValueKey).value}'.startsWith('drift-')),
        findsWidgets,
      );
      final before = link.sent.where((c) => c.cmd == 'reconcile').length;
      await tapKey(tester, 'reconcile-refresh');
      await settle(tester);
      expect(link.sent.where((c) => c.cmd == 'reconcile').length, before + 1);
      // Nothing is offered for adoption on a NASAQ project.
      expect(key('adopt-offer'), findsNothing);
      expect(key('rail-adopt'), findsNothing);
    });

    testWidgets('an engine without reconcile shows no card', (tester) async {
      final link = FakeLink();
      link.intake.seed();
      link.plan.seed();
      await pumpExisting(tester, fake: link);
      expect(key('project-status'), findsNothing);
      expect(key('adopt-offer'), findsNothing);
    });
  });

  group('requests', () {
    testWidgets('a hotfix: type, fast lane with why, matches, and run to ready by policy', (tester) async {
      final (session, link) = await pumpExisting(tester);
      await openRequest(tester, 'REQ-0003');
      expect(key('change-type-hotfix'), findsOneWidget);
      expect(key('lane-fast'), findsOneWidget);
      expect(key('classification-detail'), findsOneWidget);
      expect(key('decided-by-rules'), findsOneWidget);
      expect(find.textContaining('type hotfix'), findsOneWidget);
      expect(link.sent.map((c) => c.cmd), contains('get_impact'));
      expect(key('impact-view'), findsOneWidget);
      expect(
        find.byWidgetPredicate((w) => w.key is ValueKey && '${(w.key as ValueKey).value}'.startsWith('conflict-')),
        findsNothing,
      );
      await tapKey(tester, 'run-flow');
      await settle(tester);
      expect(lastSent(link, 'run_flow')['request'], 'REQ-0003');
      expect(key('flow-REQ-0003'), findsOneWidget);
      expect(key('flow-outcome-ready'), findsOneWidget);
      for (final st in ['plan', 'assign', 'init']) {
        expect(key('flow-stage-$st'), findsOneWidget, reason: st);
      }
      expect(key('flow-totals'), findsOneWidget);
      expect(key('flow-waiting'), findsNothing);
      expect(session.existing.flows['REQ-0003']!.result!.ready, isTrue);
    });

    testWidgets('a new feature: impact, conflicts and their resolution, the flow stops at G1', (tester) async {
      final (_, link) = await pumpExisting(tester);
      await openRequest(tester, 'REQ-0004');
      expect(key('change-type-new_feature'), findsOneWidget);
      expect(key('lane-normal'), findsOneWidget);
      expect(key('impact-view'), findsOneWidget);
      expect(key('conflict-1.3.1.1-1.1.1.2'), findsOneWidget);
      expect(key('conflict-1.3.1.2-1.1.1.2'), findsOneWidget);
      expect(find.text('Waits for you at G1'), findsOneWidget);
      expect(find.text('Now waits for 1.1.1.2'), findsOneWidget);
      await tapKey(tester, 'run-flow');
      await settle(tester);
      expect(key('flow-outcome-waiting'), findsOneWidget);
      expect(key('flow-waiting'), findsOneWidget);
      expect(key('flow-stage-assign'), findsOneWidget);
      expect(find.text('Not reached'), findsWidgets);
      await tapKey(tester, 'flow-open-gate');
      await settle(tester);
      expect(find.byKey(const ValueKey('plan-gate')), findsWidgets);
      expect(link.sent.map((c) => c.cmd), contains('get_plan'));
    });
  });

  group('delta gates', () {
    testWidgets('G1 on a delta revision shows the tree diff, impact and conflicts', (tester) async {
      await pumpExisting(tester);
      await tapKey(tester, 'rail-plan');
      await settle(tester);
      expect(key('g1-delta'), findsOneWidget);
      expect(find.text('What changes since rev 1'), findsOneWidget);
    });

    testWidgets('G2 shows the added cost and new requirements; G3 the environment diff', (tester) async {
      final link = existingLink();
      link.plan.gates['REQ-0001']!['status'] = 'approved';
      link.assign.gate!['status'] = 'awaiting';
      await pumpExisting(tester, fake: link);
      await tapKey(tester, 'rail-assign');
      await settle(tester);
      expect(key('g2-delta'), findsOneWidget);
      expect(key('g2-added-cost'), findsOneWidget);
      await tapKey(tester, 'rail-env');
      await settle(tester);
      expect(key('env-diff'), findsOneWidget);
    });
  });

  group('adoption', () {
    testWidgets('an unknown folder: the offer, discovery, the draft, approve with my edits', (tester) async {
      final (session, link) = await pumpExisting(tester, fake: existingLink(adopted: false));
      expect(key('adopt-offer'), findsOneWidget);
      expect(key('adopt-promise'), findsOneWidget);
      expect(key('rail-adopt'), findsOneWidget);
      await tapKey(tester, 'adopt-start');
      await settle(tester);
      expect(key('adopt-view'), findsOneWidget);
      expect(link.sent.map((c) => c.cmd), contains('get_adopt_proposal'));
      expect(key('adopt-readonly-note'), findsOneWidget);
      await tapKey(tester, 'adopt-discover');
      await settle(tester);
      expect(link.sent.map((c) => c.cmd), contains('adopt_discover'));
      expect(key('adopt-discovery'), findsOneWidget);
      expect(key('adopt-suspicious'), findsOneWidget);
      expect(key('adopt-names-only'), findsOneWidget);
      expect(key('adopt-draft'), findsOneWidget);
      // The approve button says what it does: the original, until the draft is edited.
      expect(key('adopt-approve'), findsOneWidget);
      expect(key('adopt-approve-edits'), findsNothing);
      final draft = session.existing.proposal!.nasaqMd;
      await type(tester, 'adopt-draft', '$draft\n## Ours\n- Keep the API stable.\n');
      await settle(tester);
      expect(key('adopt-edited'), findsOneWidget);
      expect(key('adopt-approve-edits'), findsOneWidget);
      // The preview renders the edited draft.
      await tester.tap(find.text('Preview'));
      await settle(tester);
      expect(key('adopt-preview'), findsOneWidget);
      expect(find.text('Ours'), findsOneWidget);
      await tapKey(tester, 'adopt-approve-edits');
      await settle(tester);
      final sent = lastSent(link, 'decide_adopt');
      expect(sent['decision'], 'approve_with_edits');
      expect(sent['nasaq_md'], contains('Keep the API stable.'));
      expect(key('adopted'), findsOneWidget);
      expect(session.existing.adopted, isNotNull);
    });

    testWidgets('the repository changed since discovery: conflict, discover again, approve', (tester) async {
      final (_, link) = await pumpExisting(tester, fake: existingLink(adopted: false, conflict: true));
      await tapKey(tester, 'adopt-start');
      await settle(tester);
      await tapKey(tester, 'adopt-discover');
      await settle(tester);
      await tapKey(tester, 'adopt-approve');
      await settle(tester);
      expect(key('adopt-conflict'), findsOneWidget);
      expect(key('adopted'), findsNothing);
      await tapKey(tester, 'adopt-rediscover');
      await settle(tester);
      expect(lastSent(link, 'adopt_discover')['refresh'], isTrue);
      expect(key('adopt-conflict'), findsNothing);
      await tapKey(tester, 'adopt-approve');
      await settle(tester);
      expect(lastSent(link, 'decide_adopt')['decision'], 'approve');
      expect(key('adopted'), findsOneWidget);
    });

    testWidgets('cancelling asks first, then drops the proposal', (tester) async {
      final (_, link) = await pumpExisting(tester, fake: existingLink(adopted: false));
      await tapKey(tester, 'adopt-start');
      await settle(tester);
      await tapKey(tester, 'adopt-discover');
      await settle(tester);
      await tapKey(tester, 'adopt-cancel');
      await settle(tester);
      expect(link.sent.where((c) => c.cmd == 'decide_adopt'), isEmpty);
      await tapKey(tester, 'confirm-cancel-adopt');
      await settle(tester);
      expect(lastSent(link, 'decide_adopt')['decision'], 'cancel');
      expect(link.existing.proposal, isNull);
    });
  });

  group('canvas C7', () {
    testWidgets('the time scrubber shows the plan at an earlier moment, read only, and back to now', (tester) async {
      final (session, link) = await pumpExisting(tester);
      await tapKey(tester, 'rail-plan');
      await settle(tester);
      expect(link.sent.map((c) => c.cmd), containsAll(['timeline', 'plan_facets']));
      await tapKey(tester, 'toggle-history');
      await settle(tester);
      expect(key('time-scrubber'), findsOneWidget);
      expect(key('scrub-moment'), findsOneWidget);
      expect(find.text('Now'), findsWidgets);
      // The second moment: plan rev 1.
      final items = session.history.items!;
      await session.history.scrubTo(items[1].at);
      await settle(tester);
      expect(lastSent(link, 'timeline_at')['at'], items[1].at);
      expect(key('scrub-state'), findsOneWidget);
      expect(key('scrub-item-plan:1'), findsOneWidget);
      expect(link.sent.where((c) => c.cmd == 'get_plan').map((c) => c.fields['rev']), contains(1));
      expect(key('ask-plan'), findsOneWidget);
      expect(tester.widget<OutlinedButton>(key('ask-plan')).onPressed, isNull);
      await tapKey(tester, 'scrub-now');
      await settle(tester);
      expect(session.history.at, isNull);
      expect(tester.widget<OutlinedButton>(key('ask-plan')).onPressed, isNotNull);
    });

    testWidgets('dragging the slider moves through the moments', (tester) async {
      final (session, link) = await pumpExisting(tester);
      await tapKey(tester, 'rail-plan');
      await settle(tester);
      await tapKey(tester, 'toggle-history');
      await settle(tester);
      final slider = key('scrub-slider');
      final box = tester.getRect(slider);
      // The start of the track (left in English): the first moment.
      await tester.tapAt(Offset(box.left + 26, box.center.dy));
      await settle(tester);
      expect(session.history.at, session.history.items!.first.at);
      expect(link.sent.map((c) => c.cmd), contains('timeline_at'));
    });

    testWidgets('compare any two revisions: plan on the canvas, environment side by side', (tester) async {
      final (_, link) = await pumpExisting(tester);
      await tapKey(tester, 'rail-plan');
      await settle(tester);
      await tapKey(tester, 'compare-revs');
      await settle(tester);
      expect(key('compare-kind'), findsOneWidget);
      await tapKey(tester, 'compare-go');
      await settle(tester);
      final sent = lastSent(link, 'compare_revisions');
      expect(sent, {'kind': 'plan', 'from': 1, 'to': 2});
      expect(find.byKey(const ValueKey('compare')), findsWidgets);
      await tapKey(tester, 'compare-revs');
      await settle(tester);
      await tester.tap(find.text('Environment').last);
      await settle(tester);
      await tapKey(tester, 'compare-go');
      await settle(tester);
      expect(lastSent(link, 'compare_revisions')['kind'], 'env');
      expect(key('revision-compare-env'), findsOneWidget);
      expect(key('env-compare-table'), findsOneWidget);
      await tapKey(tester, 'compare-close');
      await settle(tester);
      expect(key('revision-compare-env'), findsNothing);
    });

    testWidgets('filters from plan_facets dim the bricks they leave out, on the plan and the waves', (tester) async {
      final (session, _) = await pumpExisting(tester);
      await tapKey(tester, 'rail-plan');
      await settle(tester);
      expect(key('facet-filters'), findsOneWidget);
      expect(key('facet-status'), findsOneWidget);
      final f = session.history.facets!;
      final first = f.items.first;
      session.history.toggleFilter('status', first.status);
      await settle(tester);
      expect(key('filter-count'), findsOneWidget);
      final kept = session.history.matching!;
      final left = f.items.where((i) => !kept.contains(i.code)).toList();
      expect(left, isNotEmpty);
      expect(key('plan-dimmed-${left.first.code}'), findsOneWidget);
      expect(key('plan-dimmed-${first.code}'), findsNothing);
      await tapKey(tester, 'rail-assign');
      await settle(tester);
      expect(key('facet-filters'), findsOneWidget);
      expect(key('assign-dimmed-${left.first.code}'), findsOneWidget);
      await tapKey(tester, 'filter-clear');
      await settle(tester);
      expect(key('assign-dimmed-${left.first.code}'), findsNothing);
    });

    testWidgets('the facet menu lists each value with its count', (tester) async {
      final (session, _) = await pumpExisting(tester);
      await tapKey(tester, 'rail-plan');
      await settle(tester);
      await tapKey(tester, 'facet-risk');
      await settle(tester);
      final risks = session.history.facets!.facets['risk']!;
      for (final r in risks.keys) {
        expect(key('facet-risk-$r'), findsOneWidget, reason: r);
      }
      await tester.tap(key('facet-risk-${risks.keys.first}'));
      await settle(tester);
      expect(session.history.filters['risk'], {risks.keys.first});
    });
  });

  group('Arabic', () {
    testWidgets('right to left: the status card, the request and a scrubber that runs right to left', (tester) async {
      final (session, _) = await pumpExisting(tester, language: Language.ar);
      expect(key('project-status'), findsOneWidget);
      expect(find.text('حالة المشروع'), findsOneWidget);
      expect(Directionality.of(tester.element(key('project-status'))), TextDirection.rtl);
      await openRequest(tester, 'REQ-0004');
      expect(find.text('ميزة جديدة'), findsWidgets);
      expect(find.text('المسار العادي'), findsOneWidget);
      await tapKey(tester, 'rail-plan');
      await settle(tester);
      await tapKey(tester, 'toggle-history');
      await settle(tester);
      final items = session.history.items!;
      final firstX = tester.getCenter(key('scrub-mark-${items.first.id}')).dx;
      final lastX = tester.getCenter(key('scrub-mark-${items.last.id}')).dx;
      expect(firstX, greaterThan(lastX), reason: 'the oldest moment is on the right');
      // Tapping the right end of the track picks the oldest moment.
      final box = tester.getRect(key('scrub-slider'));
      await tester.tapAt(Offset(box.right - 26, box.center.dy));
      await settle(tester);
      expect(session.history.at, items.first.at);
      expect(tester.takeException(), isNull);
    });

    testWidgets('the adoption view reads right to left; the draft stays left to right', (tester) async {
      await pumpExisting(tester, language: Language.ar, fake: existingLink(adopted: false));
      expect(find.text('اعتماد هذا المستودع في نسق'), findsWidgets);
      await tapKey(tester, 'adopt-start');
      await settle(tester);
      await tapKey(tester, 'adopt-discover');
      await settle(tester);
      expect(Directionality.of(tester.element(key('adopt-draft'))), TextDirection.ltr);
      expect(Directionality.of(tester.element(key('adopt-discovery'))), TextDirection.rtl);
      expect(tester.takeException(), isNull);
    });
  });

  test('the history message is told apart from a conversation', () {
    expect(EngineMessage.fromJson({'type': 'timeline', 'items': <Object>[]}), isA<TimelineMessage>());
  });
}
