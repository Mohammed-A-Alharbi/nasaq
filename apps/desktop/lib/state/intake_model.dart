import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// The ids the intake stage (Istilam) runs under: `istilam` in its `stage_*` messages, `intake`
/// in `list_stages`.
const intakeStageIds = {'istilam', 'intake'};

/// Whether [stage] is the intake stage.
bool isIntakeStage(String stage) => intakeStageIds.contains(stage);

/// Why approving a source read failed: the engine's [message], and whether the project doesn't
/// allow it at all ([notAllowed], code `not_allowed`).
typedef ApproveError = ({String message, bool notAllowed});

/// Requests and their sources (Istilam): the list (`list_tasks`), each request in full
/// (`get_task`), every source seen (`list_sources`, `source_updated`), the G0 gates waiting
/// (`source_gate`), and submitting a new request (`submit_task`). The engine does the work; this
/// keeps its last answers for the Requests view, the request detail, the source viewer and the
/// Board, and reads them again when an `intake.*` event says something changed.
class IntakeModel extends ChangeNotifier {
  IntakeModel(this._request, {this.onGate});

  final EngineRequest _request;

  /// Called once for each new G0 gate, from a `source_gate` message or an `intake.source_gate` event.
  final void Function(SourceGate gate)? onGate;

  /// How long intake may take: reading sources locally can take minutes.
  static const submitTimeout = Duration(minutes: 15);

  /// How long an approved model read may take.
  static const approveTimeout = Duration(minutes: 5);

  static const _listTimeout = Duration(seconds: 30);

  /// The requests, newest first; null until read. [tasksError] is why they couldn't be.
  List<TaskSummary>? tasks;
  String? tasksError;

  /// Each request read in full, by id, and why one couldn't be.
  final details = <String, TaskInfo>{};
  final detailErrors = <String, String>{};

  final _sources = <String, SourceInfo>{};

  /// Whether the sources were listed; [sourcesError] is why they couldn't be.
  bool sourcesLoaded = false;
  String? sourcesError;

  /// The G0 gates waiting, by [SourceGate.key].
  final gates = <String, SourceGate>{};

  /// The source reads being approved, and why one failed, by `<source>/<pages>`.
  final approving = <String>{};
  final approveErrors = <String, ApproveError>{};

  /// Whether a request is being submitted, and why the last one failed.
  bool submitting = false;
  String? submitError;

  /// When the request being submitted was sent; the intake stage run after it is its progress.
  DateTime? submittedAt;

  bool _disposed = false;

  /// Every source seen, in the order first seen.
  List<SourceInfo> get sources => _sources.values.toList();

  /// The source [id], if seen.
  SourceInfo? source(String id) => _sources[id];

  /// The sources of request [request]: from its detail, else every source that names it.
  List<SourceInfo> sourcesOf(String request) {
    final d = details[request];
    if (d != null) return [for (final s in d.sources) _sources[s.id] ?? s];
    return [
      for (final s in _sources.values)
        if (s.requests.contains(request)) s,
    ];
  }

  /// The gate waiting for [source]'s [pages] (or any of its pages when [pages] is null).
  SourceGate? gateFor(String source, [String? pages]) => gates.values
      .where((g) => g.source == source && (pages == null || g.pages.isEmpty || g.pages == pages))
      .firstOrNull;

  /// The key [approving] and [approveErrors] use.
  static String approveKey(String source, String pages) => '$source/$pages';

  // ---- Messages ----

  /// Folds an intake message into the state.
  void apply(EngineMessage m) {
    switch (m) {
      case TasksMessage(:final items):
        _setTasks(items);
      case TaskMessage(:final task):
        _setTask(task);
      case SourcesMessage(:final items):
        for (final s in items) {
          _sources[s.id] = s;
        }
        sourcesLoaded = true;
        sourcesError = null;
      case SourceUpdatedMessage(:final source):
        _updateSource(source);
      case SourceGateMessage(:final gate):
        _addGate(gate);
      default:
        return;
    }
    _notify();
  }

  void _setTasks(List<TaskSummary> items) {
    tasks = [...items]..sort((a, b) => b.createdUnix.compareTo(a.createdUnix));
    tasksError = null;
  }

