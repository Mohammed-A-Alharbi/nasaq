import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// Al-Banna's stage id in `list_stages`.
const buildStageId = 'build';

/// Who decides a B-gate from this app: the person at the keyboard (never an agent).
const localPerson = 'user:local';

/// What became of an execution command: the engine's [error] and its [code] (`busy`,
/// `not_allowed`, `conflict`, `failed`).
final class ExecutionResult {
  const ExecutionResult({this.error, this.code});
  final String? error, code;

  bool get ok => error == null;
  bool get busy => code == 'busy';
  bool get notAllowed => code == 'not_allowed';
  bool get conflict => code == 'conflict';
}

/// What this app saw of one brick's current attempt as it went: the builder's steps, the latest
/// budget, the self-check's and verification's check results, and the verdict.
class BrickLive {
  BrickLive(this.attempt);

  /// The attempt these belong to.
  final int attempt;
  final steps = <BuildStep>[];
  BudgetMessage? budget;

  /// Check results by layer (`self`, `1`), then by check id, in the order they ended.
  final checks = <String, Map<String, CheckResult>>{};
  VerdictMessage? verdict;

  /// Approval steps answered from here, by id.
  final answered = <String>{};

  /// The approval steps still waiting for an answer.
  Iterable<BuildStep> get pendingApprovals =>
      steps.where((s) => s.kind == 'approval' && !answered.contains(s.id) && !_ended(s.id));

  /// A tool with the approval's id ended (answered elsewhere, or refused).
  bool _ended(String id) => steps.any((s) => s.kind == 'tool' && s.phase == 'end' && s.id == id);

  /// The checks of [layer] in the order they ended.
  List<CheckResult> layer(String layer) => [...?checks[layer]?.values];
}

/// One brick at a time (M8): the newest run with its bricks, the live build of each brick's
/// current attempt, the review queue, brick details and evidence packs, and the commands that
/// start, stop, decide, send back, retry and skip. The engine does all of it; this keeps its last
/// answers and folds `run`, `brick_state`, `build_step`, `budget`, `check_result`, `verdict` and
/// `brick_gate` in as they come.
class ExecutionModel extends ChangeNotifier {
  ExecutionModel(this._request, {this.onGate, this.onBrickMoved});

  final EngineRequest _request;

  /// Called each time a B-gate starts waiting for a person.
  final void Function(String brick, BrickGate gate)? onGate;

  /// Called when a brick moves, so the plan reads its statuses again.
  final void Function(String brick, String to)? onBrickMoved;

  static const _timeout = Duration(seconds: 30);

  /// The run on screen (the newest by default), and why it couldn't be read.
  ExecutionRun? run;
  String? loadError;
  bool loaded = false;

  /// False once the engine answered `get_run` with `unknown_command`: an engine before M8.
  bool supported = true;

  /// The runs (`list_runs`), newest first; null until read.
  List<RunListItem>? runs;

  /// The bricks waiting for a person; null until read.
  List<ReviewQueueItem>? queue;

  /// A stop was asked for and the run hasn't stopped yet.
  bool stopping = false;

  /// The brick shown in the Run view.
  String? selected;

  /// Each brick's current attempt as it went, by brick.
  final live = <String, BrickLive>{};

  /// Each brick's details (`get_brick_run`), its evidence (`get_evidence`), and its dry run.
  final details = <String, BrickRunMessage>{};
  final evidence = <String, EvidenceMessage>{};
  final preflights = <String, RunPreflightMessage>{};

  /// Bricks with a command on its way, and the last refusal of a command on each.
  final _busy = <String>{};
  final results = <String, ExecutionResult>{};

  bool _disposed = false;

  /// A command on [brick] is on its way.
  bool busyWith(String brick) => _busy.contains(brick);

  /// A brick of the run is being built or verified now.
  bool get working => run?.bricks.any((b) => b.running) ?? false;

  /// The brick run of [brick]: in the run on screen, else from its details.
  BrickRun? brick(String brick) => run?.brick(brick) ?? details[brick]?.brick;

  /// What this app saw of [brick]'s current attempt.
  BrickLive? liveOf(String brick) => live[brick];

  /// The gates waiting for a person in the run on screen.
  int get waitingCount => queue?.length ?? run?.waiting.length ?? 0;

  /// Selects [brick] and reads its details and evidence.
  void select(String? brick) {
    if (selected == brick) return;
    selected = brick;
    _notify();
    if (brick == null) return;
    loadBrick(brick);
    if (run?.brick(brick) == null) {
      // Not in the run on screen: whether it can start, and what it would do.
      preflight(brick);
    } else {
      loadEvidence(brick);
    }
  }

  // ---- Messages ----

