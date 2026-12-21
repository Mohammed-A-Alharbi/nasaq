import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// The planner stage's id in `list_stages` and its `stage_*` messages.
const planStageId = 'plan';

/// What became of a patch sent with `edit_plan`: a new live [rev], a [draft] the validator refused
/// (its findings), staged for G1, or the engine's [error] ([conflict] when the plan moved on).
final class PlanEditResult {
  const PlanEditResult({this.rev, this.draft, this.error, this.conflict = false, this.staged = false});

  /// The revision the patch made.
  final int? rev;

  /// The findings of a revision saved as a draft (it broke a rule and isn't live).
  final PlanValidation? draft;
  final String? error;
  final bool conflict;

  /// Kept for *Approve with edits* instead of sent.
  final bool staged;

  bool get ok => error == null && draft == null;
}

/// An edit kept for *Approve with edits* at G1: the ops and a line saying what they do.
final class StagedEdit {
  const StagedEdit(this.label, this.ops);
  final String label;
  final List<PlanOp> ops;
}

/// The project's plan (Al-Mukhattit): the live revision (`get_plan`), revisions read on demand,
/// the revision list, clarifying questions waiting, AI edit proposals, gate G1, and the planner
/// runs, edits and decisions sent from the Plan view. The engine plans, validates and keeps every
/// revision; this keeps its last answers and reads them again when a `plan.*` or `gate.*` event says
/// something changed.
class PlanModel extends ChangeNotifier {
  PlanModel(this._request, {this.onGate});

  final EngineRequest _request;

  /// Called once each time G1 starts waiting for a decision.
  final void Function(PlanGate gate)? onGate;

  /// How long a command may take before the planner's own messages arrive.
  static const _timeout = Duration(seconds: 30);

  /// How long an edit, a proposal decision or a G1 decision may take.
  static const _editTimeout = Duration(minutes: 2);

  /// The live plan, or the newest draft when none is live; null until read. Its `rev` is null when
  /// the project has no plan yet.
  PlanMessage? current;
  String? planError;

  /// Revisions read in full, by number.
  final revs = <int, PlanMessage>{};

  /// The revisions, newest first; null until listed.
  List<PlanRevision>? revisions;
  String? revisionsError;

  /// Gate G1 per request.
  final gates = <String, PlanGate>{};

  /// The proposals, newest first; null until listed.
  List<PlanProposal>? proposals;
  String? proposalsError;

  /// Why accepting or rejecting a proposal failed, by id.
  final proposalErrors = <String, String>{};

  /// The proposals being accepted or rejected.
  final deciding = <String>{};

  /// Clarifying questions waiting for an answer, by request.
  final questions = <String, PlanQuestionsMessage>{};

  /// The planning modes from `list_planning_modes`.
  List<PlanningMode>? modes;

  /// The request the Plan view is about (opened from it), if any.
  String? focusRequest;

  /// The request the planner is running for, and why the last run failed.
  String? planningFor;
  String? runError;

  /// When the planner run was asked for; the `plan` stage run after it is its progress.
  DateTime? runStartedAt;

  /// Whether the planner is drafting a proposal, and why the last one failed.
  bool proposing = false;
  String? proposeError;

  /// The instruction being proposed, and the nodes it is about.
  String? proposingFor;

  /// Whether an edit is being sent.
  bool editing = false;

  /// Whether a G1 decision is being sent, why the last failed, and whether the engine said the
  /// decider isn't allowed (an agent on its own request).
  bool decidingGate = false;
  String? gateError;
  bool gateNotAllowed = false;

  /// Whether edits are kept for *Approve with edits* instead of applied, and those kept.
  bool staging = false;
  final staged = <StagedEdit>[];

  String? _runReq, _proposeReq;
  final _lateErrors = <String, String>{};
  bool _disposed = false;

  bool get planning => planningFor != null;

  /// Points the Plan view at [request] (null: the plan as a whole).
  void focus(String? request) {
    focusRequest = request;
    _notify();
  }

  /// A node another view asked the Plan view to select (the Assignment view's *Open in Plan*);
  /// the Plan view takes it with [takeReveal].
  String? revealNode;

