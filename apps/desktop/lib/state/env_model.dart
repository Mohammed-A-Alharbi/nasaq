import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';
import 'setup_model.dart' show EngineRequest;

/// Al-Muassis's stage id in `list_stages` and its `stage_*` messages.
const envStageId = 'init';

/// What became of a retry, a skip, an isolation change or a gate decision: the engine's [error],
/// [notAllowed] when it refused on principle (a step that can't be skipped, lowering isolation
/// without confirming, an agent deciding its own G3, approving a blocked plan).
final class EnvResult {
  const EnvResult({this.error, this.notAllowed = false, this.conflict = false});
  final String? error;
  final bool notAllowed, conflict;

  bool get ok => error == null;
}

/// The project's environment (Al-Muassis): the last detection, the current environment plan with
/// each step's journal state, gate G3, apply runs and their live steps, the readiness report, the
/// environment files and drift. The engine detects, plans, decides what is blocked and applies; this
/// keeps its last answers, folds `env_step` messages in as they come, and reads again when an
/// `env.*` or G3 `gate.*` event says something changed.
class EnvModel extends ChangeNotifier {
  EnvModel(this._request, {this.onGate});

  final EngineRequest _request;

  /// Called once each time G3 starts waiting for a decision.
  final void Function(EnvGate gate)? onGate;

  static const _timeout = Duration(seconds: 30);
  static const _longTimeout = Duration(minutes: 2);

  /// The last detection, and why it failed.
  EnvDetection? detection;
  String? detectError;
  bool detecting = false;

  /// The current plan with its journal (`get_env_plan`); its `plan` is null when there's none yet.
  EnvPlanMessage? current;
  String? loadError;

  /// The journal of the current plan, by step id, kept live from `env_step` messages.
  final journal = <String, EnvStepState>{};

  /// Gate G3; null until read.
  EnvGate? gate;

  /// The newest readiness report (null when there's none yet), its Markdown, and whether it was read.
  ReadinessReport? readiness;
  String? readinessMarkdown;
  bool readinessLoaded = false;

  /// `env.toml`, `env.lock` and the container definition; null until read.
  EnvFilesMessage? files;

  /// The last drift check; null until asked.
  EnvDriftMessage? drift;

  /// Whether a plan is being made, and why the last attempt failed.
  bool planning = false;
  String? planError;

  /// Whether an apply run is going (from `env_apply` or a retry until its `env_applied`), its run
  /// id, when it was asked for, why it couldn't start, and the last run's end.
  bool applying = false;
  String? applyError;
  String? applyRun;
  DateTime? applyStartedAt;
  EnvAppliedMessage? lastApplied;

  /// A stop was asked for and the run hasn't ended yet.
  bool stopping = false;

  /// The run you stopped ended before this step (null once another run starts).
  String? pausedBefore;

  /// The last apply stopped because G3 waits.
  bool waitsForGate = false;

  /// The step running now.
  String? runningStep;

  /// Steps a retry or skip is being sent for, and the last refusal per step.
  final stepBusy = <String>{};
  final stepResults = <String, EnvResult>{};

  /// Whether a G3 decision is being sent, why the last failed, and whether the engine said the
  /// decider isn't allowed.
  bool decidingGate = false;
  String? gateError;
  bool gateNotAllowed = false;

  /// Whether *Approve with changes* is being prepared, and the steps it leaves out.
  bool staging = false;
  final stagedRemove = <String>{};

  /// Whether an isolation change is being sent, and the last refusal.
  bool settingIsolation = false;
  EnvResult? isolationResult;

  String? _applyReq;
  final _lateErrors = <String, String>{};
  bool _disposed = false;

  /// The current environment plan, if there is one.
  EnvPlan? get plan => current?.plan;

  /// Step [id]'s journal state (`pending` when the journal has nothing for it).
  EnvStepState stateOf(String id) => journal[id] ?? EnvStepState(id: id);

  /// G3's status for the current plan.
  String get gateStatus => gate?.status ?? current?.gate ?? 'none';

