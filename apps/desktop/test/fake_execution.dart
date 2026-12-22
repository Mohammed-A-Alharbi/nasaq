import 'package:nasaq_desktop/engine/protocol.dart';

import '../tool/fake_execution.dart';
import 'fake_link.dart';

export '../tool/fake_execution.dart' show fakeNoticeKinds, fakeNotifyProblem, fakeRunBase, fakeSameModelReason;

/// The execution side of [FakeLink]: [FakeExecution] (shared with `tool/fake_engine.dart`), its
/// replies parsed like the app parses the engine's. Off until [enabled]: other tests see an engine
/// without these commands.
class FakeExecutionLink extends FakeExecution {
  FakeExecutionLink(FakeLink link) : super(emit: link.emitJson, record: link.record);

  /// Whether the commands are answered.
  bool enabled = false;

  /// The engine's answer to an execution command, or null when [c] isn't one.
  EngineMessage? reply(EngineCommand c, String? req) {
    if (!enabled) return null;
    final j = answer(c.cmd, c.fields, req);
    return j == null ? null : EngineMessage.fromJson(j);
  }
}
