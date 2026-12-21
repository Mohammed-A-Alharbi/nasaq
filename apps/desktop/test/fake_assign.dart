import 'package:nasaq_desktop/engine/protocol.dart';

import '../tool/fake_assign.dart';
import 'fake_link.dart';

export '../tool/fake_assign.dart' show fakeAssignBrick, fakeAssignDiff, fakePool, fakeRouteModels;

/// The assignment side of [FakeLink]: [FakeAssigning] (shared with `tool/fake_engine.dart`) over
/// the link's plan, its replies parsed like the app parses the engine's.
class FakeAssign extends FakeAssigning {
  FakeAssign(FakeLink link) : super(emit: link.emitJson, record: link.record, planning: link.plan);

  /// The engine's answer to an assignment command, or null when [c] isn't one.
  EngineMessage? reply(EngineCommand c, String? req) {
    final j = answer(c.cmd, c.fields, req);
    return j == null ? null : EngineMessage.fromJson(j);
  }
}
