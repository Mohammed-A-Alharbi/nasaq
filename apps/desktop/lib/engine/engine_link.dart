import 'dart:async';

import 'protocol.dart';

/// A live connection to one engine: messages in, commands out.
///
/// [EngineProcess] is the real one; tests use a fake.
abstract class EngineLink {
  /// Every message from the engine, in order.
  Stream<EngineMessage> get messages;

  /// Sends a command without waiting for a reply.
  void send(EngineCommand command, {String? req});

  /// Sends a command with a fresh `req` and completes with the reply that echoes it
  /// (a list reply, `ok` or `error`).
  Future<EngineMessage> request(EngineCommand command, {Duration timeout = const Duration(seconds: 30)});

  /// Completes when the engine is gone.
  Future<EngineExit> get exited;

  /// Asks the engine to save and exit, then lets go of it.
  Future<void> close();
}

/// Why the engine stopped, for the error screen.
class EngineExit {
  const EngineExit({this.code, this.startError, required this.stderrTail});

  /// The exit code, or null if the process never started.
  final int? code;

  /// Why the process couldn't start (for example, not found).
  final String? startError;
  final List<String> stderrTail;
}

/// The engine couldn't be started.
class EngineStartFailure implements Exception {
  const EngineStartFailure(this.exit);
  final EngineExit exit;

  @override
  String toString() => exit.startError ?? 'The engine could not be started.';
}

/// Starts an engine; throws [EngineStartFailure].
typedef EngineConnector = Future<EngineLink> Function();

/// Matches replies to requests by `req`. Shared by real and fake links.
class ReplyRouter {
  int _next = 0;
  final _waiting = <String, Completer<EngineMessage>>{};

  /// A fresh request id and the future its reply completes.
  (String, Future<EngineMessage>) open(Duration timeout) {
    final req = 'd${++_next}';
    final c = Completer<EngineMessage>();
    _waiting[req] = c;
    final f = c.future.timeout(
      timeout,
      onTimeout: () {
        _waiting.remove(req);
        return ErrorMessage(req: req, message: 'The engine did not answer within ${timeout.inSeconds}s.');
      },
    );
    return (req, f);
  }

  /// Completes the request [m] answers, if any.
  void route(EngineMessage m) {
    final req = m.req;
    if (req == null) return;
    _waiting.remove(req)?.complete(m);
  }

  /// Fails every open request, for when the engine is gone.
  void failAll(String message) {
    for (final e in _waiting.entries) {
      e.value.complete(ErrorMessage(req: e.key, message: message));
    }
    _waiting.clear();
  }
}