  /// Folds an execution message into the state.
  void apply(EngineMessage m) {
    switch (m) {
      case RunMessage():
        _applyRun(m);
      case RunsMessage(:final items):
        runs = items;
      case ReviewQueueMessage(:final items):
        queue = items;
      case RunPreflightMessage():
        preflights[m.brick] = m;
      case BrickStateMessage():
        _applyState(m);
      case BuildStepMessage():
        _liveFor(m.brick, m.attempt).steps.add(m.step);
      case BudgetMessage():
        _liveFor(m.brick, m.attempt).budget = m;
      case CheckResultMessage():
        _liveFor(m.brick, m.attempt).checks.putIfAbsent(m.layer, () => {})[m.check.id] = m.check;
      case VerdictMessage():
        _liveFor(m.brick, m.attempt).verdict = m;
        loadEvidence(m.brick);
      case BrickGateMessage():
        _applyGate(m);
      case BrickRunMessage():
        details[m.brick.brick] = m;
      case EvidenceMessage():
        _keepEvidence(m);
      default:
        return;
    }
    _notify();
  }

  void _applyRun(RunMessage m) {
    final next = m.run;
    if (next == null) {
      // `get_run` with no run yet.
      if (m.req != null) run = null;
      loaded = true;
      return;
    }
    final cur = run;
    run = cur != null && cur.id == next.id && m.raw != null ? cur.mergedWith(m.raw!) : next;
    if (!run!.running) stopping = false;
    loaded = true;
    loadError = null;
    supported = true;
    if (m.change == 'waiting' || m.change == 'finished' || m.change == 'stopped') loadQueue();
  }

  void _applyState(BrickStateMessage m) {
    final cur = run;
    if (cur == null || (m.run.isNotEmpty && cur.id != m.run)) {
      // A run this app hasn't read yet: read it.
      load();
    } else {
      final b = cur.brick(m.brick) ?? BrickRun(brick: m.brick);
      run = cur.withBrick(b.moved(m.to, attempt: m.attempt, reason: m.reason, unix: m.unix));
    }
    if (m.to == 'dispatched') live[m.brick] = BrickLive(m.attempt);
    if (m.to == 'done' || m.to == 'skipped' || m.to == 'blocked' || m.to == 'rework' || m.to == 'in_review') {
      loadQueue();
    }
    onBrickMoved?.call(m.brick, m.to);
  }

  void _applyGate(BrickGateMessage m) {
    final cur = run;
    if (cur != null && (m.run.isEmpty || cur.id == m.run)) {
      final b = cur.brick(m.brick) ?? BrickRun(brick: m.brick);
      run = cur.withBrick(b.withGate(m.gate));
    }
    if (m.gate.awaiting) onGate?.call(m.brick, m.gate);
    loadQueue();
  }

  BrickLive _liveFor(String brick, int attempt) {
    final cur = live[brick];
    if (cur != null && (attempt == 0 || cur.attempt == attempt)) return cur;
    return live[brick] = BrickLive(attempt);
  }

  /// Reads the run again after an event about runs, bricks or B-gates from another front end.
  void onEvent(EventRecord e) {
    final k = e.kind;
    if (!loaded) return;
    if (k.startsWith('run.') || k == 'brick.merged' || (k.startsWith('gate.') && e.payload['gate'] == 'B')) {
      load();
    }
  }

  // ---- Reading ----

  /// Reads the run on screen (the newest when [runId] is null) and the review queue.
  Future<void> load({String? runId}) async {
    final r = await _request(EngineCommand.getRun(run: runId ?? run?.id), _timeout);
    switch (r) {
      case RunMessage():
        run = r.run;
        loaded = true;
        loadError = null;
        supported = true;
      case ErrorMessage(:final code) when code == 'unknown_command':
        supported = false;
        loaded = true;
      case ErrorMessage(:final message):
        loadError = message;
        loaded = true;
      default:
        // An engine before M8 answers with `ok`: nothing to show.
        supported = false;
        loaded = true;
    }
    _notify();
    if (supported) await loadQueue();
  }

  /// Reads the runs.
  Future<void> loadRuns() async {
    final r = await _request(EngineCommand.listRuns(), _timeout);
    if (r is RunsMessage) {
      runs = r.items;
      _notify();
    }
  }

  /// Reads the review queue.
  Future<void> loadQueue() async {
    final r = await _request(EngineCommand.listReviewQueue(), _timeout);
    if (r is ReviewQueueMessage) {
      queue = r.items;
      _notify();
    }
  }

  /// Reads [brick]'s run, contract, assignment, checks, review and report.
  Future<void> loadBrick(String brick) async {
    final r = await _request(EngineCommand.getBrickRun(brick), _timeout);
    if (r is BrickRunMessage) {
      details[brick] = r;
      _notify();
    }
  }