  void _setTask(TaskInfo task) {
    if (task.id.isEmpty) return;
    details[task.id] = task;
    detailErrors.remove(task.id);
    for (final s in task.sources) {
      _sources[s.id] = s;
    }
    final list = tasks;
    if (list != null) {
      final i = list.indexWhere((t) => t.id == task.id);
      final row = task.summary;
      if (i >= 0) {
        // Keep what the list knew that the detail may not say.
        final old = list[i];
        list[i] = TaskSummary(
          id: row.id,
          text: row.text.isEmpty ? old.text : row.text,
          createdUnix: row.createdUnix == 0 ? old.createdUnix : row.createdUnix,
          status: row.status,
          classification: row.classification.isEmpty ? old.classification : row.classification,
          sources: row.sources,
          flagged: row.flagged,
        );
      } else {
        _setTasks([row, ...list]);
      }
    }
  }

  void _updateSource(SourceInfo s) {
    if (s.id.isEmpty) return;
    _sources[s.id] = s;
    for (final e in details.entries.toList()) {
      final d = e.value;
      if (!d.sources.any((x) => x.id == s.id)) continue;
      details[e.key] = TaskInfo(
        id: d.id,
        text: d.text,
        submitter: d.submitter,
        preferences: d.preferences,
        createdUnix: d.createdUnix,
        status: d.status,
        classification: d.classification,
        sources: [for (final x in d.sources) x.id == s.id ? s : x],
      );
    }
    // A gate whose pages the source no longer needs has been dealt with.
    gates.removeWhere((_, g) => g.source == s.id && !s.needs.any((n) => g.pages.isEmpty || n.pages == g.pages));
  }

  void _addGate(SourceGate g) {
    if (g.source.isEmpty || gates.containsKey(g.key)) return;
    gates[g.key] = g;
    onGate?.call(g);
  }

  /// Reacts to an `intake.*` event: shows what it names at once, then reads again what changed.
  void onEvent(EventRecord e) {
    if (!e.kind.startsWith('intake.')) return;
    final p = e.payload;
    final request =
        e.request ?? _optText(p['request']) ?? (e.kind == 'intake.request_created' ? _optText(p['id']) : null);
    switch (e.kind) {
      case 'intake.request_created':
        final list = tasks;
        if (request != null && list != null && !list.any((t) => t.id == request)) {
          _setTasks([
            TaskSummary(
              id: request,
              text: _optText(p['text']) ?? '',
              createdUnix: e.tsMs ~/ 1000,
              status: _optText(p['status']) ?? 'intake',
            ),
            ...list,
          ]);
        }
      case 'intake.source_added':
        final id = _optText(p['source']) ?? _optText(p['id']);
        if (id != null && !_sources.containsKey(id)) {
          _sources[id] = SourceInfo(
            id: id,
            name: _optText(p['name']) ?? id,
            kind: _optText(p['kind']) ?? 'other',
            requests: [?request],
          );
        }
      case 'intake.source_gate':
        _addGate(SourceGate.fromJson({...p, 'request': ?request}));
    }
    _notify();
    _refreshAfter(request);
  }

  static String? _optText(Object? v) => v == null || '$v'.isEmpty ? null : '$v';

  /// Reads again what an event may have changed; refreshes already running are run once more after.
  void _refreshAfter(String? request) {
    if (tasks != null) _coalesce('tasks', refreshTasks);
    if (request != null && details.containsKey(request)) _coalesce('task:$request', () => loadTask(request));
    if (sourcesLoaded) _coalesce('sources', refreshSources);
  }

  final _inFlight = <String>{}, _dirty = <String>{};

  Future<void> _coalesce(String key, Future<void> Function() f) async {
    if (_inFlight.contains(key)) {
      _dirty.add(key);
      return;
    }
    _inFlight.add(key);
    try {
      do {
        _dirty.remove(key);
        await f();
      } while (_dirty.contains(key) && !_disposed);
    } finally {
      _inFlight.remove(key);
    }
  }

  // ---- Commands ----

  /// Lists the requests.
  Future<void> refreshTasks() async {
    final r = await _request(EngineCommand.listTasks(), _listTimeout);
    switch (r) {
      case TasksMessage(:final items):
        _setTasks(items);
      case ErrorMessage(:final message):
        tasksError = message;
      default:
        tasksError = 'The engine sent ${r.runtimeType} instead of the requests.';
    }
    _notify();
  }

