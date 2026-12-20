import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/engine_link.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

void main() {
  group('parse', () {
    test('ready from the protocol example', () {
      final m = EngineMessage.parseLine(
        r'{"type":"ready","protocol":1,"version":"0.2.0","cwd":"C:\\Users\\me\\NasaqProjects\\shop","project":"shop-1a2b3c4d","provider":"anthropic","model":"claude-sonnet-5-5","mode":"ask","modes":["plan","ask","auto","bypass"],"conversation":"1a29-f6d6","connected":true}',
      );
      expect(m, isA<ReadyMessage>());
      final r = m as ReadyMessage;
      expect(r.protocol, 1);
      expect(r.cwd, r'C:\Users\me\NasaqProjects\shop');
      expect(r.modes, ['plan', 'ask', 'auto', 'bypass']);
      expect(r.connected, isTrue);
      expect(r.conversation, '1a29-f6d6');
    });

    test('ready without a provider', () {
      final r = EngineMessage.fromJson({
        'type': 'ready',
        'protocol': 1,
        'provider': null,
        'connected': false,
      }) as ReadyMessage;
      expect(r.provider, isNull);
      expect(r.connected, isFalse);
      expect(r.mode, 'ask');
    });

    test('streaming and tool messages', () {
      expect((EngineMessage.parseLine('{"type":"text","text":"I\'ll "}') as TextMessage).text, "I'll ");
      final s = EngineMessage.parseLine(
        '{"type":"tool_start","id":"t1","tool":"fs_write","subject":"README.md"}',
      ) as ToolStart;
      expect((s.id, s.tool, s.subject), ('t1', 'fs_write', 'README.md'));
      final e =
          EngineMessage.parseLine('{"type":"tool_end","id":"t1","tool":"fs_write","ok":false,"output":"x"}') as ToolEnd;
      expect(e.ok, isFalse);
      expect(e.output, 'x');
    });

    test('approval, todos, usage, retry, finished', () {
      final a = EngineMessage.parseLine(
        '{"type":"approval","id":"a1","tool":"fs_write","subject":"README.md","reason":"writes a file"}',
      ) as ApprovalMessage;
      expect(a.reason, 'writes a file');
      final t = EngineMessage.parseLine(
        '{"type":"todos","todos":[{"content":"a","status":"in_progress"},{"content":"b"}]}',
      ) as TodosMessage;
      expect(t.todos.map((e) => e.status), ['in_progress', 'pending']);
      final u = EngineMessage.parseLine('{"type":"usage","input_tokens":2410,"output_tokens":180}') as UsageMessage;
      expect(u.inputTokens, 2410);
      final r = EngineMessage.parseLine('{"type":"retry","attempt":2,"wait_secs":4,"error":"429"}') as RetryMessage;
      expect(r.waitSecs, 4);
      final f = EngineMessage.parseLine(
        '{"type":"request_finished","outcome":"failed","error":"boom","input_tokens":1,"output_tokens":2,"ms":5300}',
      ) as RequestFinished;
      expect((f.outcome, f.error, f.ms), ('failed', 'boom', 5300));
    });

    test('list replies keep req', () {
      final c = EngineMessage.parseLine(
        '{"type":"conversations","req":"d1","items":[{"id":"x","title":"T","updated_unix":5,"requests":3}]}',
      );
      expect(c.req, 'd1');
      expect((c as ConversationsMessage).items.single.requests, 3);
      final p = EngineMessage.parseLine(
        '{"type":"providers","req":"d2","items":[{"name":"anthropic","kind":"anthropic","default_model":"m","is_default":true}]}',
      ) as ProvidersMessage;
      expect(p.items.single.isDefault, isTrue);
      final m = EngineMessage.parseLine(
        '{"type":"models","req":"d3","provider":"anthropic","items":["a","b"]}',
      ) as ModelsMessage;
      expect(m.items, ['a', 'b']);
      final k = EngineMessage.parseLine(
        '{"type":"skills","req":"d4","items":[{"name":"n","hirfa":"h","description":"d","source":"s"}]}',
      ) as SkillsMessage;
      expect(k.items.single.hirfa, 'h');
      final ev = EngineMessage.parseLine(
        '{"type":"events","req":"d5","items":[{"seq":7,"ts_ms":1,"schema":1,"kind":"tool.finished","project":"p","payload":{"ok":true}}]}',
      ) as EventsMessage;
      expect(ev.items.single.seq, 7);
      expect(ev.items.single.payload['ok'], isTrue);
    });

    test('history', () {
      final h = EngineMessage.parseLine(
        '{"type":"history","conversation":"c","messages":[{"role":"user","text":"hi"},{"role":"assistant","text":"done","tools":[{"tool":"fs_read","subject":"a","ok":false}]}]}',
      ) as HistoryMessage;
      expect(h.messages, hasLength(2));
      expect(h.messages.last.tools.single.ok, isFalse);
    });

    test('ok, error and unknown types; unknown fields ignored', () {
      expect(EngineMessage.parseLine('{"type":"ok","req":"d9","extra":1}').req, 'd9');
      final e = EngineMessage.parseLine('{"type":"error","message":"busy: a request is running"}') as ErrorMessage;
      expect(e.req, isNull);
      expect(EngineMessage.parseLine('{"type":"canvas_node","x":1}'), isA<UnknownMessage>());
    });

    test('bad lines throw FormatException', () {
      expect(() => EngineMessage.parseLine('not json'), throwsFormatException);
      expect(() => EngineMessage.parseLine('[1]'), throwsFormatException);
      expect(() => EngineMessage.parseLine('{"no":"type"}'), throwsFormatException);
    });
  });

  group('encode', () {
    Map<String, dynamic> j(EngineCommand c, {String? req}) => jsonDecode(c.encode(req: req)) as Map<String, dynamic>;

    test('commands carry cmd, fields and req', () {
      expect(j(EngineCommand.send('add a README'), req: 'd1'), {'cmd': 'send', 'text': 'add a README', 'req': 'd1'});
      expect(j(EngineCommand.stop()), {'cmd': 'stop'});
      expect(j(EngineCommand.setMode('auto')), {'cmd': 'set_mode', 'mode': 'auto'});
      expect(j(EngineCommand.events(after: 12)), {'cmd': 'events', 'after': 12, 'limit': 200});
      expect(j(EngineCommand.resume('x')), {'cmd': 'resume', 'id': 'x'});
    });

    test('optional fields are left out', () {
      expect(j(EngineCommand.setModel('m')), {'cmd': 'set_model', 'model': 'm'});
      expect(j(EngineCommand.listModels()), {'cmd': 'list_models'});
      expect(j(EngineCommand.addProvider('sk-1')), {'cmd': 'add_provider', 'key': 'sk-1'});
      expect(j(EngineCommand.addProvider('sk-1', provider: 'openai')), {
        'cmd': 'add_provider',
        'key': 'sk-1',
        'provider': 'openai',
      });
    });

    test('approve sends feedback only with deny', () {
      expect(j(EngineCommand.approve('a1', ApprovalDecision.once, feedback: 'x')), {
        'cmd': 'approve',
        'id': 'a1',
        'decision': 'once',
      });
      expect(j(EngineCommand.approve('a1', ApprovalDecision.deny, feedback: ' use docs/ ')), {
        'cmd': 'approve',
        'id': 'a1',
        'decision': 'deny',
        'feedback': 'use docs/',
      });
      expect(j(EngineCommand.approve('a1', ApprovalDecision.deny, feedback: '  ')), {
        'cmd': 'approve',
        'id': 'a1',
        'decision': 'deny',
      });
    });

    test('one line each', () {
      expect(EngineCommand.send('two\nlines').encode(), isNot(contains('\n')));
    });
  });

  group('ReplyRouter', () {
    test('matches replies by req', () async {
      final r = ReplyRouter();
      final (a, fa) = r.open(const Duration(seconds: 1));
      final (b, fb) = r.open(const Duration(seconds: 1));
      expect(a, isNot(b));
      r.route(OkMessage(b));
      r.route(const ErrorMessage(message: 'no req'));
      r.route(ErrorMessage(req: a, message: 'bad'));
      expect(await fb, isA<OkMessage>());
      expect((await fa as ErrorMessage).message, 'bad');
    });

    test('fails open requests when the engine is gone', () async {
      final r = ReplyRouter();
      final (_, f) = r.open(const Duration(seconds: 1));
      r.failAll('gone');
      expect((await f as ErrorMessage).message, 'gone');
    });
  });
}
