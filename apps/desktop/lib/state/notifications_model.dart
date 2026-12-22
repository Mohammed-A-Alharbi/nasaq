import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'execution_model.dart' show reviewQueueKey, runReportKey;

/// The notice kinds this app also raises as a toast of its own (a B-gate, and G4 opening): a
/// notice of one of them goes in the list without a second toast.
const toastedElsewhere = {'gate', 'review', 'delivery'};

/// Whether [n] gets a toast of its own. A run that ends gets one toast: `finished` is toasted
/// unless G4's alert already showed for that run, or is about to (a G4 waiting for a person
/// ([deliveryAlerted])); an auto-delivered run, or one with no delivery step, gets the notice's.
bool toastsNotice(RunNotice n, {required bool deliveryAlerted}) =>
    !toastedElsewhere.contains(n.kind) && !(n.kind == 'finished' && deliveryAlerted);

/// Where a notice leads in the Run view: the run to show, and the selection there (a brick code,
/// [reviewQueueKey], [runReportKey], or null for the run's overview).
typedef NoticeTarget = ({String run, String? select, String? review});

/// Where [n] leads: a review opens in the review queue, a gate or a builder's question on its
/// brick, G4, the end of a run and a failed delivery on the report, the rest on the run.
NoticeTarget noticeTarget(RunNotice n) {
  final brick = n.brick;
  return switch (n.kind) {
    'review' when brick != null => (run: n.run, select: reviewQueueKey, review: brick),
    'review' => (run: n.run, select: reviewQueueKey, review: null),
    'gate' || 'approval' || 'blocked' when brick != null => (run: n.run, select: brick, review: null),
    'delivery' || 'finished' => (run: n.run, select: runReportKey, review: null),
    'failed' when n.ofDelivery => (run: n.run, select: runReportKey, review: null),
    'failed' when brick != null => (run: n.run, select: brick, review: null),
    _ => (run: n.run, select: null, review: null),
  };
}

/// The notices runs sent this app (M11, `run_notice`), newest first, and which are unread. The
/// engine decides when a run needs a person and whether the OS showed it; this keeps the list a
/// person goes through, in memory for the open project.
class NotificationsModel extends ChangeNotifier {
  /// At most this many are kept; older ones drop off.
  static const keep = 100;

  /// Newest first.
  final items = <RunNotice>[];
  final _unread = <String>{};
  final _seen = <String>{};
  bool _disposed = false;

  /// Notices not yet opened or marked read.
  int get unreadCount => items.where((n) => _unread.contains(n.identity)).length;

  bool isUnread(RunNotice n) => _unread.contains(n.identity);

  /// Keeps [n] unless the same notice came already (a replay, or a second front end); returns
  /// whether it was new.
  bool add(RunNotice n) {
    if (!_seen.add(n.identity)) return false;
    items.insert(0, n);
    _unread.add(n.identity);
    while (items.length > keep) {
      _unread.remove(items.removeLast().identity);
    }
    _notify();
    return true;
  }

  void markRead(RunNotice n) {
    if (_unread.remove(n.identity)) _notify();
  }

  void markAllRead() {
    if (_unread.isEmpty) return;
    _unread.clear();
    _notify();
  }

  /// Clears the list (the notices stay in the run's log in the engine).
  void clear() {
    if (items.isEmpty) return;
    items.clear();
    _unread.clear();
    _notify();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