  /// Why *Approve* is refused now: the gate's reasons, else the plan's.
  List<String> get blocked {
    final g = gate?.blocked ?? const <String>[];
    return g.isNotEmpty ? g : (plan?.blocked ?? const []);
  }

  /// What to do instead of a blocked plan: the gate's options, else the plan's.
  List<EnvOption> get options {
    final g = gate?.options ?? const <EnvOption>[];
    return g.isNotEmpty ? g : (plan?.options ?? const []);
  }

  /// The isolation in force for the current plan.
  EnvIsolation get isolation => plan?.isolation ?? gate?.isolation ?? const EnvIsolation();

  /// How many of the plan's steps are done or skipped.
  int get settledCount => plan == null ? 0 : plan!.steps.where((s) => stateOf(s.id).settled).length;

  /// Every step is done or skipped.
  bool get allSettled => plan != null && plan!.steps.every((s) => stateOf(s.id).settled);

  /// The first step that stopped the last run (failed or waiting for a person), if any.
  EnvStep? get stoppedAt => plan?.steps.where((s) => stateOf(s.id).stopped).firstOrNull;

  /// A step the journal says was running while no run is going: the engine stopped mid-step (a
  /// crash, a reboot); the next apply checks it again and goes on.
  EnvStep? get interrupted => applying ? null : plan?.steps.where((s) => stateOf(s.id).state == 'running').firstOrNull;

  /// The newest readiness report is for the current plan.
  bool get readinessCurrent {
    final r = readiness;
    return r != null && (r.plan == null || plan == null || r.plan == plan!.id);
  }

  /// The project is ready: the current plan's readiness report says so.
  bool get ready => readinessCurrent && readiness!.ready;

  // ---- Messages ----

  /// Folds an environment message (and the `init` stage's `stage_finished`) into the state.
  void apply(EngineMessage m) {
    switch (m) {
      case EnvDetectionMessage(:final detection):
        this.detection = detection;
        detectError = null;
      case EnvPlanMessage():
        if (!_setCurrent(m)) return;
      case EnvGateMessage(:final gate):
        _setGate(gate);
      case EnvStepMessage():
        _onStep(m);
      case EnvAppliedMessage():
        _onApplied(m);
      case ReadinessMessage():
        readiness = m.report;
        readinessMarkdown = m.markdown;
        readinessLoaded = true;
      case EnvFilesMessage():
        files = m;
      case EnvDriftMessage():
        drift = m;
      case StageFinished(stage: envStageId):
        _stageEnded(m);
      case ErrorMessage(:final req?, :final message):
        if (!_lateError(req, message)) return;
      default:
        return;
    }
    _notify();
  }

  /// Takes [m] as the current plan unless it is a dry run or an older plan; returns whether it did.
  bool _setCurrent(EnvPlanMessage m) {
    if (m.dryRun) return false;
    final cur = plan;
    final next = m.plan;
    if (cur != null && next != null && next.id < cur.id) return false;
    if (next == null || cur?.id != next.id) journal.clear();
    current = m;
    loadError = null;
    for (final s in m.steps) {
      // A live step's progress is newer than a journal read while it runs.
      if (applying && s.id == runningStep && s.state == 'running') continue;
      journal[s.id] = s;
    }
    return true;
  }

  void _setGate(EnvGate g) {
    final old = gate;
    gate = g;
    if (g.awaiting && (old == null || !old.awaiting || old.plan != g.plan)) onGate?.call(g);
  }

  void _onStep(EnvStepMessage m) {
    if (m.plan != null && plan != null && m.plan != plan!.id) return;
    final prev = journal[m.step];
    final s = m.asState;
    journal[m.step] = EnvStepState(
      id: m.step,
      state: s.state,
      attempts: s.attempts > 0 ? s.attempts : (prev?.attempts ?? 0),
      evidence: s.evidence ?? (s.state == 'running' ? null : prev?.evidence),
      error: s.error ?? (s.state == 'running' ? null : prev?.error),
      // A progress message without output keeps the tail so far.
      outputTail: s.outputTail ?? (s.state == 'running' ? prev?.outputTail : null),
      ask: s.ask,
      diagnosis: s.diagnosis,
      message: s.message,
      reason: prev?.reason,
    );
    if (m.state == 'running') {
      runningStep = m.step;
      if (!applying) {
        // A run this view didn't start (a retry from elsewhere): follow it.
        applying = true;
        applyRun = m.run;
      }
    } else if (runningStep == m.step) {
      runningStep = null;
    }
  }

