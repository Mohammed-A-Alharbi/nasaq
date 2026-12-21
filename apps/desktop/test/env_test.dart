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
import 'fake_link.dart';
import 'plan_test.dart' show key, lastSent, settle, tapKey, type;

/// A link with requests, the plan (G1 approved), MIMAR+ (G2 approved) and, with [seed], an
/// environment plan waiting at G3.
FakeLink envLink({bool seed = true, bool docker = true, bool container = false}) {
  final link = FakeLink();
  link.intake.seed();
  link.plan.seed();
  link.plan.gates['REQ-0001']!['status'] = 'approved';
  link.assign.seed();
  link.assign.gate!['status'] = 'approved';
  link.env
    ..docker = docker
    ..planRaises = container;
  if (seed) link.env.seed();
  return link;
}

/// Opens the workspace on [fake] (an [envLink] by default) and goes to the Environment view.
Future<(WorkspaceSession, FakeLink)> pumpEnv(
  WidgetTester tester, {
  Language language = Language.en,
  FakeLink? fake,
  bool open = true,
  Size size = const Size(2400, 1600),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final link = fake ?? envLink();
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
    await tapKey(tester, 'rail-env');
    await settle(tester);
  }
  return (session, link);
}

/// Selects step [id] on the canvas (or in the table).
Future<void> pickStep(WidgetTester tester, String id) async {
  final node = key('env-node-$id').evaluate().isNotEmpty ? key('env-node-$id') : key('env-row-$id');
  await tester.ensureVisible(node);
  await tester.pump();
  await tester.tap(node, warnIfMissed: false);
  await settle(tester);
  if (key('env-panel-$id').evaluate().isEmpty) {
    await tester.tap(key('env-fit'));
    await settle(tester);
    await tester.tap(node, warnIfMissed: false);
    await settle(tester);
  }
  expect(key('env-panel-$id'), findsOneWidget, reason: 'the side panel shows $id');
}

/// Lets an apply run to its end (the fake runs without delays).
Future<void> runOut(WidgetTester tester) async {
  for (var i = 0; i < 40; i++) {
    await tester.pump(const Duration(milliseconds: 20));
  }
}

Finder inPanel(String id, String text) =>
    find.descendant(of: key('env-panel-$id'), matching: find.textContaining(text));

EngineMessage parse(Map<String, dynamic> j) => EngineMessage.fromJson(j);

