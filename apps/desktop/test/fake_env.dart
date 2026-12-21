import 'package:nasaq_desktop/engine/protocol.dart';

import '../tool/fake_env.dart';
import 'fake_link.dart';

/// The environment side of [FakeLink]: [FakeEnvironment] (shared with `tool/fake_engine.dart`) over
/// the link's MIMAR+, its replies parsed like the app parses the engine's. A connection's secret is
/// set once the link's keychain holds one of its fields, or it is in [secrets].
class FakeEnv extends FakeEnvironment {
  FakeEnv(FakeLink link) : super(emit: link.emitJson, record: link.record, assigning: link.assign) {
    hasSecret = (id) => secrets.contains(id) || link.keychain.keys.any((k) => k.startsWith('$id/'));
  }

  /// Connections whose secret is set.
  final secrets = <String>{};

  /// The engine's answer to an environment command, or null when [c] isn't one.
  EngineMessage? reply(EngineCommand c, String? req) {
    final j = answer(c.cmd, c.fields, req);
    return j == null ? null : EngineMessage.fromJson(j);
  }
}