  void _onApplied(EnvAppliedMessage m) {
    applying = false;
    stopping = false;
    runningStep = null;
    lastApplied = m;
    // `stage_finished` said whether it waits for G3; a run that went on doesn't.
    if (m.outcome != 'needs_input') waitsForGate = false;
    for (final s in m.steps) {
      journal[s.id] = s;
    }
    pausedBefore = m.outcome == 'stopped'
        ? plan?.steps.where((s) => !const {'done', 'skipped'}.contains(stateOf(s.id).state)).firstOrNull?.id
        : null;
    _coalesce('gate', loadGate);
    if (m.outcome == 'done' || m.ready) _coalesce('readiness', loadReadiness);
  }

  void _stageEnded(StageFinished m) {
    waitsForGate = m.outcome == 'needs_input' && m.questions.contains('G3');
    if (!applying) return;
    // `env_applied` follows; when it doesn't (an older engine), the run is over anyway.
    applying = false;
    runningStep = null;
    if (m.outcome == 'failed' && m.error != null && stoppedAt == null) applyError = m.error;
    _coalesce('current', load);
    _coalesce('gate', loadGate);
    if (m.outcome == 'done') _coalesce('readiness', loadReadiness);
  }

  bool _lateError(String req, String message) {
    if (req == _applyReq && applying) {
      applying = false;
      applyError = message;
      return true;
    }
    _lateErrors[req] = message;
    if (_lateErrors.length > 20) _lateErrors.remove(_lateErrors.keys.first);
    return false;
  }

