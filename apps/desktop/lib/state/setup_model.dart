import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';

/// Sends one command to an engine and completes with its reply (see `EngineLink.request`).
typedef EngineRequest = Future<EngineMessage> Function(EngineCommand command, Duration timeout);

/// The getting-started checklist (`setup_status`) and preparing skill packages
/// (`prepare_hirfa_env`). The engine works out every item; this keeps the last answer and which
/// fixes are running, for the home screen and a project's Settings.
class SetupModel extends ChangeNotifier {
  SetupModel(this._request, {this.onPrepared});

  final EngineRequest _request;

  /// Called after packages were prepared, so lists that show them (the Toolchain) are read again.
  final Future<void> Function()? onPrepared;

  /// How long `prepare_hirfa_env` may take: installing packages the first time takes minutes.
  static const prepareTimeout = Duration(minutes: 30);

  /// The last checklist, and why it couldn't be read.
  SetupStatusMessage? status;
  String? error;
  bool loading = false;

  /// What is running: a checklist item's fix by item id, or `env:<hirfa>` for one Hirfa's packages.
  final _running = <String>{};

  /// The engine's answer to the last fix that failed, by the same keys.
  final errors = <String, String>{};

  /// What the last `prepare_hirfa_env` did for each Hirfa, by id.
  final prepared = <String, List<HirfaEnvResult>>{};

  bool _disposed = false;

  /// The language the engine writes item details in (`en` or `ar`).
  String lang = 'en';

  /// Switch the details' language; reads the checklist again when it changed.
  void useLanguage(String value) {
    if (value == lang) return;
    lang = value;
    if (status != null) refresh();
  }

  /// Whether [key] (an item id, or `env:<hirfa>`) has a command in flight.
  bool running(String key) => _running.contains(key);

  /// Whether any packages are being prepared.
  bool get preparing => _running.any((k) => k.startsWith('env:')) || _running.contains('skills');

  /// Whether the home screen shows the checklist: something required is missing, or something
  /// isn't done yet and the owner hasn't hidden it.
  bool shouldShow({required bool hidden}) {
    final s = status;
    if (s == null) return false;
    return !s.ready || (!s.allDone && !hidden);
  }

  /// Asks for the checklist again.
  Future<void> refresh() async {
    loading = true;
    _notify();
    final reply = await _request(EngineCommand.setupStatus(lang: lang), const Duration(seconds: 30));
    loading = false;
    switch (reply) {
      case SetupStatusMessage():
        status = reply;
        error = null;
      case ErrorMessage(:final message):
        error = message;
      default:
        error = 'The engine sent ${reply.runtimeType} instead of the checklist.';
    }
    _notify();
  }

  /// Runs [item]'s engine command (`fix.action.cmd`) until it replies, then reads the checklist
  /// again; completes with the error, or null.
  Future<String?> runFix(SetupItem item) async {
    final cmd = item.fix?.actionCmd;
    if (cmd == null || _running.contains(item.id)) return null;
    if (cmd == 'prepare_hirfa_env') return _prepare(null, item.id);
    _start(item.id);
    final reply = await _request(EngineCommand(cmd), prepareTimeout);
    final err = reply is ErrorMessage ? reply.message : null;
    _finish(item.id, err);
    await refresh();
    return err;
  }

  /// Prepares Hirfa [id]'s packages; completes with what was done, or with the error.
  Future<String?> prepareHirfa(String id) => _prepare(id, 'env:$id');

  Future<String?> _prepare(String? id, String key) async {
    if (_running.contains(key)) return null;
    _start(key);
    final reply = await _request(EngineCommand.prepareHirfaEnv(id: id), prepareTimeout);
    String? err;
    switch (reply) {
      case HirfaEnvPreparedMessage(:final items):
        final byHirfa = <String, List<HirfaEnvResult>>{};
        for (final r in items) {
          (byHirfa[r.id] ??= []).add(r);
        }
        if (id != null) prepared.remove(id);
        prepared.addAll(byHirfa);
        final failed = [
          for (final r in items)
            if (!r.ok) '${r.id} (${r.kind}): ${r.error ?? ''}'.trim(),
        ];
        if (failed.isNotEmpty) err = failed.join('\n');
      case ErrorMessage(:final message):
        err = message;
      default:
        err = 'The engine sent ${reply.runtimeType} instead of the prepared packages.';
    }
    _finish(key, err);
    await Future.wait([refresh(), ?onPrepared?.call()]);
    return err;
  }

  void _start(String key) {
    _running.add(key);
    errors.remove(key);
    _notify();
  }

  void _finish(String key, String? err) {
    _running.remove(key);
    if (err != null) errors[key] = err;
    _notify();
  }

  /// Reads the checklist again if it has been read before (after a change that may tick an item).
  Future<void> refreshIfShown() async {
    if (status != null) await refresh();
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
