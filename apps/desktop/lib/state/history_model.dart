import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// The facets the canvases filter by, in the order the filter bar shows them.
const filterFacets = ['status', 'pillar', 'role', 'model', 'route', 'wave', 'risk'];

/// One revision of a kind in the history, for the compare picker.
typedef RevisionPoint = ({int rev, int at, String summary});

/// Canvas C7 over one engine: the project's history (plan, MIMAR+ and environment revisions,
/// gates, readiness reports, requests and flows) for the time scrubber, what was current at the
/// moment it points at (`history_at`), a comparison of any two revisions, and the plan's facets
/// with the filters chosen from them. The engine reads the history from the files; this keeps its
/// answers and the choices made on the canvas.
class HistoryModel extends ChangeNotifier {
  HistoryModel(this._request);

  final EngineRequest _request;

  static const _timeout = Duration(seconds: 30);

  /// The history, oldest first; null until read.
  List<HistoryItem>? items;
  int first = 0, last = 0;
  String? error;
  bool loading = false;

  /// False once the engine answered `history` with something else: an engine without M7.
  bool supported = true;

  /// The moment the scrubber points at (null: now), and what was current then.
  int? at;
  HistoryStateMessage? stateAt;
  String? atError;

  /// The last comparison, why it failed, and whether one is being read.
  RevisionCompareMessage? compare;
  String? compareError;
  bool comparing = false;

  /// The plan's facets (null until read) and the values chosen per facet.
  PlanFacetsMessage? facets;
  String? facetsError;
  final filters = <String, Set<String>>{};

  bool _disposed = false;
  int _scrubSeq = 0;

  /// Whether the scrubber points at a moment in the past.
  bool get scrubbing => at != null;

  /// Whether a filter is chosen.
  bool get filtering => filters.values.any((v) => v.isNotEmpty);

  /// How many values are chosen in all.
  int get filterCount => filters.values.fold(0, (n, v) => n + v.length);

  /// The revisions of [kind] (`plan`, `assign`, `env`) the history lists, oldest first.
  List<RevisionPoint> revisions(String kind) => [
    for (final i in items ?? const <HistoryItem>[])
      if (i.kind == kind && i.rev != null)
        (rev: i.rev!, at: i.at, summary: i.cause.summary.isEmpty ? i.summary : i.cause.summary),
  ];

  /// The history's item at or just before [moment].
  HistoryItem? itemAt(int moment) {
    HistoryItem? hit;
    for (final i in items ?? const <HistoryItem>[]) {
      if (i.at <= moment) hit = i;
    }
    return hit;
  }

  /// The bricks every chosen filter keeps (a facet's values are alternatives; facets combine);
  /// null when nothing is filtered.
  Set<String>? get matching {
    final f = facets;
    if (f == null || !filtering) return null;
    return {
      for (final i in f.items)
        if (filters.entries.every((e) => e.value.isEmpty || e.value.contains(i.valueOf(e.key)))) i.code,
    };
  }

  // ---- Messages ----

  /// Folds a history message into the state.
  void apply(EngineMessage m) {
    switch (m) {
      case TimelineMessage():
        items = m.items;
        first = m.first;
        last = m.last;
        error = null;
        supported = true;
      case PlanFacetsMessage():
        facets = m;
        facetsError = null;
      default:
        return;
    }
    _notify();
  }

  /// Reads the history again when something was added to it.
  void onEvent(EventRecord e) {
    if (items == null) return;
    final k = e.kind;
    if (k == 'plan.revision_created' ||
        k == 'assign.revision_created' ||
        k == 'env.plan_created' ||
        k == 'env.readiness' ||
        k == 'gate.decided' ||
        k == 'flow.finished' ||
        k == 'intake.request_created') {
      load();
      if (facets != null) loadFacets();
    }
  }

  // ---- Reading ----

  /// Reads the history.
  Future<void> load() async {
    loading = true;
    _notify();
    final r = await _request(EngineCommand.timeline(), _timeout);
    loading = false;
    switch (r) {
      case TimelineMessage():
        apply(r);
      case ErrorMessage(:final code) when code == 'unknown_command':
        supported = false;
      case ErrorMessage(:final message):
        error = message;
      default:
        supported = false;
    }
    _notify();
  }

  /// Points the scrubber at [moment] (null: now) and reads what was current then; a later call
  /// wins over an earlier one still on its way.
  Future<void> scrubTo(int? moment) async {
    final seq = ++_scrubSeq;
    at = moment;
    atError = null;
    if (moment == null) {
      stateAt = null;
      _notify();
      return;
    }
    _notify();
    final r = await _request(EngineCommand.historyAt(moment), _timeout);
    if (seq != _scrubSeq) return;
    switch (r) {
      case HistoryStateMessage():
        stateAt = r;
      case ErrorMessage(:final message):
        atError = message;
      default:
        atError = 'The engine sent ${r.runtimeType} instead of the state.';
    }
    _notify();
  }

  /// Compares revisions [from] and [to] of [kind]; completes with the error, or null.
  Future<String?> compareRevisions(String kind, int from, int to) async {
    comparing = true;
    compareError = null;
    _notify();
    final r = await _request(EngineCommand.compareRevisions(kind, from, to), _timeout);
    comparing = false;
    String? err;
    switch (r) {
      case RevisionCompareMessage():
        compare = r;
      case ErrorMessage(:final message):
        err = message;
      default:
        err = 'The engine sent ${r.runtimeType} instead of the comparison.';
    }
    compareError = err;
    _notify();
    return err;
  }

  /// Forgets the comparison.
  void closeCompare() {
    compare = null;
    compareError = null;
    _notify();
  }

  /// Reads the plan's facets (revision [rev], default the live plan).
  Future<void> loadFacets({int? rev}) async {
    final r = await _request(EngineCommand.planFacets(rev: rev), _timeout);
    switch (r) {
      case PlanFacetsMessage():
        apply(r);
        return;
      case ErrorMessage(:final message, :final code):
        if (code != 'unknown_command') facetsError = message;
      default:
        break;
    }
    _notify();
  }

  /// Chooses [value] of [facet], or drops it.
  void toggleFilter(String facet, String value) {
    final set = filters.putIfAbsent(facet, () => <String>{});
    if (!set.remove(value)) set.add(value);
    _notify();
  }

  /// Drops every filter.
  void clearFilters() {
    filters.clear();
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