  /// Reads [brick]'s evidence pack ([diff]: with the patch).
  Future<void> loadEvidence(String brick, {bool diff = false}) async {
    final r = await _request(EngineCommand.getEvidence(brick, diff: diff), _timeout);
    if (r is EvidenceMessage) {
      _keepEvidence(r);
      _notify();
    }
  }

  /// Keeps [r]; a pack read without the patch keeps the patch read before, if it is the same
  /// attempt.
  void _keepEvidence(EvidenceMessage r) {
    final old = evidence[r.brick];
    evidence[r.brick] =
        r.diff == null &&
            old?.diff != null &&
            old?.evidence?.attempt == r.evidence?.attempt &&
            old?.evidence?.run == r.evidence?.run
        ? EvidenceMessage(
            req: r.req,
            brick: r.brick,
            path: r.path,
            evidence: r.evidence,
            files: r.files,
            diff: old!.diff,
          )
        : r;
  }

  /// Asks the engine whether [brick] can start, and what it would do (nothing is written).
  Future<RunPreflightMessage?> preflight(String brick) async {
    final r = await _request(EngineCommand.runStart(brick, dryRun: true), _timeout);
    if (r is RunPreflightMessage) {
      preflights[brick] = r;
      results.remove(brick);
      _notify();
      return r;
    }
    if (r is ErrorMessage) {
      results[brick] = ExecutionResult(error: r.message, code: r.code);
      _notify();
    }
    return null;
  }

  // ---- Commands ----

  /// The run on screen when [brick] is in it; otherwise the engine picks the newest run with it.
  String? _runOf(String brick) => run?.brick(brick) == null ? null : run?.id;

  Future<ExecutionResult> _act(String brick, EngineCommand c, {bool reload = false}) async {
    if (!_busy.add(brick)) return const ExecutionResult(error: 'busy', code: 'busy');
    results.remove(brick);
    _notify();
    final r = await _request(c, _timeout);
    _busy.remove(brick);
    final ExecutionResult result = switch (r) {
      ErrorMessage(:final message, :final code) => ExecutionResult(error: message, code: code),
      _ => const ExecutionResult(),
    };
    if (!result.ok) results[brick] = result;
    _notify();
    // A gate or brick that moved on elsewhere is read again.
    if (result.conflict || (result.ok && reload)) await load();
    return result;
  }

  /// Builds [brick] in a run; its messages arrive as it goes.
  Future<ExecutionResult> start(String brick) async {
    selected = brick;
    live.remove(brick);
    final r = await _act(brick, EngineCommand.runStart(brick, by: localPerson));
    if (r.ok) {
      preflights.remove(brick);
      if (run == null || run!.brick(brick) == null) await load();
    }
    return r;
  }

  /// Stops the run after the builder's current step.
  Future<ExecutionResult> stop() async {
    final cur = run;
    if (cur == null) return const ExecutionResult(error: 'no run');
    final r = await _act(cur.id, EngineCommand.runStop(run: cur.id));
    if (r.ok && cur.running) {
      stopping = true;
      _notify();
    }
    return r;
  }

  /// Decides [brick]'s B-gate [gate]: `approve`, `send_back` (with [comment]) or `cancel`.
  Future<ExecutionResult> decide(String brick, String gate, String decision, {String? comment}) => _act(
    brick,
    EngineCommand.decideBrickGate(
      brick,
      gate: gate,
      decision: decision,
      comment: comment,
      by: localPerson,
      run: _runOf(brick),
    ),
  );

  /// Sends blocked [brick] back to the builder with [note].
  Future<ExecutionResult> sendBack(String brick, String note) =>
      _act(brick, EngineCommand.sendBackBrick(brick, note, run: _runOf(brick)));

  /// Starts a new attempt of [brick].
  Future<ExecutionResult> retry(String brick, {String? note}) =>
      _act(brick, EngineCommand.retryBrick(brick, note: note, run: _runOf(brick)));

  /// Takes [brick] out of the run.
  Future<ExecutionResult> skip(String brick, String reason) =>
      _act(brick, EngineCommand.skipBrick(brick, reason, run: _runOf(brick)));

  /// Answers the builder's approval step [id] on [brick].
  Future<ExecutionResult> answerStep(String brick, String id, ApprovalDecision decision) async {
    final cur = run;
    if (cur == null) return const ExecutionResult(error: 'no run');
    live[brick]?.answered.add(id);
    final r = await _act(brick, EngineCommand.approveBuildStep(run: cur.id, brick: brick, id: id, decision: decision));
    if (!r.ok) live[brick]?.answered.remove(id);
    _notify();
    return r;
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
