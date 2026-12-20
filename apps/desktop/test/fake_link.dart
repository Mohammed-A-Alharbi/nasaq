import 'dart:async';

import 'package:nasaq_desktop/engine/engine_link.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

/// An engine link for tests: push messages with [emit], read what the app sent in [sent].
class FakeLink implements EngineLink {
  final _controller = StreamController<EngineMessage>.broadcast();
  final _exit = Completer<EngineExit>();
  final sent = <EngineCommand>[];

  /// Reply given to [request]; default `ok`.
  EngineMessage Function(EngineCommand c, String req) reply = (c, req) => OkMessage(req);

  void emit(EngineMessage m) => _controller.add(m);
  void emitJson(Map<String, dynamic> j) => emit(EngineMessage.fromJson(j));
  void crash(int code, List<String> tail) => _exit.complete(EngineExit(code: code, stderrTail: tail));

  @override
  Stream<EngineMessage> get messages => _controller.stream;

  @override
  void send(EngineCommand command, {String? req}) => sent.add(command);

  int _n = 0;

  @override
  Future<EngineMessage> request(EngineCommand command, {Duration timeout = const Duration(seconds: 30)}) async {
    sent.add(command);
    final r = reply(command, 't${++_n}');
    scheduleMicrotask(() => emit(r));
    return r;
  }

  @override
  Future<EngineExit> get exited => _exit.future;

  @override
  Future<void> close() async {}
}

/// A ready message with sensible defaults.
ReadyMessage readyMessage({bool connected = true, String mode = 'ask'}) => EngineMessage.fromJson({
  'type': 'ready',
  'protocol': 1,
  'version': '0.2.0',
  'cwd': '/tmp/shop',
  'project': 'shop-1a2b',
  'provider': 'anthropic',
  'model': 'claude-sonnet-5-5',
  'mode': mode,
  'modes': ['plan', 'ask', 'auto', 'bypass'],
  'conversation': 'c1',
  'connected': connected,
}) as ReadyMessage;
