import 'package:nasaq_desktop/engine/protocol.dart';

import '../tool/fake_existing.dart';
import 'fake_link.dart';

export '../tool/fake_existing.dart' show fakeHistoryStart;

/// The existing-projects side of [FakeLink]: [FakeExisting] (shared with `tool/fake_engine.dart`)
/// over the link's requests, plan, MIMAR+ and environment, its replies parsed like the app parses
/// the engine's. Off until [seed]: other tests see an engine without these commands.
class FakeExistingLink extends FakeExisting {
  FakeExistingLink(FakeLink link)
    : _link = link,
      super(
        emit: link.emitJson,
        record: link.record,
        requests: link.intake,
        planning: link.plan,
        assigning: link.assign,
        environment: link.env,
      );

  final FakeLink _link;

  /// Whether the commands are answered (after [seed]).
  bool enabled = false;

  @override
  void seed() {
    enabled = true;
    super.seed();
  }

  /// The engine's answer to an existing-projects command, or a gate reply of the other fakes with
  /// its delta; null when [c] is neither.
  EngineMessage? reply(EngineCommand c, String? req) {
    if (!enabled) return null;
    final own = answer(c.cmd, c.fields, req);
    if (own != null) return EngineMessage.fromJson(own);
    final l = _link;
    final j =
        l.intake.answer(c.cmd, c.fields, req) ??
        l.env.answer(c.cmd, c.fields, req) ??
        l.assign.answer(c.cmd, c.fields, req) ??
        l.plan.answer(c.cmd, c.fields, req);
    final d = decorate(j);
    return d == null ? null : EngineMessage.fromJson(d);
  }
}
