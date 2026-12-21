import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// The assigner stage's id in `list_stages` and its `stage_*` messages.
const assignStageId = 'assign';

/// What became of a pin, unpin, re-assignment or budget option: the new revision [rev] and its
/// [diff] from the parent, kept for *Approve with changes* ([staged]), or the engine's [error]
/// ([conflict] when MIMAR+ moved on, [notAllowed] for a model outside the pool).
final class AssignEditResult {
  const AssignEditResult({
    this.rev,
    this.diff,
    this.budget,
    this.error,
    this.conflict = false,
    this.notAllowed = false,
    this.staged = false,
  });
  final int? rev;
  final AssignDiff? diff;
  final AssignBudget? budget;
  final String? error;
  final bool conflict, notAllowed, staged;

  bool get ok => error == null;
}

/// The project's MIMAR+ (Al-Muwazzi): the current assignment revision (`get_assignment`),
/// revisions read on demand, the revision list, stale bricks, gate G2, and the assigner runs, pins,
/// re-assignments, budget options and decisions sent from the Assignment view. The engine assigns,
/// computes the waves and the budget and keeps every revision; this keeps its last answers and
/// reads them again when an `assign.*`, `plan.*` or `gate.*` event says something changed.
class AssignModel extends ChangeNotifier {
  AssignModel(this._request, {this.onGate, this.onReplan});

  final EngineRequest _request;

  /// Called once each time G2 starts waiting for a decision.
  final void Function(AssignGate gate)? onGate;

  /// Called when a send-back starts the planner again for [request], under [req].
  final void Function(String request, String? req)? onReplan;

  static const _timeout = Duration(seconds: 30);
  static const _editTimeout = Duration(minutes: 2);

  /// The current MIMAR+, null until read; its `rev` is null when nothing is assigned yet.
  AssignmentMessage? current;
  String? loadError;

  /// Revisions read in full, by number.
  final revs = <int, AssignmentMessage>{};

  /// The revisions, newest first; null until listed.
  List<AssignRevision>? revisions;
  String? revisionsError;

  /// Gate G2; null until read.
  AssignGate? gate;

  /// The bricks stale against the live plan; null until listed.
  AssignStaleMessage? staleList;

  /// Whether the assigner is running, why the last run failed, and when it was asked for (the
  /// `assign` stage run after it is its progress).
  bool running = false;
  String? runError;
  DateTime? runStartedAt;

  /// The bricks a pin, unpin or re-assignment is being sent for.
  final editing = <String>{};

  /// The last edit's result, by brick (`option:<id>` for a budget option).
  final results = <String, AssignEditResult>{};

  /// The budget option being applied.
  String? choosing;

  /// Whether a G2 decision is being sent, why the last failed, and whether the engine said the
  /// decider isn't allowed (an agent on its own request).
  bool decidingGate = false;
  String? gateError;
  bool gateNotAllowed = false;

  /// Whether changes are kept for *Approve with changes* instead of sent, and those kept: pins by
  /// brick (null: unpin) and a budget option.
  bool staging = false;
  final stagedPins = <String, String?>{};
  String? stagedOption;

  String? _runReq;
  final _lateErrors = <String, String>{};
  bool _disposed = false;

  /// The MIMAR+ shown.
  MimarPlus? get plus => current?.mimarPlus;

  /// The current revision's number.
  int? get rev => current?.rev;

  /// The stale bricks: from `list_assign_stale` when read, else the assignment's own list.
  List<String> get stale {
    final l = staleList;
    if (l != null && (l.rev == null || l.rev == current?.rev)) return [for (final i in l.items) i.brick];
    return current?.stale ?? const [];
  }

  /// Why brick [code] is stale.
  List<String> staleReasons(String code) => staleList?.reasonsFor(code) ?? const [];

  /// How many changes are kept for *Approve with changes*.
  int get stagedCount => stagedPins.length + (stagedOption == null ? 0 : 1);

  /// The models a brick may be pinned to: the pool when the engine lists it, else every model the
  /// engine already gave a brick, a fallback or a verifier in this MIMAR+ (all from the pool).
  List<String> get pool {
    final listed = current?.pool ?? const <String>[];
    if (listed.isNotEmpty) return listed;
    final p = plus;
    if (p == null) return const [];
    return {
      for (final a in p.assignments.values) ...[?a.model.resolved, ...a.model.fallback, ?a.verifier?.resolved],
      ?p.coordinator.resolved,
    }.where((m) => m.contains(':')).toList()..sort();
  }