  /// Asks the Plan view to select node [code].
  void reveal(String code) {
    revealNode = code;
    _notify();
  }

  /// The node to select, once.
  String? takeReveal() {
    final c = revealNode;
    revealNode = null;
    return c;
  }

  /// The live plan's revision, if there is one.
  int? get liveRev => current?.liveRev ?? revisions?.where((r) => r.live).firstOrNull?.rev;

  /// The plan shown: the current revision's plan object.
  MimarPlan? get plan => current?.plan;

  /// G1 for the current plan's request.
  PlanGate? get gate {
    final r = current?.request ?? '';
    return gates[r] ?? (r.isEmpty ? null : PlanGate(request: r, rev: current?.rev, status: current?.gate ?? 'none'));
  }

  /// Whether [request] has any revision of the plan.
  bool planned(String request) =>
      (revisions?.any((r) => r.request == request) ?? false) ||
      current?.request == request ||
      revs.values.any((m) => m.request == request);

  /// The open proposals, newest first.
  List<PlanProposal> get openProposals => [
    for (final p in proposals ?? const <PlanProposal>[])
      if (p.open) p,
  ];

  // ---- Messages ----

  /// Folds a planning message (and the planner's `stage_finished`) into the state.
  void apply(EngineMessage m) {
    switch (m) {
      case PlanMessage():
        _setPlan(m);
      case PlanQuestionsMessage():
        if (m.request.isNotEmpty) questions[m.request] = m;
      case PlanRevisionsMessage(:final items):
        revisions = items;
        revisionsError = null;
      case PlanGateMessage(:final gate):
        _setGate(gate);
      case PlanProposalMessage(:final proposal):
        _upsertProposal(proposal);
        if (proposing) {
          proposing = false;
          proposingFor = null;
          proposeError = null;
        }
      case PlanProposalsMessage(:final items):
        proposals = items;
        proposalsError = null;
      case PlanningModesMessage(:final items):
        modes = items;
      case StageFinished(stage: planStageId):
        _runEnded(m);
      case ErrorMessage(:final req?, :final message):
        if (!_lateError(req, message)) return;
      default:
        return;
    }
    _notify();
  }

  void _setPlan(PlanMessage m) {
    final rev = m.rev;
    if (rev != null) revs[rev] = m;
    final cur = current;
    final candidate = m.liveRev == null || rev == m.liveRev || rev == null;
    if (!candidate) return;
    if (cur == null || cur.rev == null || (rev != null && rev >= cur.rev!) || (m.isLive && !cur.isLive)) {
      // A reply that says there's no plan doesn't replace one already shown.
      if (rev == null && cur?.rev != null) return;
      current = m;
      planError = null;
    }
  }

  void _setGate(PlanGate g) {
    final old = gates[g.request];
    gates[g.request] = g;
    if (g.awaiting && (old == null || !old.awaiting || old.rev != g.rev)) onGate?.call(g);
  }

  void _upsertProposal(PlanProposal p) {
    final list = [...?proposals];
    final i = list.indexWhere((x) => x.id == p.id);
    if (i >= 0) {
      list[i] = p;
    } else {
      list.insert(0, p);
    }
    proposals = list;
  }

  void _runEnded(StageFinished m) {
    if (proposing && m.outcome == 'failed') {
      proposing = false;
      proposingFor = null;
      proposeError = m.error ?? 'The planner could not draft a change.';
    }
    if (!planning) return;
    final request = planningFor!;
    planningFor = null;
    switch (m.outcome) {
      case 'failed':
        runError = m.error ?? 'The planner failed.';
      case 'done':
        questions.remove(request);
        _coalesce('plan', load);
        _coalesce('revisions', refreshRevisions);
      default:
        break;
    }
  }

  /// An error that answers a planner run or a proposal after its `ok`; returns whether it did.
  bool _lateError(String req, String message) {
    if (req == _runReq && planning) {
      planningFor = null;
      runError = message;
      return true;
    }
    if (req == _proposeReq && proposing) {
      proposing = false;
      proposingFor = null;
      proposeError = message;
      return true;
    }
    _lateErrors[req] = message;
    if (_lateErrors.length > 20) _lateErrors.remove(_lateErrors.keys.first);
    return false;
  }