  /// Reads request [id] in full.
  Future<void> loadTask(String id) async {
    final r = await _request(EngineCommand.getTask(id), _listTimeout);
    switch (r) {
      case TaskMessage(:final task):
        _setTask(task);
      case ErrorMessage(:final message):
        detailErrors[id] = message;
      default:
        detailErrors[id] = 'The engine sent ${r.runtimeType} instead of the request.';
    }
    _notify();
  }

  /// Lists the sources, of one [request] or all of them.
  Future<void> refreshSources({String? request}) async {
    final r = await _request(EngineCommand.listSources(request: request), _listTimeout);
    switch (r) {
      case SourcesMessage():
        apply(r);
        return;
      case ErrorMessage(:final message):
        sourcesError = message;
      default:
        sourcesError = 'The engine sent ${r.runtimeType} instead of the sources.';
    }
    _notify();
  }

  /// Reads [pages] (`"3"`, `"4-6"`) of source [id], or all of it; completes with the text, or
  /// with the error.
  Future<(SourceTextMessage?, String?)> readSource(String id, {String? pages, int? maxChars}) async {
    final r = await _request(EngineCommand.readSource(id, pages: pages, maxChars: maxChars), _listTimeout);
    return switch (r) {
      SourceTextMessage() => (r, null),
      ErrorMessage(:final message) => (null, message),
      _ => (null, 'The engine sent ${r.runtimeType} instead of the text.'),
    };
  }

  /// Searches the sources' text (one source's with [id]); completes with the hits, best first, or
  /// with the error.
  Future<(List<SourceHit>?, String?)> search(String query, {String? id, int limit = 20}) async {
    final q = query.trim();
    if (q.isEmpty) return (const <SourceHit>[], null);
    final r = await _request(EngineCommand.searchSources(q, id: id, limit: limit), _listTimeout);
    return switch (r) {
      SourceHitsMessage(:final items) => ([...items]..sort((a, b) => b.score.compareTo(a.score)), null),
      ErrorMessage(:final message) => (null, message),
      _ => (null, 'The engine sent ${r.runtimeType} instead of the hits.'),
    };
  }

  /// Approves gate G0 for [pages] of source [id]: the engine reads them with a model. Completes
  /// with the error, or null; the source, its requests and the list are read again after.
  Future<ApproveError?> approveRead(String id, String pages) async {
    final key = approveKey(id, pages);
    if (approving.contains(key)) return null;
    approving.add(key);
    approveErrors.remove(key);
    _notify();
    final r = await _request(EngineCommand.approveSourceRead(id, pages: pages), approveTimeout);
    approving.remove(key);
    ApproveError? err;
    switch (r) {
      case SourceUpdatedMessage():
        apply(r);
      case OkMessage():
        break;
      case ErrorMessage(:final message, :final code):
        err = (message: message, notAllowed: code == 'not_allowed');
      default:
        err = (message: 'The engine sent ${r.runtimeType} instead of the source.', notAllowed: false);
    }
    if (err != null) {
      approveErrors[key] = err;
      _notify();
      return err;
    }
    gates.removeWhere((_, g) => g.source == id && (g.pages == pages || g.pages.isEmpty || pages.isEmpty));
    _notify();
    final requests = {
      ...?_sources[id]?.requests,
      for (final d in details.values)
        if (d.sources.any((s) => s.id == id)) d.id,
    };
    await Future.wait([for (final req in requests) loadTask(req), if (tasks != null) refreshTasks()]);
    return null;
  }

  /// Starts intake for a new request; completes with the request the engine made, or with the
  /// error. The intake stage's progress arrives meanwhile as `stage_*` messages.
  Future<(TaskInfo?, String?)> submit(
    String text, {
    List<String> paths = const [],
    Map<String, List<int>> blobs = const {},
    TaskPreferences? preferences,
  }) async {
    if (submitting) return (null, null);
    submitting = true;
    submitError = null;
    submittedAt = DateTime.now();
    _notify();
    final r = await _request(
      EngineCommand.submitTask(text, paths: paths, blobs: blobs, preferences: preferences),
      submitTimeout,
    );
    submitting = false;
    switch (r) {
      case TaskMessage(:final task):
        _setTask(task);
        tasks ??= [task.summary];
        _notify();
        return (task, null);
      case ErrorMessage(:final message):
        submitError = message;
      default:
        submitError = 'The engine sent ${r.runtimeType} instead of the request.';
    }
    _notify();
    return (null, submitError);
  }

  /// Forgets the last submit error (the composer was closed or changed).
  void clearSubmitError() {
    if (submitError == null) return;
    submitError = null;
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
