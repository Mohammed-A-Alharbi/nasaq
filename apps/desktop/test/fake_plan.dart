import 'package:nasaq_desktop/engine/protocol.dart';

import '../tool/fake_planning.dart';
import 'fake_link.dart';

export '../tool/fake_planning.dart' show fakeApply, fakeBrick, fakeDiff, fakePlanJson, fakeValidate;

/// The planning side of [FakeLink]: [FakePlanning] (shared with `tool/fake_engine.dart`), its
/// replies parsed like the app parses the engine's.
class FakePlan extends FakePlanning {
  FakePlan(FakeLink link)
    : super(
        emit: link.emitJson,
        record: link.record,
        requestStatus: (id) => link.intake.tasks.where((t) => t['id'] == id).firstOrNull?['status'] as String?,
      );

  /// The engine's answer to a planning command, or null when [c] isn't one.
  EngineMessage? reply(EngineCommand c, String? req) {
    final j = answer(c.cmd, c.fields, req);
    return j == null ? null : EngineMessage.fromJson(j);
  }
}
