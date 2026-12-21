import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// One `run_flow` of a request as it goes: the stages that ended, and the end once it came.
class FlowProgress {
  FlowProgress({required this.request, this.run, DateTime? startedAt}) : startedAt = startedAt ?? DateTime.now();
  final String request;
  String? run;
  final DateTime startedAt;
  final steps = <FlowStep>[];

  /// The flow's end (`flow`), or null while it runs.
  FlowRun? result;

  /// Why it couldn't start or failed.
  String? error;

  bool get running => result == null && error == null;
}

/// What became of an adoption decision: the engine's [error], [conflict] when the repository
/// changed since discovery, [notAllowed] when an agent tried to approve its own adoption.
final class AdoptResult {
  const AdoptResult({this.error, this.conflict = false, this.notAllowed = false});
  final String? error;
  final bool conflict, notAllowed;

  bool get ok => error == null;
}

/// An existing project (pipeline.md §9) over one engine: the reconcile snapshot (Git, plan,
/// bricks in flight, assignment, environment drift), each request's impact, `run_flow` runs with
/// their stages, and the adoption of a folder that isn't a NASAQ project yet. The engine works all
/// of it out; this keeps its last answers and folds `flow_step`, `flow`, `adopt_proposal` and
/// `adopted` in as they come.
class ExistingModel extends ChangeNotifier {
  ExistingModel(this._request, {this.onAdopted, this.onFlowEnded});

  final EngineRequest _request;

  /// Called once an adoption was written, so the views read the new project.
  final void Function(AdoptedMessage m)? onAdopted;

  /// Called when a flow ended, so the stages' views read their state again.
  final void Function(FlowRun flow)? onFlowEnded;

  static const _timeout = Duration(seconds: 30);
  static const _longTimeout = Duration(minutes: 2);

  /// The last reconcile, and why it failed.
  ReconcileState? state;
  String? stateError;
  bool reconciling = false;

  /// False once the engine answered `reconcile` with something else: an engine without M7.
  bool supported = true;

  /// Each request's impact (`get_impact`), why it couldn't be read, and those being read.
  final impacts = <String, ImpactMessage>{};
  final impactErrors = <String, String>{};
  final _loadingImpact = <String>{};

  /// The latest flow of each request.
  final flows = <String, FlowProgress>{};

  /// The adoption proposal (null when there is none), whether it was read, and what is going on.
  AdoptProposal? proposal;
  bool proposalLoaded = false;
  bool discovering = false;
  bool deciding = false;
  String? discoverError;

  /// The last adoption decision's refusal, and the adoption once written.
  AdoptResult? adoptResult;
  AdoptedMessage? adopted;

  String? _discoverReq, _decideReq;
  bool _disposed = false;

  /// The folder isn't a NASAQ project yet: offer to adopt it.
  bool get needsAdoption => supported && state != null && state!.unknown && adopted == null;

  /// Whether [request]'s impact is being read.
  bool loadingImpact(String request) => _loadingImpact.contains(request);

  /// A flow of [request] is running.
  bool flowRunning(String request) => flows[request]?.running ?? false;

  /// Any flow is running (the engine runs one stage at a time).
  bool get anyFlowRunning => flows.values.any((f) => f.running);

  // ---- Messages ----

  /// Folds an existing-projects message into the state.
  void apply(EngineMessage m) {
    switch (m) {
      case ReconcileMessage(:final state):
        this.state = state;
        stateError = null;
        supported = true;
      case ImpactMessage():
        impacts[m.request] = m;
        impactErrors.remove(m.request);
      case FlowStepMessage():
        final f = _flowFor(m.run, m.request);
        f.steps.add(m.step);
      case FlowMessage(:final flow):
        final f = _flowFor(flow.id, flow.request);
        f.result = flow;
        f.steps
          ..clear()
          ..addAll(flow.steps);
        onFlowEnded?.call(flow);
      case AdoptProposalMessage(:final proposal):
        this.proposal = proposal;
        proposalLoaded = true;
        if (m.req == null || m.req == _discoverReq) discovering = false;
      case AdoptedMessage():
        deciding = false;
        adopted = m;
        proposal = null;
        onAdopted?.call(m);
        _refreshSoon();
      case ErrorMessage(:final req?, :final message, :final code):
        if (!_lateError(req, message, code)) return;
      default:
        return;
    }
    _notify();
  }

  FlowProgress _flowFor(String run, String request) {
    final byRun = flows.values.where((f) => f.run == run && run.isNotEmpty).firstOrNull;
    if (byRun != null) return byRun;
    final cur = flows[request];
    if (cur != null && cur.running && (cur.run == null || cur.run == run)) return cur..run = run;
    return flows[request] = FlowProgress(request: request, run: run);
  }

  final _flowReqs = <String, String>{};

  bool _lateError(String req, String message, String code) {
    final request = _flowReqs.remove(req);
    if (request != null) {
      flows[request]?.error = message;
      return true;
    }
    if (req == _discoverReq && discovering) {
      discovering = false;
      discoverError = message;
      return true;
    }
    if (req == _decideReq && deciding) {
      deciding = false;
      adoptResult = AdoptResult(error: message, conflict: code == 'conflict', notAllowed: code == 'not_allowed');
      return true;
    }
    return false;
  }