  /// Reacts to an `env.*` or G3 `gate.*` event: reads again what it says changed.
  void onEvent(EventRecord e) {
    final k = e.kind;
    if (k == 'env.plan_created' || k == 'env.isolation_changed') {
      _coalesce('current', load);
      _coalesce('gate', loadGate);
    } else if (k.startsWith('env.step.')) {
      // This engine's own runs arrive as `env_step`; another process's are read from the journal.
      if (!applying && current != null) _coalesce('current', load);
    } else if (k == 'env.readiness') {
      _coalesce('readiness', loadReadiness);
    } else if (k == 'env.lock_written') {
      if (files != null) _coalesce('files', loadFiles);
    } else if (k.startsWith('gate.') && e.payload['gate'] == 'G3') {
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

  /// Reads the current plan and its journal (and G3 the first time).
  Future<void> load() async {
    final r = await _request(EngineCommand.getEnvPlan(), _timeout);
    switch (r) {
      case EnvPlanMessage():
        if (!r.dryRun) {
          // The current one is the engine's answer, even when it moved back.
          if (r.plan == null || plan?.id != r.plan!.id) {
            current = null;
            journal.clear();
          }
          _setCurrent(r);
        }
        if (gate == null) _coalesce('gate', loadGate);
      case ErrorMessage(:final message):
        loadError = message;
      default:
        loadError = 'The engine sent ${r.runtimeType} instead of the environment plan.';
    }
    _notify();
  }

  /// Reads G3.
  Future<void> loadGate() async {
    final r = await _request(EngineCommand.getEnvGate(), _timeout);
    if (r is EnvGateMessage) {
      _setGate(r.gate);
      _notify();
    }
  }

  /// Reads the newest readiness report.
  Future<void> loadReadiness() async {
    final r = await _request(EngineCommand.getReadiness(), _timeout);
    if (r is ReadinessMessage) apply(r);
  }

  /// Reads `env.toml`, `env.lock` and the container definition.
  Future<void> loadFiles() async {
    final r = await _request(EngineCommand.getEnv(), _timeout);
    if (r is EnvFilesMessage) apply(r);
  }

  /// Detects what is installed (nothing is changed).
  Future<void> detect() async {
    if (detecting) return;
    detecting = true;
    _notify();
    final r = await _request(EngineCommand.envDetect(), _longTimeout);
    detecting = false;
    switch (r) {
      case EnvDetectionMessage():
        detection = r.detection;
        detectError = null;
      case ErrorMessage(:final message):
        detectError = message;
      default:
        detectError = 'The engine sent ${r.runtimeType} instead of the detection.';
    }
    _notify();
  }

  /// Compares `env.lock` with what is found now.
  Future<void> checkDrift() async {
    final r = await _request(EngineCommand.envDrift(), _longTimeout);
    if (r is EnvDriftMessage) apply(r);
  }

  /// Reads everything the Environment view shows (detection only the first time).
  Future<void> loadAll() =>
      Future.wait([load(), loadGate(), loadReadiness(), if (detection == null && !detecting) detect()]);

  // ---- Planning and applying ----

  /// Detects and plans; completes with the engine's error (MIMAR+ not approved at G2), or null.
  Future<String?> makePlan({bool dryRun = false}) async {
    if (planning) return null;
    planning = true;
    planError = null;
    _notify();
    final r = await _request(EngineCommand.envPlan(dryRun: dryRun ? true : null), _longTimeout);
    planning = false;
    String? err;
    switch (r) {
      case EnvPlanMessage():
        _setCurrent(r);
      case ErrorMessage(:final message):
        err = message;
      default:
        err = 'The engine sent ${r.runtimeType} instead of the environment plan.';
    }
    planError = err;
    _notify();
    if (err == null) {
      // The plan detects first: show what it found.
      _coalesce('detect', detect);
      _coalesce('gate', loadGate);
    }
    return err;
  }

  /// Runs the stage `init`; completes with the engine's error (`busy`), or null once it started.
  /// Its steps arrive as `env_step` messages.
  Future<String?> start({bool diagnose = true}) =>
      _run(EngineCommand.envApply(diagnose: diagnose ? null : false), null);

  /// Asks the running apply to stop after the step it is on; the run ends with `stopped`.
  Future<String?> stop() async {
    if (!applying || stopping) return null;
    stopping = true;
    _notify();
    final r = await _request(EngineCommand.envStop(), _timeout);
    if (r is ErrorMessage) {
      stopping = false;
      _notify();
      return r.message;
    }
    return null;
  }

  /// Sets [step] back to pending and applies again from there.
  Future<String?> retry(String step) => _run(EngineCommand.retryEnvStep(step), step);

  Future<String?> _run(EngineCommand c, String? step) async {
    if (applying) return null;
    applying = true;
    stopping = false;
    pausedBefore = null;
    applyError = null;
    waitsForGate = false;
    applyStartedAt = DateTime.now();
    if (step != null) {
      stepBusy.add(step);
      stepResults.remove(step);
    }
    _notify();
    final r = await _request(c, _timeout);
    if (step != null) stepBusy.remove(step);
    String? err;
    switch (r) {
      case OkMessage(:final req, :final run):
        _applyReq = req;
        applyRun = run;
        final late = req == null ? null : _lateErrors.remove(req);
        if (late != null) err = late;
      case ErrorMessage(:final message, :final code):
        err = message;
        if (step != null) stepResults[step] = EnvResult(error: message, notAllowed: code == 'not_allowed');
      default:
        break;
    }
    if (err != null) {
      applying = false;
      applyError = err;
    }
    _notify();
    return err;
  }

  /// Marks [step] skipped with [reason]; completes with the result (`not_allowed` for a done
  /// step, readiness and lock).
  Future<EnvResult> skip(String step, String reason) async {
    if (stepBusy.contains(step)) return const EnvResult(error: 'busy');
    stepBusy.add(step);
    stepResults.remove(step);
    _notify();
    final r = await _request(EngineCommand.skipEnvStep(step, reason), _timeout);
    stepBusy.remove(step);
    final EnvResult result;
    switch (r) {
      case EnvPlanMessage():
        _setCurrent(r);
        result = const EnvResult();
      case ErrorMessage(:final message, :final code):
        result = EnvResult(error: message, notAllowed: code == 'not_allowed');
      default:
        result = EnvResult(error: 'The engine sent ${r.runtimeType} instead of the environment plan.');
    }
    if (!result.ok) stepResults[step] = result;
    _notify();
    if (result.ok) _coalesce('gate', loadGate);
    return result;
  }

  /// Forgets the result shown for [step].
  void clearStepResult(String step) {
    if (stepResults.remove(step) != null) _notify();
  }

  /// Sets the isolation tier (with [confirm] to lower it below what MIMAR+ requires), then plans
  /// again. A refusal is kept in [isolationResult].
  Future<EnvResult> setIsolation(String tier, {bool confirm = false}) async {
    if (settingIsolation) return const EnvResult(error: 'busy');
    settingIsolation = true;
    isolationResult = null;
    _notify();
    final r = await _request(EngineCommand.setIsolation(tier, confirm: confirm ? true : null), _timeout);
    settingIsolation = false;
    final result = switch (r) {
      OkMessage() => const EnvResult(),
      ErrorMessage(:final message, :final code) => EnvResult(error: message, notAllowed: code == 'not_allowed'),
      _ => EnvResult(error: 'The engine sent ${r.runtimeType} instead of ok.'),
    };
    isolationResult = result.ok ? null : result;
    _notify();
    if (result.ok) await makePlan();
    return result;
  }

  /// Runs what a blocked plan's option carries: `set_isolation`, a G3 decision, or any other command.
  Future<EnvResult> runOption(EnvOption o) async {
    final c = o.engineCommand;
    if (c == null) return const EnvResult();
    switch (c.cmd) {
      case 'set_isolation':
        return setIsolation('${c.fields['tier'] ?? 'host'}', confirm: c.fields['confirm'] == true);
      case 'decide_env_gate':
        final err = await decide('${c.fields['decision'] ?? 'cancel'}', comment: c.fields['comment'] as String?);
        return EnvResult(error: err, notAllowed: gateNotAllowed);
      default:
        return send(c);
    }
  }

  /// Sends [c] (an `ask`'s command) and reads the plan again.
  Future<EnvResult> send(EngineCommand c) async {
    final r = await _request(c, _longTimeout);
    if (r is ErrorMessage) return EnvResult(error: r.message, notAllowed: r.code == 'not_allowed');
    apply(r);
    _coalesce('current', load);
    return const EnvResult();
  }

  /// Forgets why the last run couldn't start.
  void clearApplyError() {
    applyError = null;
    _notify();
  }

  // ---- Gate G3 ----

  /// Starts or stops choosing steps to leave out for *Approve with changes*; stopping drops them.
  void setStaging(bool on) {
    staging = on;
    if (!on) stagedRemove.clear();
    _notify();
  }

  /// Leaves [step] out of the plan at G3, or puts it back.
  void toggleLeaveOut(String step) {
    if (!stagedRemove.remove(step)) stagedRemove.add(step);
    _notify();
  }

  /// Decides G3: `approve`, `approve_with_edits` (the steps left out), `send_back` (with [comment];
  /// MIMAR+'s requirements have to change) or `cancel`. Completes with the error, or null.
  Future<String?> decide(String decision, {String? comment}) async {
    if (decidingGate) return null;
    decidingGate = true;
    gateError = null;
    gateNotAllowed = false;
    _notify();
    final edits = decision == 'approve_with_edits' ? EnvGateEdits(remove: stagedRemove.toList()) : null;
    final r = await _request(
      EngineCommand.decideEnvGate(decision, comment: comment, edits: edits, plan: plan?.id),
      _longTimeout,
    );
    decidingGate = false;
    String? err;
    switch (r) {
      case EnvGateMessage(:final gate):
        _setGate(gate);
        if (decision == 'approve_with_edits') setStaging(false);
      case ErrorMessage(:final message, :final code):
        err = message;
        gateNotAllowed = code == 'not_allowed';
      default:
        err = 'The engine sent ${r.runtimeType} instead of the gate.';
    }
    gateError = err;
    _notify();
    if (err == null) await load();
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