  /// Reacts to a `plan.*` or `gate.*` event: reads again what it says changed.
  void onEvent(EventRecord e) {
    final k = e.kind;
    if (!k.startsWith('plan.') && !k.startsWith('gate.')) return;
    final p = e.payload;
    if (k.startsWith('gate.') && p['gate'] != null && p['gate'] != 'G1') return;
    if (k == 'plan.revision_created' || k.startsWith('plan.node.')) {
      if (current != null) _coalesce('plan', load);
      if (revisions != null) _coalesce('revisions', refreshRevisions);
    } else if (k.startsWith('plan.proposal_')) {
      if (proposals != null) _coalesce('proposals', refreshProposals);
    } else if (k.startsWith('gate.')) {
      final request = e.request ?? (p['request'] == null ? null : '${p['request']}');
      _coalesce('gate:${request ?? ''}', () => loadGate(request: request));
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

  /// Reads the live plan (the newest draft when none is live).
  Future<void> load() async {
    final r = await _request(EngineCommand.getPlan(), _timeout);
    switch (r) {
      case PlanMessage():
        _setPlan(r);
        // The current plan is the engine's answer, even when it moved back (a restored revision).
        if (r.rev == null || r.rev == r.liveRev || r.liveRev == null) current = r;
        if (r.request.isNotEmpty && !gates.containsKey(r.request)) _coalesce('gate:${r.request}', loadGate);
      case ErrorMessage(:final message):
        planError = message;
      default:
        planError = 'The engine sent ${r.runtimeType} instead of the plan.';
    }
    _notify();
  }

  /// Reads revision [rev] (once; later calls use the copy); completes with it, or with the error.
  Future<(PlanMessage?, String?)> loadRev(int rev) async {
    final have = revs[rev];
    if (have != null) return (have, null);
    final r = await _request(EngineCommand.getPlan(rev: rev), _timeout);
    switch (r) {
      case PlanMessage():
        if (r.rev != null) revs[r.rev!] = r;
        _notify();
        return (r, null);
      case ErrorMessage(:final message):
        return (null, message);
      default:
        return (null, 'The engine sent ${r.runtimeType} instead of the plan.');
    }
  }

  /// Lists the revisions.
  Future<void> refreshRevisions() async {
    final r = await _request(EngineCommand.listPlanRevisions(), _timeout);
    switch (r) {
      case PlanRevisionsMessage(:final items):
        revisions = items;
        revisionsError = null;
      case ErrorMessage(:final message):
        revisionsError = message;
      default:
        revisionsError = 'The engine sent ${r.runtimeType} instead of the revisions.';
    }
    _notify();
  }

  /// Lists the proposals.
  Future<void> refreshProposals() async {
    final r = await _request(EngineCommand.listPlanProposals(), _timeout);
    switch (r) {
      case PlanProposalsMessage(:final items):
        proposals = items;
        proposalsError = null;
      case ErrorMessage(:final message):
        proposalsError = message;
      default:
        proposalsError = 'The engine sent ${r.runtimeType} instead of the proposals.';
    }
    _notify();
  }

  /// Reads G1 for [request] (default the live plan's).
  Future<void> loadGate({String? request}) async {
    final r = await _request(EngineCommand.getPlanGate(request: request), _timeout);
    if (r is PlanGateMessage) {
      _setGate(r.gate);
      _notify();
    }
  }

  /// Lists the planning modes (once).
  Future<void> loadModes() async {
    if (modes != null) return;
    final r = await _request(EngineCommand.listPlanningModes(), _timeout);
    if (r is PlanningModesMessage) {
      modes = r.items;
      _notify();
    }
  }

  /// What changes from revision [from] to [to]; completes with the diff, or with the error.
  Future<(PlanDiff?, String?)> diff(int from, int to) async {
    final r = await _request(EngineCommand.diffPlan(from, to), _timeout);
    return switch (r) {
      PlanDiffMessage(:final diff) => (diff, null),
      ErrorMessage(:final message) => (null, message),
      _ => (null, 'The engine sent ${r.runtimeType} instead of the diff.'),
    };
  }

  // ---- Planning ----

  /// Runs the planner on [request]; completes with the engine's error (such as `busy`), or null
  /// once it started. Its progress, questions and plan arrive as messages.
  Future<String?> start(String request, {String? mode, String? clarification, String? feedback}) =>
      _run(request, EngineCommand.planRequest(request, mode: mode, clarification: clarification, feedback: feedback));

  /// Answers the questions for [request] (blank answers count as skipped), then plans.
  Future<String?> answer(
    String request, {
    Map<String, String> answers = const {},
    List<String> skip = const [],
    bool skipAll = false,
  }) {
    final given = {
      for (final e in answers.entries)
        if (e.value.trim().isNotEmpty && !skip.contains(e.key)) e.key: e.value.trim(),
    };
    return _run(
      request,
      EngineCommand.answerPlanQuestions(request, answers: skipAll ? const {} : given, skip: skip, skipAll: skipAll),
    );
  }

  Future<String?> _run(String request, EngineCommand c) async {
    if (planning) return null;
    planningFor = request;
    runError = null;
    runStartedAt = DateTime.now();
    _notify();
    final r = await _request(c, _timeout);
    String? err;
    switch (r) {
      case OkMessage(:final req):
        _runReq = req;
        final late = req == null ? null : _lateErrors.remove(req);
        if (late != null && planning) {
          planningFor = null;
          runError = late;
        }
      case ErrorMessage(:final message):
        err = message;
      default:
        break;
    }
    if (err != null) {
      planningFor = null;
      runError = err;
    } else if (c.cmd == 'answer_plan_questions') {
      questions.remove(request);
    }
    _notify();
    return err;
  }

  /// Follows a planner run started by someone else (G2 sent the plan back) for [request], whose
  /// messages answer [req].
  void expectRun(String request, String? req) {
    if (planning) return;
    planningFor = request.isEmpty ? (current?.request ?? '') : request;
    runError = null;
    runStartedAt = DateTime.now();
    _runReq = req;
    final late = req == null ? null : _lateErrors.remove(req);
    if (late != null) {
      planningFor = null;
      runError = late;
    }
    _notify();
  }

  /// Forgets the last run error.
  void clearRunError() {
    runError = null;
    _notify();
  }

  // ---- Editing ----

  /// Sends [ops] as a patch on the live revision (or keeps them for G1 while [staging]); after a
  /// new live revision the plan and the revisions are read again.
  Future<PlanEditResult> edit(List<PlanOp> ops, {String summary = '', String? label}) async {
    if (staging) {
      staged.add(StagedEdit(label ?? summary, ops));
      _notify();
      return const PlanEditResult(staged: true);
    }
    editing = true;
    _notify();
    final r = await _request(
      EngineCommand.editPlan(PlanPatch(baseRev: liveRev, summary: summary, ops: ops)),
      _editTimeout,
    );
    editing = false;
    final PlanEditResult result;
    switch (r) {
      case PlanEditedMessage():
        result = r.draft ? PlanEditResult(rev: r.rev, draft: r.validation) : PlanEditResult(rev: r.rev);
      case ErrorMessage(:final message, :final code):
        result = PlanEditResult(error: message, conflict: code == 'conflict');
      default:
        result = PlanEditResult(error: 'The engine sent ${r.runtimeType} instead of the new revision.');
    }
    _notify();
    if (result.ok || result.conflict) {
      await Future.wait([load(), refreshRevisions()]);
    } else if (result.draft != null) {
      await refreshRevisions();
    }
    return result;
  }

  /// Starts or stops keeping edits for *Approve with edits*; stopping drops those kept.
  void setStaging(bool on) {
    staging = on;
    if (!on) staged.clear();
    _notify();
  }

  /// Drops kept edit [i].
  void unstage(int i) {
    if (i < 0 || i >= staged.length) return;
    staged.removeAt(i);
    _notify();
  }

  // ---- Proposals ----

  /// Asks the planner for a patch doing [instruction] about [nodes]; completes with the error, or
  /// null once it started. The proposal arrives as `plan_proposal`.
  Future<String?> propose(String instruction, {List<String> nodes = const []}) async {
    final text = instruction.trim();
    if (text.isEmpty || proposing) return null;
    proposing = true;
    proposingFor = text;
    proposeError = null;
    _notify();
    final r = await _request(EngineCommand.proposePlanEdit(text, nodes: nodes), _editTimeout);
    String? err;
    switch (r) {
      case PlanProposalMessage():
        apply(r);
      case OkMessage(:final req):
        _proposeReq = req;
        final late = req == null ? null : _lateErrors.remove(req);
        if (late != null && proposing) err = late;
      case ErrorMessage(:final message):
        err = message;
      default:
        break;
    }
    if (err != null) {
      proposing = false;
      proposingFor = null;
      proposeError = err;
    }
    _notify();
    return err;
  }

  /// Accepts proposal [id]: its patch makes a new revision; completes with the error, or null.
  Future<String?> accept(String id) async {
    if (deciding.contains(id)) return null;
    deciding.add(id);
    proposalErrors.remove(id);
    _notify();
    final r = await _request(EngineCommand.acceptPlanProposal(id), _editTimeout);
    deciding.remove(id);
    String? err;
    switch (r) {
      case PlanEditedMessage() when r.draft:
        err = r.validation.findings.isEmpty
            ? 'The change breaks a rule; it was saved as draft revision ${r.rev}.'
            : r.validation.findings.map((f) => '${f.rule}: ${f.message}').join('\n');
      case PlanEditedMessage():
        break;
      case ErrorMessage(:final message):
        err = message;
      default:
        err = 'The engine sent ${r.runtimeType} instead of the new revision.';
    }
    if (err != null) proposalErrors[id] = err;
    _notify();
    await Future.wait([refreshProposals(), if (err == null) load(), refreshRevisions()]);
    return err;
  }

  /// Rejects proposal [id] with an optional [comment].
  Future<String?> reject(String id, {String? comment}) async {
    if (deciding.contains(id)) return null;
    deciding.add(id);
    proposalErrors.remove(id);
    _notify();
    final r = await _request(EngineCommand.rejectPlanProposal(id, comment: comment), _timeout);
    deciding.remove(id);
    String? err;
    if (r is ErrorMessage) {
      err = r.message;
      proposalErrors[id] = err;
    }
    _notify();
    await refreshProposals();
    return err;
  }

  // ---- Gate G1 ----

  /// Decides G1 for the current plan's request: `approve`, `approve_with_edits` (the kept edits),
  /// `send_back` (with [comment]; the planner runs again) or `cancel`. Completes with the error, or null.
  Future<String?> decide(String decision, {String? comment}) async {
    if (decidingGate) return null;
    final request = current?.request;
    decidingGate = true;
    gateError = null;
    gateNotAllowed = false;
    _notify();
    final patch = decision == 'approve_with_edits'
        ? PlanPatch(
            baseRev: liveRev,
            summary: [for (final e in staged) e.label].where((l) => l.isNotEmpty).join('; '),
            ops: [for (final e in staged) ...e.ops],
          )
        : null;
    final r = await _request(
      EngineCommand.decidePlanGate(
        decision,
        request: request == null || request.isEmpty ? null : request,
        comment: comment,
        patch: patch,
      ),
      _editTimeout,
    );
    decidingGate = false;
    String? err;
    switch (r) {
      case PlanGateMessage(:final gate, req: final gateReq):
        _setGate(gate);
        if (decision == 'approve_with_edits') {
          staging = false;
          staged.clear();
        }
        if (decision == 'send_back' && request != null && request.isNotEmpty) {
          planningFor = request;
          runError = null;
          runStartedAt = DateTime.now();
          // The engine starts the new run under the same req: its `ok`, or an `error` if it can't.
          _runReq = gateReq;
          final late = gateReq == null ? null : _lateErrors.remove(gateReq);
          if (late != null) {
            planningFor = null;
            runError = late;
          }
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