  /// Reads the snapshot again after what changes the project: a flow, an adoption, a gate, the
  /// environment or a new plan revision.
  void onEvent(EventRecord e) {
    if (state == null) return;
    final k = e.kind;
    if (k == 'flow.finished' ||
        k == 'adopt.applied' ||
        k == 'gate.decided' ||
        k == 'env.readiness' ||
        k == 'env.lock_written' ||
        k == 'plan.revision_created' ||
        k == 'assign.revision_created') {
      _refreshSoon();
    }
  }

  bool _refreshing = false, _again = false;

  Future<void> _refreshSoon() async {
    if (_refreshing) {
      _again = true;
      return;
    }
    _refreshing = true;
    try {
      do {
        _again = false;
        await refresh();
      } while (_again && !_disposed);
    } finally {
      _refreshing = false;
    }
  }

  // ---- Reconcile ----

  /// Looks at the project as it is now; [codemap] also refreshes the code map.
  Future<void> refresh({bool codemap = false}) async {
    reconciling = true;
    _notify();
    final r = await _request(EngineCommand.reconcile(codemap: codemap ? true : null), _longTimeout);
    reconciling = false;
    switch (r) {
      case ReconcileMessage():
        state = r.state;
        stateError = null;
        supported = true;
      case ErrorMessage(:final code) when code == 'unknown_command':
        supported = false;
      case ErrorMessage(:final message):
        stateError = message;
      default:
        // An engine before M7 answers with `ok` or something else: nothing to show.
        supported = false;
    }
    _notify();
  }

  // ---- Impact ----

  /// Reads what [request] touches and its conflicts with bricks in flight.
  Future<void> loadImpact(String request) async {
    if (!_loadingImpact.add(request)) return;
    _notify();
    final r = await _request(EngineCommand.getImpact(request), _timeout);
    _loadingImpact.remove(request);
    switch (r) {
      case ImpactMessage():
        impacts[request] = r;
        impactErrors.remove(request);
      case ErrorMessage(:final message, :final code):
        if (code != 'unknown_command') impactErrors[request] = message;
      default:
        break;
    }
    _notify();
  }

  // ---- Flow ----

  /// Takes [request] as far as policy lets it (*Run to ready*); completes with the engine's error
  /// (`busy`), or null once it started. Its stages arrive as messages.
  Future<String?> runFlow(String request) async {
    if (flowRunning(request)) return null;
    final f = flows[request] = FlowProgress(request: request);
    _notify();
    final r = await _request(EngineCommand.runFlow(request: request), _timeout);
    String? err;
    switch (r) {
      case OkMessage(:final req, :final run):
        f.run ??= run;
        if (req != null && f.running) _flowReqs[req] = request;
      case ErrorMessage(:final message):
        err = message;
      default:
        err = 'The engine sent ${r.runtimeType} instead of ok.';
    }
    if (err != null) f.error = err;
    _notify();
    return err;
  }

  /// Forgets [request]'s last flow.
  void clearFlow(String request) {
    if (flows.remove(request) != null) _notify();
  }

  // ---- Adoption ----

  /// Reads the adoption proposal, if there is one.
  Future<void> loadProposal() async {
    final r = await _request(EngineCommand.getAdoptProposal(), _timeout);
    if (r is AdoptProposalMessage) {
      proposal = r.proposal;
      proposalLoaded = true;
      _notify();
    }
  }

  /// Discovers the repository and proposes its adoption ([refresh]: again, after it changed).
  /// Completes with the engine's error, or null once it started; the proposal arrives as
  /// `adopt_proposal`. Nothing in the repository changes.
  Future<String?> discover({bool refresh = false}) async {
    if (discovering) return null;
    discovering = true;
    discoverError = null;
    if (refresh) adoptResult = null;
    _notify();
    final r = await _request(EngineCommand.adoptDiscover(refresh: refresh ? true : null), _longTimeout);
    String? err;
    switch (r) {
      case OkMessage(:final req):
        _discoverReq = req;
      case AdoptProposalMessage():
        apply(r);
      case ErrorMessage(:final message):
        err = message;
      default:
        err = 'The engine sent ${r.runtimeType} instead of ok.';
    }
    if (err != null) {
      discovering = false;
      discoverError = err;
    }
    _notify();
    return err;
  }

  /// Decides the adoption: `approve`, `approve_with_edits` (with [nasaqMd], the draft as edited) or
  /// `cancel`. A refusal is kept in [adoptResult]; an approval ends with `adopted`.
  Future<AdoptResult> decide(String decision, {String? nasaqMd}) async {
    if (deciding) return const AdoptResult(error: 'busy');
    deciding = true;
    adoptResult = null;
    _notify();
    final r = await _request(
      EngineCommand.decideAdopt(decision, nasaqMd: decision == 'approve_with_edits' ? nasaqMd : null),
      _longTimeout,
    );
    final AdoptResult result;
    switch (r) {
      case OkMessage(:final req):
        result = const AdoptResult();
        if (decision == 'cancel') {
          deciding = false;
          proposal = null;
        } else {
          _decideReq = req;
          // `adopted` may have come already.
          if (adopted != null) deciding = false;
        }
      case ErrorMessage(:final message, :final code):
        deciding = false;
        result = AdoptResult(error: message, conflict: code == 'conflict', notAllowed: code == 'not_allowed');
      default:
        deciding = false;
        result = AdoptResult(error: 'The engine sent ${r.runtimeType} instead of ok.');
    }
    adoptResult = result.ok ? null : result;
    _notify();
    return result;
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
