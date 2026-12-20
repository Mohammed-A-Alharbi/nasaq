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
}