void main() {
  group('protocol', () {
    test('commands carry the fields of engine-protocol.md § Environment', () {
      expect(EngineCommand.envDetect().cmd, 'env_detect');
      expect(EngineCommand.envPlan(dryRun: true).fields, {'dry_run': true});
      expect(EngineCommand.getEnvPlan(id: 3).fields, {'id': 3});
      expect(EngineCommand.getEnvGate().cmd, 'get_env_gate');
      expect(
        EngineCommand.decideEnvGate(
          'approve_with_edits',
          comment: 'no rust',
          edits: const EnvGateEdits(remove: ['runtime:rust']),
          plan: 2,
        ).fields,
        {
          'decision': 'approve_with_edits',
          'comment': 'no rust',
          'edits': {
            'remove': ['runtime:rust'],
          },
          'plan': 2,
        },
      );
      expect(EngineCommand.envApply(diagnose: false).fields, {'diagnose': false});
      expect(EngineCommand.retryEnvStep('runtime:node').fields, {'step': 'runtime:node'});
      expect(EngineCommand.skipEnvStep('runtime:rust', 'CI only').fields, {
        'step': 'runtime:rust',
        'reason': 'CI only',
      });
      expect(EngineCommand.getReadiness(n: 2).fields, {'n': 2});
      expect(EngineCommand.getEnv().cmd, 'get_env');
      expect(EngineCommand.setIsolation('host', confirm: true).fields, {'tier': 'host', 'confirm': true});
      expect(EngineCommand.envDrift().cmd, 'env_drift');
    });

    test('every environment message parses; unknown fields are ignored and optionals optional', () {
      final link = envLink();
      final plan = link.env.answer('get_env_plan', const {}, 'r1')!;
      final m = parse({...plan, 'future_field': 1}) as EnvPlanMessage;
      expect(m.req, 'r1');
      expect(m.plan!.id, 1);
      expect(m.plan!.steps.map((s) => s.id), contains('runtime:node'));
      final rust = m.plan!.step('runtime:rust')!;
      expect(rust.canAuto, isFalse);
      expect(rust.guide!.commandFor('windows'), 'winget install --id Rustlang.Rustup -e');
      expect(rust.target.want, '1.92');
      expect(m.plan!.step('connection:supabase')!.secrets, ['supabase']);
      expect(m.plan!.step('connection:supabase')!.isConnection, isTrue);
      expect(m.gate, 'awaiting');

      // A bare step: kind from the id, can_auto true, no needs.
      final bare = parse({
        'type': 'env_plan',
        'plan': {
          'id': 9,
          'steps': [
            {'id': 'mcp:github'},
          ],
        },
      }) as EnvPlanMessage;
      expect(bare.plan!.steps.single.kind, 'mcp');
      expect(bare.plan!.steps.single.canAuto, isTrue);
      expect(bare.plan!.steps.single.needs, isEmpty);
      expect(bare.plan!.isolation.tier, 'host');

      final d = parse(link.env.answer('env_detect', const {}, null)!) as EnvDetectionMessage;
      expect(d.detection.os.family, 'windows');
      expect(d.detection.tool('git')!.version, '2.47.1');
      expect(d.detection.tool('node')!.found, isFalse);
      expect(d.detection.containers.docker.running, isTrue);
      expect(d.detection.containers.wsl.distros, ['Ubuntu']);
      // Top-level detection fields work too.
      final flat = parse({
        'type': 'env_detection',
        'os': {'family': 'linux'},
        'tools': <Object>[],
      }) as EnvDetectionMessage;
      expect(flat.detection.os.family, 'linux');

      final g = parse(link.env.answer('get_env_gate', const {}, null)!) as EnvGateMessage;
      expect(g.gate.status, 'awaiting');
      expect(g.gate.plan, 1);
      expect(g.gate.secrets, ['supabase']);

      final step = parse({
        'type': 'env_step',
        'run': 'run-1',
        'plan': 1,
        'step': 'runtime:node',
        'state': 'failed',
        'attempt': 1,
        'error': 'boom',
        'diagnosis': {
          'cause': 'cut short',
          'fix': 'retry',
          'commands': [
            {'os': 'linux', 'command': 'apt install nodejs'},
          ],
          'retry': true,
          'confidence': 'medium',
        },
        'ask': 'Do it',
      }) as EnvStepMessage;
      expect(step.kind, 'runtime');
      expect(step.diagnosis!.commandFor('linux'), 'apt install nodejs');
      expect(step.ask!.text, 'Do it');
      expect(step.asState.attempts, 1);

      expect(parse({'type': 'env_applied', 'plan': 1, 'outcome': 'done', 'ready': true}), isA<EnvAppliedMessage>());
      final r = parse({
        'type': 'readiness',
        'report': {
          'n': 1,
          'plan': 1,
          'ready': true,
          'items': [
            {'requirement': 'runtime:node', 'status': 'ok', 'evidence': 'v22'},
          ],
        },
      }) as ReadinessMessage;
      expect(r.report!.items.single.met, isTrue);
      expect((parse({'type': 'readiness'}) as ReadinessMessage).report, isNull);
      final f = parse(link.env.answer('get_env', const {}, null)!) as EnvFilesMessage;
      expect(f.envToml.exists, isTrue);
      expect(f.envLock.exists, isFalse);
      expect(parse(link.env.answer('env_drift', const {}, null)!), isA<EnvDriftMessage>());
    });
  });

  group('Environment view', () {
    testWidgets('a rail entry opens the plan: steps on the canvas in lanes, with states', (tester) async {
      final (_, link) = await pumpEnv(tester);
      expect(key('env-canvas'), findsOneWidget);
      expect(key('env-minimap'), findsOneWidget);
      expect(key('env-plan-id'), findsOneWidget);
      for (final id in ['workspace', 'runtime:node', 'connection:supabase', 'mcp:supabase', 'readiness', 'lock']) {
        expect(key('env-node-$id'), findsOneWidget, reason: id);
      }
      expect(key('env-lane-connections'), findsOneWidget);
      expect(key('g3-status-awaiting'), findsWidgets);
      expect(link.sent.map((c) => c.cmd), containsAll(['get_env_plan', 'get_env_gate', 'env_detect']));

      // List mode shows the same steps as rows.
      await tester.tap(find.descendant(of: key('env-mode'), matching: find.text('Table')));
      await settle(tester);
      expect(key('env-table'), findsOneWidget);
      expect(key('env-row-runtime:rust'), findsOneWidget);
    });

    testWidgets('detection: tools with versions and where they come from, containers and WSL', (tester) async {
      await pumpEnv(tester);
      await tester.ensureVisible(key('env-detection'));
      expect(key('env-tool-git'), findsOneWidget);
      expect(find.descendant(of: key('env-tool-git'), matching: find.textContaining('2.47.1')), findsOneWidget);
      expect(key('iso-docker'), findsOneWidget);
      expect(key('iso-wsl'), findsOneWidget);
      expect(key('iso-tier-host'), findsOneWidget);
    });

    testWidgets('no plan yet: the start card plans the environment, and G3 opens', (tester) async {
      final (session, link) = await pumpEnv(tester, fake: envLink(seed: false));
      expect(key('env-start'), findsOneWidget);
      await tapKey(tester, 'env-make-plan');
      await settle(tester);
      expect(link.sent.where((c) => c.cmd == 'env_plan'), isNotEmpty);
      expect(session.env.plan?.id, 1);
      expect(key('env-gate'), findsOneWidget);
      expect(key('g3-status-awaiting'), findsWidgets);
    });

    testWidgets('no MIMAR+: the plan comes from env.toml', (tester) async {
      final link = FakeLink();
      final (session, _) = await pumpEnv(tester, fake: link);
      expect(key('env-start'), findsOneWidget);
      expect(find.textContaining('G2 hasn'), findsNothing);
      await tapKey(tester, 'env-make-plan');
      await settle(tester);
      expect(session.env.plan?.id, 1);
      expect(session.env.plan?.request, isNull);
    });

    testWidgets('G2 not approved: planning says why', (tester) async {
      final link = envLink(seed: false);
      link.assign.gate!['status'] = 'awaiting';
      await pumpEnv(tester, fake: link);
      await tapKey(tester, 'env-make-plan');
      await settle(tester);
      expect(key('env-plan-error'), findsOneWidget);
      expect(find.textContaining('G2 hasn'), findsWidgets);
    });

    testWidgets('a step panel says what it does, why, its check and the guided commands', (tester) async {
      await pumpEnv(tester);
      await pickStep(tester, 'runtime:rust');
      expect(key('env-why'), findsOneWidget);
      expect(inPanel('runtime:rust', 'MIMAR+ rev 2'), findsOneWidget);
      expect(key('command-runtime:rust-windows'), findsOneWidget);
      expect(key('command-runtime:rust-linux'), findsOneWidget);
      final cmd = tester.widget<SelectableText>(key('command-runtime:rust-windows'));
      expect(cmd.data, 'winget install --id Rustlang.Rustup -e');
      expect(Directionality.of(tester.element(key('command-runtime:rust-windows'))), TextDirection.ltr);
      String? copied;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
        if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String?;
        return null;
      });
      await tapKey(tester, 'copy-runtime:rust-windows');
      expect(copied, 'winget install --id Rustlang.Rustup -e');
      await settle(tester);
    });

    testWidgets('G3 Approve, then Start: node fails with a diagnosis, retry fixes it', (tester) async {
      final (session, link) = await pumpEnv(tester);
      link.env
        ..installed.add('rust')
        ..hasSecret = (_) => true;
      await tapKey(tester, 'g3-approve');
      await settle(tester);
      expect(lastSent(link, 'decide_env_gate'), {'decision': 'approve', 'plan': 1});
      expect(session.env.gateStatus, 'approved');
      await tapKey(tester, 'env-start-apply');
      await runOut(tester);
      expect(session.env.stateOf('workspace').state, 'done');
      expect(session.env.stateOf('runtime:node').state, 'failed');
      expect(key('env-stopped'), findsOneWidget);
      await pickStep(tester, 'runtime:node');
      expect(key('env-failure'), findsOneWidget);
      expect(inPanel('runtime:node', 'SHA-256 mismatch'), findsWidgets);
      expect(key('env-diagnosis'), findsOneWidget);
      expect(inPanel('runtime:node', 'download stopped early'), findsOneWidget);
      await tapKey(tester, 'env-retry');
      await runOut(tester);
      expect(lastSent(link, 'retry_env_step'), {'step': 'runtime:node'});
      expect(session.env.stateOf('runtime:node').state, 'done');
      expect(session.env.allSettled, isTrue);
      expect(session.env.ready, isTrue);
      expect(key('env-ready'), findsOneWidget);
      expect(key('env-readiness'), findsOneWidget);
      expect(key('readiness-ready'), findsOneWidget);
      expect(key('readiness-runtime:node'), findsOneWidget);
      expect(key('env-ready-chip'), findsOneWidget);
    });

    testWidgets('a step that needs a secret: Connections, then retry', (tester) async {
      final (session, link) = await pumpEnv(tester);
      link.env
        ..failOnce.clear()
        ..installed.add('rust');
      await tapKey(tester, 'g3-approve');
      await settle(tester);
      await tapKey(tester, 'env-start-apply');
      await runOut(tester);
      expect(session.env.stateOf('connection:supabase').state, 'needs_input');
      await pickStep(tester, 'connection:supabase');
      expect(key('env-needs-you'), findsOneWidget);
      expect(inPanel('connection:supabase', 'OS keychain'), findsWidgets);
      await tapKey(tester, 'env-open-connections');
      await settle(tester);
      expect(key('tab-view:capabilities'), findsOneWidget);
      await tapKey(tester, 'rail-env');
      await settle(tester);
      link.env.secrets.add('supabase');
      await pickStep(tester, 'connection:supabase');
      await tapKey(tester, 'env-retry');
      await runOut(tester);
      expect(session.env.stateOf('connection:supabase').state, 'done');
      expect(session.env.ready, isTrue);
    });

    testWidgets('skip a guided step with a reason; it is waived in the report', (tester) async {
      final (session, link) = await pumpEnv(tester);
      link.env
        ..failOnce.clear()
        ..secrets.add('supabase');
      await tapKey(tester, 'g3-approve');
      await settle(tester);
      await tapKey(tester, 'env-start-apply');
      await runOut(tester);
      expect(session.env.stateOf('runtime:rust').state, 'needs_input');
      await pickStep(tester, 'runtime:rust');
      await tapKey(tester, 'env-skip');
      await settle(tester);
      await type(tester, 'reason-text', 'Rust bricks run in CI');
      await tapKey(tester, 'reason-confirm');
      await settle(tester);
      expect(lastSent(link, 'skip_env_step'), {'step': 'runtime:rust', 'reason': 'Rust bricks run in CI'});
      expect(session.env.stateOf('runtime:rust').state, 'skipped');
      expect(key('env-skip-reason'), findsOneWidget);
      await tapKey(tester, 'env-start-apply');
      await runOut(tester);
      expect(session.env.ready, isTrue);
      expect(session.env.readiness!.items.firstWhere((i) => i.requirement == 'runtime:rust').status, 'waived');
    });

    testWidgets('workspace, readiness and lock cannot be skipped', (tester) async {
      final (_, link) = await pumpEnv(tester);
      for (final id in ['workspace', 'lock']) {
        await pickStep(tester, id);
        expect(tester.widget<ButtonStyleButton>(key('env-skip')).onPressed, isNull, reason: id);
      }
      expect(
        link.env.answer('skip_env_step', const {'step': 'workspace', 'reason': 'x'}, null)!['code'],
        'not_allowed',
      );
    });

    testWidgets('G3: send back needs a reason, cancel asks first', (tester) async {
      final (session, link) = await pumpEnv(tester);
      await tapKey(tester, 'g3-send-back');
      await settle(tester);
      await type(tester, 'reason-text', 'Postgres should be 16');
      await tapKey(tester, 'reason-confirm');
      await settle(tester);
      expect(lastSent(link, 'decide_env_gate')['decision'], 'send_back');
      expect(lastSent(link, 'decide_env_gate')['comment'], 'Postgres should be 16');
      expect(session.env.gateStatus, 'sent_back');
    });

    testWidgets('G3 cancel asks first', (tester) async {
      final (session, link) = await pumpEnv(tester);
      await tapKey(tester, 'g3-cancel');
      await settle(tester);
      await tapKey(tester, 'confirm-cancel-env');
      await settle(tester);
      expect(lastSent(link, 'decide_env_gate')['decision'], 'cancel');
      expect(session.env.gateStatus, 'cancelled');
    });

    testWidgets('G3 approve with changes leaves a step out; the new plan is approved', (tester) async {
      final (session, link) = await pumpEnv(tester);
      await tapKey(tester, 'g3-with-changes');
      await settle(tester);
      await pickStep(tester, 'service:postgres');
      await tapKey(tester, 'env-leave-out');
      await settle(tester);
      expect(key('staged-remove-service:postgres'), findsOneWidget);
      await tapKey(tester, 'g3-approve-edits');
      await settle(tester);
      expect(lastSent(link, 'decide_env_gate'), {
        'decision': 'approve_with_edits',
        'edits': {
          'remove': ['service:postgres'],
        },
        'plan': 1,
      });
      await settle(tester);
      expect(session.env.plan!.id, 2);
      expect(session.env.plan!.step('service:postgres'), isNull);
      expect(session.env.gateStatus, 'approved');
    });

    testWidgets('an agent cannot decide G3: the refusal is shown', (tester) async {
      final (session, link) = await pumpEnv(tester);
      link.env.agentDecider = true;
      await tapKey(tester, 'g3-approve');
      await settle(tester);
      expect(session.env.gateNotAllowed, isTrue);
      expect(find.text('NASAQ refused this decision'), findsOneWidget);
      expect(session.env.gateStatus, 'awaiting');
    });

    testWidgets('Docker absent with a container tier: Approve is blocked and the options are offered', (tester) async {
      final (session, link) = await pumpEnv(tester, fake: envLink(docker: false, container: true));
      expect(session.env.blocked, isNotEmpty);
      expect(key('g3-blocked'), findsOneWidget);
      expect(tester.widget<ButtonStyleButton>(key('g3-approve')).onPressed, isNull);
      await tester.ensureVisible(key('env-options'));
      expect(key('env-option-guide'), findsOneWidget);
      expect(key('env-option-switch_to_host'), findsOneWidget);
      expect(key('env-option-cancel'), findsOneWidget);
      expect(key('iso-tier-container'), findsOneWidget);
      // Switching to the host tier is never silent: it asks, then sends confirm.
      await tapKey(tester, 'env-option-switch_to_host-run');
      await settle(tester);
      expect(key('confirm-switch-host'), findsOneWidget);
      await tapKey(tester, 'confirm-switch-host');
      await settle(tester);
      expect(lastSent(link, 'set_isolation'), {'tier': 'host', 'confirm': true});
      await settle(tester);
      expect(session.env.isolation.tier, 'host');
      expect(session.env.plan!.id, 2, reason: 'it plans again on the host tier');
      // Postgres still needs Docker, so G3 still waits for it.
      expect(session.env.blocked.single, contains('postgres'));
    });

    testWidgets('an apply that stopped mid-step resumes from the journal', (tester) async {
      final link = envLink(seed: false);
      link.env.seedInterrupted();
      final (session, _) = await pumpEnv(tester, fake: link);
      expect(session.env.interrupted?.id, 'runtime:node');
      expect(key('env-interrupted'), findsOneWidget);
      expect(find.text('Resume setup'), findsOneWidget);
      await tapKey(tester, 'env-start-apply');
      await runOut(tester);
      expect(lastSent(link, 'env_apply'), isNotNull);
      expect(session.env.stateOf('workspace').attempts, 1, reason: 'done steps are not run again');
      expect(session.env.stateOf('runtime:node').attempts, 2);
    });

    testWidgets('a running step shows its live output tail', (tester) async {
      final (session, link) = await pumpEnv(tester);
      link.env.runGate = Completer<void>();
      await tapKey(tester, 'g3-approve');
      await settle(tester);
      await tapKey(tester, 'env-start-apply');
      await settle(tester);
      expect(session.env.applying, isTrue);
      expect(session.env.stateOf('workspace').state, 'running');
      expect(key('env-progress'), findsOneWidget);
      await pickStep(tester, 'workspace');
      expect(key('env-live'), findsOneWidget);
      link.env.runGate!.complete();
      await runOut(tester);
      expect(session.env.applying, isFalse);
    });

    testWidgets('Stop ends the run after its current step; Resume goes on from the next', (tester) async {
      final (session, link) = await pumpEnv(tester);
      link.env.runGate = Completer<void>();
      await tapKey(tester, 'g3-approve');
      await settle(tester);
      await tapKey(tester, 'env-start-apply');
      await settle(tester);
      expect(session.env.applying, isTrue);
      await tapKey(tester, 'env-stop');
      await settle(tester);
      expect(link.sent.where((c) => c.cmd == 'env_stop'), hasLength(1));
      expect(find.text('Stopping after this step…'), findsOneWidget);
      link.env.runGate!.complete();
      await runOut(tester);
      expect(session.env.applying, isFalse);
      expect(session.env.stateOf('workspace').state, 'done', reason: 'the step it was on finishes');
      expect(key('env-stop'), findsNothing);
      expect(key('env-paused'), findsOneWidget);
      expect(find.text('Resume setup'), findsOneWidget);
      link.env.runGate = null;
      await tapKey(tester, 'env-start-apply');
      await runOut(tester);
      expect(key('env-paused'), findsNothing);
      expect(link.sent.where((c) => c.cmd == 'env_apply'), hasLength(2));
    });

    testWidgets('Start before G3 is approved says it waits for G3', (tester) async {
      final (session, link) = await pumpEnv(tester);
      final r = await session.env.start();
      await settle(tester);
      expect(r, isNull);
      expect(session.env.waitsForGate, isTrue);
      expect(link.sent.where((c) => c.cmd == 'env_apply'), isNotEmpty);
    });

    testWidgets('environment files open in a dialog', (tester) async {
      await pumpEnv(tester);
      await tapKey(tester, 'env-files');
      await settle(tester);
      expect(key('env-file-toml'), findsOneWidget);
      expect(find.textContaining('tier = "host"'), findsOneWidget);
    });
  });

  group('elsewhere', () {
    testWidgets('the board shows the init stage, the environment node and the G3 pill', (tester) async {
      final (_, _) = await pumpEnv(tester, open: false);
      await settle(tester);
      expect(key('stage-init'), findsOneWidget);
      expect(key('node-env:summary'), findsOneWidget);
      expect(key('board-g3'), findsOneWidget);
      await tester.tap(key('node-env:summary'));
      await settle(tester);
      expect(key('env-canvas'), findsOneWidget);
    });

    testWidgets('the approved G2 card opens the environment', (tester) async {
      final (_, _) = await pumpEnv(tester, open: false);
      await tapKey(tester, 'rail-assign');
      await settle(tester);
      await tapKey(tester, 'g2-open-env');
      await settle(tester);
      expect(key('env-canvas'), findsOneWidget);
    });

    testWidgets('a G3 notice opens the environment', (tester) async {
      final (session, link) = await pumpEnv(tester, fake: envLink(seed: false), open: false);
      link.env.seed();
      link.emitJson({
        'type': 'event',
        'event': {
          'seq': 999,
          'kind': 'gate.opened',
          'data': {'gate': 'G3', 'request': 'REQ-0001', 'env_plan': 1},
          'unix': 1766300000,
        },
      });
      await settle(tester);
      await session.env.loadGate();
      await settle(tester);
      expect(find.textContaining('waits for you at G3'), findsOneWidget);
      await tester.tap(find.text('Review environment'));
      await settle(tester);
      expect(key('env-canvas'), findsOneWidget);
    });
  });

  group('Arabic', () {
    testWidgets('right to left, ids and commands stay left to right, no overflow', (tester) async {
      await pumpEnv(tester, language: Language.ar);
      expect(find.text('البيئة'), findsWidgets);
      expect(Directionality.of(tester.element(find.text('البوابة G3: اعتماد خطة البيئة'))), TextDirection.rtl);
      expect(Directionality.of(tester.element(key('env-card-runtime:node'))), TextDirection.ltr);
      await pickStep(tester, 'runtime:rust');
      expect(Directionality.of(tester.element(key('command-runtime:rust-linux'))), TextDirection.ltr);
      expect(tester.takeException(), isNull);
    });

    testWidgets('narrow window: the panel goes under the canvas without overflow', (tester) async {
      await pumpEnv(tester, size: const Size(1100, 1400), language: Language.ar);
      await pickStep(tester, 'connection:supabase');
      expect(tester.takeException(), isNull);
    });

    testWidgets('Docker absent in Arabic: the options read right to left', (tester) async {
      await pumpEnv(tester, language: Language.ar, fake: envLink(docker: false, container: true));
      await tester.ensureVisible(key('env-options'));
      expect(Directionality.of(tester.element(key('env-option-guide'))), TextDirection.rtl);
      expect(tester.takeException(), isNull);
    });
  });
}
