import 'package:nasaq_desktop/engine/protocol.dart';

import '../tool/fake_requests.dart';
import 'fake_link.dart';

/// The intake side of [FakeLink]: [FakeRequests] (shared with `tool/fake_engine.dart`), its replies
/// parsed like the app parses the engine's.
class FakeIntake extends FakeRequests {
  FakeIntake(FakeLink link) : super(emit: link.emitJson, record: link.record, cloud: () => link.cloud);

  /// The engine's answer to an intake command, or null when [c] isn't one.
  EngineMessage? reply(EngineCommand c, String? req) {
    final j = answer(c.cmd, c.fields, req);
    return j == null ? null : EngineMessage.fromJson(j);
  }
}
