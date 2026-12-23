import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/chat_items.dart';
import 'package:nasaq_desktop/state/settings.dart';
import 'package:nasaq_desktop/state/sounds.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';

import 'fake_link.dart';
import 'settings_test.dart' show inSetting, openSettings, reveal, scope;

/// A clock the test moves by hand.
class Clock {
  DateTime t = DateTime(2026, 12, 23, 9);
  DateTime now() => t;
  void pass(int ms) => t = t.add(Duration(milliseconds: ms));
}

/// A started session over [link] whose sounds run on [clock]; the clock moves a second after
/// each step so the 300 ms rule doesn't hide anything.
Future<WorkspaceSession> started(FakeLink link, Clock clock) async {
  final session = WorkspaceSession(
    projectName: 'shop',
    projectPath: '/tmp/shop',
    connect: () async => link,
    sounds: Sounds(now: clock.now),
  );
  await session.start();
  link.emit(readyMessage());
  await pumpEventQueue();
  clock.pass(1000);
  return session;
}

void main() {
  group('Sounds', () {
    test('plays known ids through the engine, never the same one twice within 300 ms', () async {
      final link = FakeLink();
      final clock = Clock();
      final sounds = Sounds(now: clock.now);
      sounds.play(link, 'send');
      clock.pass(100);
      sounds.play(link, 'send');
      sounds.play(link, 'accept');
      clock.pass(299);
      sounds.play(link, 'send');
      clock.pass(1);
      sounds.play(link, 'send');
      sounds.play(link, 'no_such_sound');
      sounds.play(link, null);
      sounds.play(null, 'discard');
      await pumpEventQueue();
      expect(link.sounds, ['send', 'accept', 'send']);
      expect(link.sent.first.encode(), '{"cmd":"sound","name":"send"}');
    });

    test('app_open plays once for the whole app, whichever engine is ready first', () async {
      final home = FakeLink(), project = FakeLink();
      final clock = Clock();
      final sounds = Sounds(now: clock.now);
      sounds.appOpened(home);
      clock.pass(5000);
      sounds.appOpened(project);
      await pumpEventQueue();
      expect(home.sounds, ['app_open']);
      expect(project.sounds, isEmpty);
    });

    test('an older engine without the command answers an error, which is ignored', () async {
      final link = FakeLink()..soundSupported = false;
      final clock = Clock();
      final session = await started(link, clock);
      session.playSound('send');
      await pumpEventQueue();
      expect(link.sounds, ['app_open', 'send']);
      expect(session.items.whereType<NoticeItem>(), isEmpty, reason: 'no notice in the chat');
      session.dispose();
    });

    test('the commands a person sends map to send, accept and discard', () {
      expect(soundForCommand(EngineCommand.send('hi')), 'send');
      expect(soundForCommand(EngineCommand.submitTask('add billing')), 'send');
      expect(soundForCommand(EngineCommand.approve('a1', ApprovalDecision.once)), 'accept');
      expect(soundForCommand(EngineCommand.approve('a1', ApprovalDecision.always)), 'accept');
      expect(soundForCommand(EngineCommand.approve('a1', ApprovalDecision.deny)), 'discard');
      expect(soundForCommand(EngineCommand.decidePlanGate('approve')), 'accept');
      expect(soundForCommand(EngineCommand.decideAssignGate('approve_with_edits')), 'accept');
      expect(soundForCommand(EngineCommand.decideEnvGate('send_back', comment: 'no')), 'discard');
      expect(soundForCommand(EngineCommand.decideBrickGate('b1', gate: 'B2', decision: 'cancel')), 'discard');
      expect(soundForCommand(EngineCommand.decideDelivery('merge')), 'accept');
      expect(soundForCommand(EngineCommand.decideDelivery('hold')), isNull);
      expect(soundForCommand(EngineCommand.acceptPlanProposal('p1')), 'accept');
      expect(soundForCommand(EngineCommand.rejectPlanProposal('p1')), 'discard');
      expect(soundForCommand(EngineCommand.listTasks()), isNull);
      expect(soundForCommand(EngineCommand.runStart('b1')), isNull);
    });
  });

  group('the session plays', () {
    test('app_open when its engine is ready, then send for a message', () async {
      final link = FakeLink();
      final clock = Clock();
      final session = await started(link, clock);
      expect(link.sounds, ['app_open']);
      session.sendText('add a README');
      await pumpEventQueue();
      expect(link.sounds, ['app_open', 'send']);
      expect(link.sent.last.cmd, 'send', reason: 'the sound goes first, the message right after');
      session.dispose();
    });

    test('approval_needed for an in-chat permission prompt; accept or discard for the answer', () async {
      final link = FakeLink();
      final clock = Clock();
      final session = await started(link, clock);
      link.emitJson({'type': 'approval', 'id': 'a1', 'tool': 'fs_write', 'subject': 'README.md', 'reason': 'x'});
      await pumpEventQueue();
      clock.pass(1000);
      session.answer(session.pendingApproval!, ApprovalDecision.once);
      clock.pass(1000);
      link.emitJson({'type': 'approval', 'id': 'a2', 'tool': 'shell_run', 'subject': 'rm -rf x', 'reason': 'x'});
      await pumpEventQueue();
      clock.pass(1000);
      session.answer(session.pendingApproval!, ApprovalDecision.deny, feedback: 'no');
      await pumpEventQueue();
      expect(link.sounds, ['app_open', 'approval_needed', 'accept', 'approval_needed', 'discard']);
      session.dispose();
    });

    test('agent_done only after a turn of at least 8 s; error when a turn fails; nothing when stopped', () async {
      final link = FakeLink();
      final clock = Clock();
      final session = await started(link, clock);
      void finished(String outcome, int ms) {
        link.emitJson({
          'type': 'request_finished',
          'outcome': outcome,
          'input_tokens': 1,
          'output_tokens': 1,
          'ms': ms,
          if (outcome == 'failed') 'error': 'boom',
        });
      }

      finished('completed', 2000);
      await pumpEventQueue();
      clock.pass(1000);
      finished('completed', 8000);
      await pumpEventQueue();
      clock.pass(1000);
      finished('stopped', 20000);
      await pumpEventQueue();
      clock.pass(1000);
      finished('failed', 500);
      await pumpEventQueue();
      expect(link.sounds, ['app_open', 'agent_done', 'error']);
      session.dispose();
    });

    test('rewind when a saved conversation is reopened, key_connected when a key is added', () async {
      final link = FakeLink();
      final clock = Clock();
      final session = await started(link, clock);
      session.resume('c1');
      clock.pass(1000);
      expect(await session.addProvider('sk-ant-test'), isNull);
      await pumpEventQueue();
      expect(link.sounds, ['app_open', 'rewind', 'key_connected']);
      session.dispose();
    });

    test('accept and discard for gates decided in the app, before the decision goes out', () async {
      final link = FakeLink();
      final clock = Clock();
      final session = await started(link, clock);
      await session.plan.decide('approve');
      clock.pass(1000);
      await session.assign.decide('cancel');
      await pumpEventQueue();
      expect(link.sounds, ['app_open', 'accept', 'discard']);
      final i = link.sent.indexWhere((c) => c.cmd == 'decide_plan_gate');
      expect(link.sent[i - 1].cmd, 'sound');
      session.dispose();
    });

    test('nothing for run events: the run host plays those itself', () async {
      final link = FakeLink();
      final clock = Clock();
      final session = await started(link, clock);
      await session.watchEvents();
      for (final kind in ['brick.gate', 'brick.merged', 'run.budget', 'run.notice', 'run.finished', 'stage.finished']) {
        link.record(kind, {'run': 'r1', 'brick': 'b1'});
        clock.pass(1000);
      }
      link.emitJson({'type': 'stage_finished', 'run': 'r1', 'stage': 'dummy', 'outcome': 'failed', 'error': 'x'});
      await pumpEventQueue();
      expect(link.sounds, ['app_open']);
      session.dispose();
    });
  });

  group('the sound setting', () {
    testWidgets('is a switch in both layers; flipping it plays toggle_off or toggle_on', (tester) async {
      final link = await openSettings(tester);
      final row = find.byKey(const ValueKey('setting-sound'));
      await reveal(tester, row);
      expect(inSetting('sound', find.text('Sounds')), findsOneWidget);
      expect(inSetting('sound', find.text('Inherits:')), findsOneWidget);
      final sw = find.byKey(const ValueKey('sound-switch'));
      expect(tester.widget<Switch>(sw).value, isTrue, reason: 'on by default');

      await tester.tap(sw);
      await tester.pumpAndSettle();
      expect(link.sent.lastWhere((c) => c.cmd == 'set_setting').fields, {
        'key': 'sound',
        'scope': 'project',
        'value': 'off',
      });
      expect(link.projectSettings['sound'], 'off');
      expect(tester.widget<Switch>(sw).value, isFalse);
      expect(link.sounds.last, 'toggle_off');
      final off = link.sent.lastIndexWhere((c) => c.cmd == 'sound');
      expect(
        off,
        lessThan(link.sent.lastIndexWhere((c) => c.cmd == 'set_setting')),
        reason: 'heard before it goes off',
      );
      expect(inSetting('sound', find.text('Use default')), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('use-default-sound')));
      await tester.pumpAndSettle();
      expect(link.projectSettings['sound'], isNull);

      await scope(tester, 'Defaults (all projects)');
      await reveal(tester, row);
      await tester.tap(sw);
      await tester.pumpAndSettle();
      expect(link.defaultSettings['sound'], 'off');
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(sw);
      await tester.pumpAndSettle();
      expect(link.defaultSettings['sound'], 'on');
      expect(link.sounds.sublist(link.sounds.length - 2), ['toggle_off', 'toggle_on']);
      expect(link.sent.last.cmd, 'sound', reason: 'toggle_on once sounds are on');
    });

    testWidgets('shows in Arabic', (tester) async {
      await openSettings(tester, language: Language.ar);
      await reveal(tester, find.byKey(const ValueKey('setting-sound')));
      expect(inSetting('sound', find.text('الأصوات')), findsOneWidget);
      expect(inSetting('sound', find.text('مفعّلة')), findsOneWidget);
    });

    testWidgets('an engine without the setting shows no row', (tester) async {
      await openSettings(tester, fake: FakeLink()..soundSupported = false);
      expect(find.byKey(const ValueKey('setting-sound')), findsNothing);
    });
  });
}