  // ---- Messages ----

  /// Folds an assignment message (and the assigner's `stage_finished`) into the state.
  void apply(EngineMessage m) {
    switch (m) {
      case AssignmentMessage():
        if (!_setCurrent(m)) return;
      case AssignRevisionsMessage(:final items):
        revisions = items;
        revisionsError = null;
      case AssignGateMessage(:final gate):
        _setGate(gate);
      case AssignStaleMessage():
        staleList = m;
      case StageFinished(stage: assignStageId):
        _runEnded(m);
      case ErrorMessage(:final req?, :final message):
        if (!_lateError(req, message)) return;
      default:
        return;
    }
    _notify();
  }

  /// Takes [m] as the current MIMAR+ unless it is a dry run or older; returns whether it did.
  bool _setCurrent(AssignmentMessage m) {
    if (m.dryRun) return false;
    final r = m.rev;
    if (r != null) revs[r] = m;
    final cur = current;
    if (cur != null && cur.rev != null && (r == null || r < cur.rev!)) return r != null;
    current = m;
    loadError = null;
    return true;
  }

  void _setGate(AssignGate g) {
    final old = gate;
    gate = g;
    if (g.awaiting && (old == null || !old.awaiting || old.rev != g.rev)) onGate?.call(g);
  }

  void _runEnded(StageFinished m) {
    if (!running) return;
    running = false;
    if (m.outcome == 'failed') {
      runError = m.error ?? 'The assigner failed.';
      return;
    }
    // A send-back goes to Al-Mukhattit, who runs again with the reason.
    if (m.outcome == 'send_back') onReplan?.call(plus?.meta.request ?? '', _runReq);
    _coalesce('current', load);
    _coalesce('revisions', refreshRevisions);
    _coalesce('stale', refreshStale);
    _coalesce('gate', loadGate);
  }

  bool _lateError(String req, String message) {
    if (req == _runReq && running) {
      running = false;
      runError = message;
      return true;
    }
    _lateErrors[req] = message;
    if (_lateErrors.length > 20) _lateErrors.remove(_lateErrors.keys.first);
    return false;
  }

