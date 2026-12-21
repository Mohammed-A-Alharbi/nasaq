import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/engine_link.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/chat_items.dart';
import 'package:nasaq_desktop/state/workspace_session.dart';

import 'fake_link.dart';

Future<(WorkspaceSession, FakeLink)> started({bool connected = true}) async {
  final link = FakeLink();
  final s = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => link);
  await s.start();
  link.emit(readyMessage(connected: connected));
  await pumpEvents();
  return (s, link);
}

Future<void> pumpEvents() => Future<void>.delayed(Duration.zero);

void main() {
  test('ready sets the engine state and asks for conversations', () async {
    final (s, link) = await started();
    expect(s.status, EngineStatus.running);
    expect(s.model, 'claude-sonnet-5-5');
    expect(s.connected, isTrue);
    expect(s.workState, WorkState.idle);
    expect(link.sent.map((c) => c.cmd), contains('list_conversations'));
  });

  test('a request: text streams into one answer, tools split it, footer at the end', () async {
    final (s, _) = await started();
    s
      ..apply(const RequestStarted(conversation: 'c1', text: 'add a README'))
      ..apply(const TextMessage("I'll "))
      ..apply(const TextMessage('create it.'))
      ..apply(const ToolStart(id: 't1', tool: 'fs_write', subject: 'README.md'));
    expect(s.busy, isTrue);
    expect(s.workState, WorkState.working);
    expect(s.activity, 'fs_write README.md');
    s
      ..apply(const ToolEnd(id: 't1', tool: 'fs_write', ok: true, output: 'Created README.md'))
      ..apply(const TextMessage('Done.'))
      ..apply(const RequestFinished(outcome: 'completed', inputTokens: 2400, outputTokens: 180, ms: 12000));
    expect(s.items.map((i) => i.runtimeType), [UserItem, AnswerItem, ToolItem, AnswerItem, FooterItem]);
    expect((s.items[1] as AnswerItem).text, "I'll create it.");
    final tool = s.items[2] as ToolItem;
    expect(tool.ok, isTrue);
    expect(tool.output, 'Created README.md');
    expect(s.busy, isFalse);
    expect(s.workState, WorkState.idle);
  });

  test('todos update in place within a request', () async {
    final (s, _) = await started();
    s.apply(const RequestStarted(conversation: 'c1', text: 'x'));
    s.apply(const TodosMessage([Todo(content: 'a', status: 'in_progress')]));
    s.apply(const TodosMessage([Todo(content: 'a', status: 'completed')]));
    expect(s.items.whereType<TodosItem>(), hasLength(1));
    expect(s.items.whereType<TodosItem>().single.todos.single.status, 'completed');
    s.apply(const RequestStarted(conversation: 'c1', text: 'y'));
    s.apply(const TodosMessage([Todo(content: 'b', status: 'pending')]));
    expect(s.items.whereType<TodosItem>(), hasLength(2));
  });

  test('an approval makes the state "needs you" until answered', () async {
    final (s, link) = await started();
    s.apply(const RequestStarted(conversation: 'c1', text: 'x'));
    s.apply(const ApprovalMessage(id: 'a1', tool: 'fs_write', subject: 'README.md', reason: 'writes a file'));
    expect(s.workState, WorkState.needsYou);
    final item = s.pendingApproval!;
    s.answer(item, ApprovalDecision.deny, feedback: 'write docs/README.md instead');
    expect(s.workState, WorkState.working);
    final sent = link.sent.last;
    expect(sent.cmd, 'approve');
    expect(sent.fields, {'id': 'a1', 'decision': 'deny', 'feedback': 'write docs/README.md instead'});
    s.answer(item, ApprovalDecision.once);
    expect(link.sent.where((c) => c.cmd == 'approve'), hasLength(1), reason: 'answered once only');
  });

  test('a failed request shows the failed state', () async {
    final (s, _) = await started();
    s.apply(const RequestStarted(conversation: 'c1', text: 'x'));
    s.apply(const RequestFinished(outcome: 'failed', error: 'boom', inputTokens: 0, outputTokens: 0, ms: 10));
    expect(s.workState, WorkState.failed);
    s.apply(const RequestStarted(conversation: 'c1', text: 'again'));
    expect(s.workState, WorkState.working);
  });

  test('sending while busy queues the text until it starts', () async {
    final (s, link) = await started();
    s.apply(const StateMessage(mode: 'ask', busy: true));
    s.sendText('  next one  ');
    expect(s.queued, ['next one']);
    expect(link.sent.last.fields['text'], 'next one');
    s.apply(const RequestStarted(conversation: 'c1', text: 'next one'));
    expect(s.queued, isEmpty);
  });

  test('history replaces the conversation', () async {
    final (s, _) = await started();
    s.apply(const RequestStarted(conversation: 'c1', text: 'old'));
    s.apply(
      const HistoryMessage(
        conversation: 'c2',
        messages: [
          HistoryEntry(role: 'user', text: 'add a README', tools: []),
          HistoryEntry(
            role: 'assistant',
            text: 'Done',
            tools: [HistoryTool(tool: 'fs_write', subject: 'README.md', ok: true)],
          ),
        ],
      ),
    );
    expect(s.conversation, 'c2');
    expect(s.items.map((i) => i.runtimeType), [UserItem, ToolItem, AnswerItem]);
  });

  test('events are appended once each, by seq', () async {
    final (s, _) = await started();
    EventRecord ev(int seq) => EventRecord(seq: seq, tsMs: 0, kind: 'k', payload: const {});
    s.apply(EventsMessage(items: [ev(1), ev(2)]));
    s.apply(EventsMessage(items: [ev(2), ev(3)]));
    expect(s.events.map((e) => e.seq), [1, 2, 3]);
  });

  test('errors without req become notices; errors with req do not', () async {
    final (s, _) = await started();
    s.apply(const ErrorMessage(message: 'could not save the conversation'));
    s.apply(const ErrorMessage(req: 'd1', message: 'busy: a request is running'));
    expect(s.items.whereType<NoticeItem>().map((n) => n.message), ['could not save the conversation']);
  });

  test('Shift+Tab cycles ask → auto → plan → ask; bypass goes to ask', () {
    expect(nextMode('ask'), 'auto');
    expect(nextMode('auto'), 'plan');
    expect(nextMode('plan'), 'ask');
    expect(nextMode('bypass'), 'ask');
  });

  test('onboarding: not connected until a key is added and the model step is done', () async {
    final (s, _) = await started(connected: false);
    expect(s.needsOnboarding, isTrue);
    expect(await s.addProvider('sk-test-123'), isNull);
    s.choosingModel = true;
    expect(s.needsOnboarding, isTrue);
    s.finishOnboarding();
    expect(s.needsOnboarding, isFalse);
  });

  test('add_provider errors are returned', () async {
    final (s, link) = await started(connected: false);
    link.reply = (c, req) => ErrorMessage(req: req, message: 'key refused');
    expect(await s.addProvider('bad'), 'key refused');
    expect(s.connected, isFalse);
  });

  test('the engine exiting shows its exit and stderr', () async {
    final (s, link) = await started();
    link.crash(3, ['error: database locked']);
    await pumpEvents();
    expect(s.status, EngineStatus.exited);
    expect(s.exit!.code, 3);
    expect(s.exit!.stderrTail, ['error: database locked']);
    expect(s.workState, WorkState.failed);
  });

  test('a start failure is reported, not thrown', () async {
    final s = WorkspaceSession(
      projectName: 'x',
      projectPath: '/x',
      connect: () async => throw const EngineStartFailure(EngineExit(startError: 'not found', stderrTail: [])),
    );
    await s.start();
    expect(s.status, EngineStatus.exited);
    expect(s.exit!.startError, 'not found');
  });

  group('stages', () {
    test('a run folds started, progress and finished into the stage', () async {
      final (s, link) = await started();
      final alerts = <WorkspaceAlert>[];
      s.alerts.listen(alerts.add);
      s.refreshStages();
      await pumpEvents();
      expect(s.stages!.map((x) => x.id), ['dummy', 'intake', 'plan', 'assign', 'init']);

      expect(await s.runStage('dummy'), isNull);
      expect(link.sent.last.cmd, 'run_stage');
      expect(link.sent.last.fields['stage'], 'dummy');
      expect(s.stageRunning, isTrue, reason: 'the ok with run marks it running before stage_started');

      link.emitJson({'type': 'stage_started', 'run': 'run-1', 'stage': 'dummy'});
      link.emitJson({
        'type': 'stage_progress',
        'run': 'run-1',
        'stage': 'dummy',
        'step': 2,
        'total': 4,
        'message': 'x',
      });
      await pumpEvents();
      final r = s.stageRuns['dummy']!;
      expect((r.status, r.step, r.total, r.message), (StageStatus.running, 2, 4, 'x'));

      link.emitJson({
        'type': 'stage_finished',
        'run': 'run-1',
        'stage': 'dummy',
        'outcome': 'done',
        'artifacts': ['.nasaq/runs/run-1/dummy.json'],
      });
      await pumpEvents();
      expect(s.stageRuns['dummy']!.status, StageStatus.done);
      expect(s.stageRuns['dummy']!.artifacts, ['.nasaq/runs/run-1/dummy.json']);
      expect(s.stageRunning, isFalse);
      final a = alerts.whereType<StageAlert>().single;
      expect((a.stage, a.title, a.status), ('dummy', 'Test stage', StageStatus.done));
    });

    test('outcomes map to statuses; a new run replaces the last one', () {
      expect(stageStatusOf('done'), StageStatus.done);
      expect(stageStatusOf('needs_input'), StageStatus.needsInput);
      expect(stageStatusOf('send_back'), StageStatus.sendBack);
      expect(stageStatusOf('failed'), StageStatus.failed);
      expect(stageStatusOf('something new'), StageStatus.failed);
    });

    test('needs_input keeps its questions; a later run starts fresh', () async {
      final (s, _) = await started();
      s.apply(const StageFinished(run: 'r1', stage: 'dummy', outcome: 'needs_input', questions: ['Which folder?']));
      expect(s.stageRuns['dummy']!.questions, ['Which folder?']);
      s.apply(const StageStarted(run: 'r2', stage: 'dummy'));
      expect(s.stageRuns['dummy']!.run, 'r2');
      expect(s.stageRuns['dummy']!.questions, isEmpty);
    });

    test('run_stage errors are returned and shown', () async {
      final (s, _) = await started();
      final notices = <String>[];
      s.notices.listen(notices.add);
      expect(await s.runStage('plan'), 'plan is not built yet');
      await pumpEvents();
      expect(notices, ['plan is not built yet']);
      expect(s.stageRuns, isEmpty);
    });

    test('the engine exiting fails a running stage', () async {
      final (s, link) = await started();
      s.apply(const StageStarted(run: 'r1', stage: 'dummy'));
      link.crash(1, const []);
      await pumpEvents();
      expect(s.stageRuns['dummy']!.status, StageStatus.failed);
      expect(s.stageRuns['dummy']!.error, 'The engine stopped.');
    });
  });

  group('live events', () {
    test('history with events, then subscribe_events after the last seq; pushed events append', () async {
      final (s, link) = await started();
      link.record('request.started');
      link.record('tool.finished');
      await s.watchEvents();
      await pumpEvents();
      final cmds = link.sent.map((c) => c.cmd).toList();
      expect(cmds.sublist(cmds.indexOf('events')), ['events', 'subscribe_events']);
      expect(link.sent.last.fields['after'], 2);
      expect(s.eventsLive, isTrue);
      expect(s.events.map((e) => e.seq), [1, 2]);

      link.record('stage.started', {'stage': 'dummy'});
      await pumpEvents();
      expect(s.events.map((e) => e.kind).last, 'stage.started');

      s.unwatchEvents();
      expect(link.sent.last.cmd, 'unsubscribe_events');
      expect(s.eventsLive, isFalse);
      await pumpEvents();
      link.record('tool.started');
      await pumpEvents();
      expect(s.events, hasLength(3), reason: 'nothing is pushed after unsubscribing');
    });

    test('long histories are fetched page by page', () async {
      final (s, link) = await started();
      for (var i = 0; i < 450; i++) {
        link.record('tool.finished');
      }
      await s.watchEvents();
      expect(link.sent.where((c) => c.cmd == 'events').map((c) => c.fields['after']), [0, 200, 400]);
      expect(s.events, hasLength(450));
    });

    test('a restarted engine is subscribed again once ready; the old one is let go', () async {
      final first = FakeLink();
      final second = FakeLink();
      final links = [first, second];
      final s = WorkspaceSession(projectName: 'shop', projectPath: '/tmp/shop', connect: () async => links.removeAt(0));
      await s.start();
      first.emit(readyMessage());
      await pumpEvents();
      await s.watchEvents();
      expect(s.eventsLive, isTrue);

      await s.start();
      expect(first.sent.last.cmd, 'unsubscribe_events');
      expect(s.eventsLive, isFalse);
      second.emit(readyMessage());
      await pumpEvents();
      await pumpEvents();
      expect(second.sent.map((c) => c.cmd), containsAllInOrder(['events', 'subscribe_events']));
      expect(s.eventsLive, isTrue);
    });
  });

  group('layout', () {
    test('moves are saved once, after a pause', () async {
      final (s, link) = await started();
      s.loadLayout();
      await pumpEvents();
      expect(s.layout, isNotNull);

      s.moveNode('dummy', const NodePosition(100, 50));
      s.moveNode('dummy', const NodePosition(120, 60));
      s.setViewport(const CanvasViewport(x: -10, y: 0, zoom: 1.2));
      await Future<void>.delayed(const Duration(milliseconds: 300));
      expect(link.sent.where((c) => c.cmd == 'save_layout'), isEmpty);
      await Future<void>.delayed(WorkspaceSession.layoutSaveDelay);
      final saves = link.sent.where((c) => c.cmd == 'save_layout').toList();
      expect(saves, hasLength(1));
      final saved = CanvasLayout.fromJson((saves.single.fields['layout'] as Map).cast<String, dynamic>());
      expect(saved.nodes['dummy'], const NodePosition(120, 60));
      expect(saved.viewport.zoom, 1.2);
    });

    test('a layout reply does not undo a move waiting to be saved', () async {
      final (s, link) = await started();
      s.moveNode('dummy', const NodePosition(300, 40));
      s.apply(const LayoutMessage(layout: CanvasLayout()));
      expect(s.layout!.nodes['dummy'], const NodePosition(300, 40));
      s.saveLayoutNow();
      expect(link.sent.last.cmd, 'save_layout');
      s.saveLayoutNow();
      expect(link.sent.where((c) => c.cmd == 'save_layout'), hasLength(1), reason: 'nothing left to save');
    });
  });

  group('rules', () {
    test('read_rule returns the text; write_rule saves and refreshes the list', () async {
      final (s, link) = await started();
      link.files['NASAQ.md'] = '# Rules\n';
      final (rule, err) = await s.readRule('NASAQ.md');
      expect(err, isNull);
      expect(rule!.text, '# Rules\n');
      expect(await s.writeRule('NASAQ.md', text: '# New\n'), isNull);
      expect(link.files['NASAQ.md'], '# New\n');
      expect(link.sent.reversed.take(2).map((c) => c.cmd), containsAll(['list_rules', 'get_settings']));
    });

    test('write_rule returns the policy problem', () async {
      final (s, link) = await started();
      link.policyProblem = (t) => 'line 2: unknown table [[alow]]';
      expect(await s.writeRule('.nasaq/policy.toml', text: '[[alow]]'), 'line 2: unknown table [[alow]]');
      expect(link.files, isEmpty);
    });
  });

  group('settings in two layers', () {
    test('get_settings fills settings; set_setting refreshes them', () async {
      final (s, link) = await started();
      await s.refreshSettings();
      expect(s.settings!['provider']!.effective, 'anthropic');
      expect(s.settings!['mode']!.projectSets, isFalse);
      expect(await s.setSetting('mode', scope: 'project', value: 'plan'), isNull);
      expect(s.settings!['mode']!.projectValue, 'plan');
      expect(s.settings!['mode']!.projectSets, isTrue);
      expect(await s.setSetting('mode', scope: 'project', value: null), isNull);
      expect(s.settings!['mode']!.projectSets, isFalse, reason: 'null goes back to the default');
      expect(link.log.map((e) => e['kind']), contains('setting.changed'));
    });

    test('a project setting outside a project returns the engine error', () async {
      final (s, link) = await started();
      link.isProject = false;
      final err = await s.setSetting('provider', scope: 'project', value: 'anthropic');
      expect(err, contains("isn't a project yet"));
    });

    test('the default provider refreshes the providers too', () async {
      final (s, link) = await started();
      link.sent.clear();
      await s.setSetting('provider', scope: 'default', value: 'openai');
      await pumpEvents();
      expect(link.sent.map((c) => c.cmd), containsAll(['set_setting', 'get_settings', 'list_providers']));
    });

    test('remove_provider forgets its models and returns errors', () async {
      final (s, link) = await started();
      s.modelsByProvider['openai'] = const [];
      expect(await s.removeProvider('openai'), isNull);
      expect(s.modelsByProvider.containsKey('openai'), isFalse);
      expect(link.providerModels.containsKey('openai'), isFalse);
      expect(await s.removeProvider('nope'), 'no provider named `nope`');
    });
  });

  group('rules in two layers', () {
    test('delete_rule removes a project file and refreshes', () async {
      final (s, link) = await started();
      link.files['NASAQ.md'] = 'x';
      expect(await s.deleteRule('NASAQ.md'), isNull);
      expect(link.files, isEmpty);
      expect(link.sent.last.cmd, anyOf('list_rules', 'get_settings'));
      expect(await s.deleteRule('.nasaq/project.toml'), contains('managed by NASAQ'));
    });

    test('Customise from defaults needs a default', () async {
      final (s, link) = await started();
      expect(await s.writeRule('NASAQ.md', create: true, fromDefault: true), 'you have no default NASAQ.md yet');
      link.defaultFiles['NASAQ.md'] = '# mine\n';
      expect(await s.writeRule('NASAQ.md', create: true, fromDefault: true), isNull);
      expect(link.files['NASAQ.md'], '# mine\n');
      final (rule, _) = await s.readRule('NASAQ.md', scope: 'default');
      expect(rule!.scope, 'default');
    });
  });

  group('files', () {
    test('list_dir, read_file and open_path go through the engine', () async {
      final (s, link) = await started();
      final (dir, _) = await s.listDir('src');
      expect(dir!.items.map((e) => e.path), ['src/lib', 'src/main.rs']);
      final (file, _) = await s.readFile('src/main.rs', maxBytes: 2048);
      expect(file!.kind, FileKind.text);
      expect(link.sent.last.fields['max_bytes'], 2048);
      final (_, err) = await s.readFile('../x');
      expect(err, isNotNull);
      expect(await s.openPath('doc.pdf'), isNull);
      expect(await s.openPath('src', reveal: true), isNull);
      expect(link.opened, ['doc.pdf', 'reveal:src']);
    });
  });
}