  /// Reacts to an `assign.*`, `plan.*` or G2 `gate.*` event: reads again what it says changed.
  void onEvent(EventRecord e) {
    final k = e.kind;
    final p = e.payload;
    if (k.startsWith('assign.')) {
      if (k == 'assign.revision_created' || k.startsWith('assign.brick.')) {
        if (current != null) _coalesce('current', load);
        if (revisions != null) _coalesce('revisions', refreshRevisions);
        if (staleList != null) _coalesce('stale', refreshStale);
      }
    } else if (k == 'plan.revision_created' || k.startsWith('plan.node.')) {
      // A plan change can make assignments stale.
      if (current?.rev != null) _coalesce('stale', refreshStale);
    } else if (k.startsWith('gate.') && p['gate'] == 'G2') {
      _coalesce('gate', loadGate);
    }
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

  // ---- Reading ----

  /// Reads the current MIMAR+ (and G2 the first time).
  Future<void> load() async {
    final r = await _request(EngineCommand.getAssignment(), _timeout);
    switch (r) {
      case AssignmentMessage():
        // The current one is the engine's answer, even when it moved back.
        if (!r.dryRun) {
          if (r.rev != null) revs[r.rev!] = r;
          current = r;
          loadError = null;
        }
        if (gate == null) _coalesce('gate', loadGate);
      case ErrorMessage(:final message):
        loadError = message;
      default:
        loadError = 'The engine sent ${r.runtimeType} instead of the assignment.';
    }
    _notify();
  }

  /// Reads revision [rev] (once); completes with it, or with the error.
  Future<(AssignmentMessage?, String?)> loadRev(int rev) async {
    final have = revs[rev];
    if (have != null) return (have, null);
    final r = await _request(EngineCommand.getAssignment(rev: rev), _timeout);
    switch (r) {
      case AssignmentMessage():
        if (r.rev != null) revs[r.rev!] = r;
        _notify();
        return (r, null);
      case ErrorMessage(:final message):
        return (null, message);
      default:
        return (null, 'The engine sent ${r.runtimeType} instead of the assignment.');
    }
  }

  /// One brick's assignment, wave and stale reasons (`get_assignment` with `brick`).
  Future<(BrickAssignmentMessage?, String?)> brick(String code, {int? rev}) async {
    final r = await _request(EngineCommand.getAssignment(rev: rev, brick: code), _timeout);
    return switch (r) {
      BrickAssignmentMessage() => (r, null),
      ErrorMessage(:final message) => (null, message),
      _ => (null, 'The engine sent ${r.runtimeType} instead of the brick.'),
    };
  }

  /// Lists the revisions.
  Future<void> refreshRevisions() async {
    final r = await _request(EngineCommand.listAssignRevisions(), _timeout);
    switch (r) {
      case AssignRevisionsMessage(:final items):
        revisions = items;
        revisionsError = null;
      case ErrorMessage(:final message):
        revisionsError = message;
      default:
        revisionsError = 'The engine sent ${r.runtimeType} instead of the revisions.';
    }
    _notify();
  }

  /// Lists the stale bricks.
  Future<void> refreshStale() async {
    final r = await _request(EngineCommand.listAssignStale(), _timeout);
    if (r is AssignStaleMessage) {
      staleList = r;
      _notify();
    }
  }

  /// Reads G2.
  Future<void> loadGate() async {
    final r = await _request(EngineCommand.getAssignGate(), _timeout);
    if (r is AssignGateMessage) {
      _setGate(r.gate);
      _notify();
    }
  }

  /// What changes from revision [from] to [to].
  Future<(AssignDiff?, String?)> diff(int from, int to) async {
    final r = await _request(EngineCommand.diffAssignment(from, to), _timeout);
    return switch (r) {
      AssignDiffMessage(:final diff) => (diff, null),
      ErrorMessage(:final message) => (null, message),
      _ => (null, 'The engine sent ${r.runtimeType} instead of the diff.'),
    };
  }

  /// Reads everything the Assignment view shows.
  Future<void> loadAll() => Future.wait([load(), refreshRevisions(), refreshStale(), loadGate()]);

  // ---- Assigning ----

  /// Runs the assigner on the live plan; completes with the engine's error (G1 not approved,
  /// `busy`), or null once it started. Its progress and MIMAR+ arrive as messages.
  Future<String?> start({bool review = true}) async {
    if (running) return null;
    running = true;
    runError = null;
    runStartedAt = DateTime.now();
    _notify();
    final r = await _request(EngineCommand.assignPlan(review: review), _timeout);
    String? err;
    switch (r) {
      case OkMessage(:final req):
        _runReq = req;
        final late = req == null ? null : _lateErrors.remove(req);
        if (late != null) err = late;
      case AssignmentMessage():
        // Answered at once (nothing changed): the run is over.
        apply(r);
        running = false;
      case ErrorMessage(:final message):
        err = message;
      default:
        break;
    }
    if (err != null) {
      running = false;
      runError = err;
    }
    _notify();
    return err;
  }

  /// Forgets the last run error.
  void clearRunError() {
    runError = null;
    _notify();
  }

  // ---- Pins, re-assignment, options ----

  /// Pins [brick] to [binding] (`route:<name>`, `provider:model` or `human`), or keeps it for G2
  /// while [staging].
  Future<AssignEditResult> pin(String brick, String binding) {
    if (staging) return _stage(brick, binding);
    return _edit(brick, EngineCommand.pinAssignModel(brick, binding, baseRev: rev));
  }

  /// Removes [brick]'s pin, or keeps that for G2 while [staging].
  Future<AssignEditResult> unpin(String brick) {
    if (staging) return _stage(brick, null);
    return _edit(brick, EngineCommand.unpinAssignModel(brick, baseRev: rev));
  }

  /// Assigns [brick] again by the rules (its pin stays).
  Future<AssignEditResult> reassign(String brick) => _edit(brick, EngineCommand.reassignBrick(brick, baseRev: rev));

  /// Applies budget option [id], or keeps it for G2 while [staging].
  Future<AssignEditResult> choose(String id) async {
    if (staging) {
      stagedOption = id;
      _notify();
      return const AssignEditResult(staged: true);
    }
    choosing = id;
    _notify();
    final r = await _edit('option:$id', EngineCommand.chooseAssignOption(id, baseRev: rev));
    choosing = null;
    _notify();
    return r;
  }

  Future<AssignEditResult> _stage(String brick, String? binding) async {
    stagedPins[brick] = binding;
    results[brick] = const AssignEditResult(staged: true);
    _notify();
    return results[brick]!;
  }

  Future<AssignEditResult> _edit(String key, EngineCommand c) async {
    if (editing.contains(key)) return const AssignEditResult(error: 'busy');
    editing.add(key);
    results.remove(key);
    _notify();
    final r = await _request(c, _editTimeout);
    editing.remove(key);
    final AssignEditResult result;
    switch (r) {
      case AssignEditedMessage():
        result = AssignEditResult(rev: r.rev, diff: r.diff, budget: r.budget);
      case ErrorMessage(:final message, :final code):
        result = AssignEditResult(error: message, conflict: code == 'conflict', notAllowed: code == 'not_allowed');
      default:
        result = AssignEditResult(error: 'The engine sent ${r.runtimeType} instead of the new revision.');
    }
    results[key] = result;
    _notify();
    if (result.ok || result.conflict) await Future.wait([load(), refreshRevisions(), refreshStale(), loadGate()]);
    return result;
  }

  /// Runs the command an unassignable item's action carries for [brick] (`pin_assign_model` to a
  /// person, `propose_plan_edit`, …): a MIMAR+ edit shows its diff like any other.
  Future<AssignEditResult> runAction(String brick, EngineCommand c) async {
    if (const {'pin_assign_model', 'unpin_assign_model', 'reassign_brick'}.contains(c.cmd)) {
      if (staging && c.cmd == 'pin_assign_model') return _stage(brick, '${c.fields['binding'] ?? ''}');
      return _edit(brick, c);
    }
    if (editing.contains(brick)) return const AssignEditResult(error: 'busy');
    editing.add(brick);
    results.remove(brick);
    _notify();
    final r = await _request(c, _editTimeout);
    editing.remove(brick);
    final result = switch (r) {
      AssignEditedMessage() => AssignEditResult(rev: r.rev, diff: r.diff, budget: r.budget),
      ErrorMessage(:final message, :final code) => AssignEditResult(
        error: message,
        conflict: code == 'conflict',
        notAllowed: code == 'not_allowed',
      ),
      _ => const AssignEditResult(),
    };
    results[brick] = result;
    _notify();
    return result;
  }

  /// Forgets the result shown for [key].
  void clearResult(String key) {
    if (results.remove(key) != null) _notify();
  }

  /// Starts or stops keeping changes for *Approve with changes*; stopping drops those kept.
  void setStaging(bool on) {
    staging = on;
    if (!on) {
      stagedPins.clear();
      stagedOption = null;
      results.removeWhere((_, r) => r.staged);
    }
    _notify();
  }

  /// Drops the change kept for [brick] (or the option, with null).
  void unstage(String? brick) {
    if (brick == null) {
      stagedOption = null;
    } else {
      stagedPins.remove(brick);
      results.remove(brick);
    }
    _notify();
  }

  // ---- Gate G2 ----

  /// Decides G2: `approve`, `approve_with_edits` (the kept changes), `send_back` (with [comment]; the
  /// planner runs again) or `cancel`. Completes with the error, or null.
  Future<String?> decide(String decision, {String? comment}) async {
    if (decidingGate) return null;
    decidingGate = true;
    gateError = null;
    gateNotAllowed = false;
    _notify();
    final edits = decision == 'approve_with_edits'
        ? AssignGateEdits(option: stagedOption, pins: {...stagedPins})
        : null;
    final r = await _request(EngineCommand.decideAssignGate(decision, comment: comment, edits: edits), _editTimeout);
    decidingGate = false;
    String? err;
    switch (r) {
      case AssignGateMessage(:final gate, :final req):
        _setGate(gate);
        if (decision == 'approve_with_edits') setStaging(false);
        if (decision == 'send_back') {
          onReplan?.call(gate.request.isEmpty ? (plus?.meta.request ?? '') : gate.request, req);
        }
      case ErrorMessage(:final message, :final code):
        err = message;
        gateNotAllowed = code == 'not_allowed';
      default:
        err = 'The engine sent ${r.runtimeType} instead of the gate.';
    }
    gateError = err;
    _notify();
    if (err == null) await Future.wait([load(), refreshRevisions()]);
    return err;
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
