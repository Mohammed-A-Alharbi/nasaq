import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'engine_link.dart';
import 'projects_cli.dart' show cleanProcessError;
import 'protocol.dart';

/// Where the engine binary came from.
enum EngineSource { setting, env, bundled, path }

/// Finds the `nasaq` binary: (1) the app setting, (2) `NASAQ_BIN`, (3) `nasaq.exe` / `nasaq` beside
/// the desktop executable, (4) `nasaq` on PATH.
(String, EngineSource) locateEngine(
  String? setting, {
  Map<String, String>? env,
  String? appDir,
  bool Function(String)? exists,
}) {
  final s = setting?.trim() ?? '';
  if (s.isNotEmpty) return (s, EngineSource.setting);
  final e = (env ?? Platform.environment)['NASAQ_BIN']?.trim() ?? '';
  if (e.isNotEmpty) return (e, EngineSource.env);
  final dir = appDir ?? File(Platform.resolvedExecutable).parent.path;
  final name = Platform.isWindows ? 'nasaq.exe' : 'nasaq';
  final beside = '$dir${Platform.pathSeparator}$name';
  if ((exists ?? (p) => File(p).existsSync())(beside)) return (beside, EngineSource.bundled);
  return ('nasaq', EngineSource.path);
}

/// The `nasaq` binary to run; see [locateEngine].
String resolveEngine(String? setting) => locateEngine(setting).$1;

/// `nasaq serve --stdio -C <folder>` as a child process.
class EngineProcess implements EngineLink {
  EngineProcess._(this._process) {
    _process.stdout.transform(utf8.decoder).transform(const LineSplitter()).listen(_onLine);
    _process.stderr.transform(utf8.decoder).transform(const LineSplitter()).listen(_onStderr);
    _process.stdin.done.catchError((Object _) {});
    _process.exitCode.then((code) {
      _router.failAll('The engine exited (code $code).');
      _exit.complete(EngineExit(code: code, stderrTail: List.of(_stderr)));
    });
  }

  /// Starts the engine for [folder]; throws [EngineStartFailure] if the binary can't be started.
  static Future<EngineProcess> start(String executable, String folder) async {
    try {
      final p = await Process.start(executable, ['serve', '--stdio', '-C', folder], workingDirectory: folder);
      return EngineProcess._(p);
    } on ProcessException catch (e) {
      throw EngineStartFailure(
        EngineExit(
          startError: '`$executable`: ${e.message.isEmpty ? e.toString() : cleanProcessError(e.message)}',
          stderrTail: const [],
        ),
      );
    }
  }

  static const _tailLines = 40;

  final Process _process;
  final _controller = StreamController<EngineMessage>.broadcast();
  final _router = ReplyRouter();
  final _stderr = <String>[];
  final _exit = Completer<EngineExit>();

  @override
  Future<EngineExit> get exited => _exit.future;

  /// The last lines the engine wrote to stderr.
  List<String> get stderrTail => List.unmodifiable(_stderr);

  @override
  Stream<EngineMessage> get messages => _controller.stream;

  void _onLine(String line) {
    if (line.trim().isEmpty) return;
    try {
      final m = EngineMessage.parseLine(line);
      _router.route(m);
      _controller.add(m);
    } on FormatException {
      _onStderr('stdout (not protocol): $line');
    }
  }

  void _onStderr(String line) {
    _stderr.add(line);
    if (_stderr.length > _tailLines) _stderr.removeAt(0);
  }

  @override
  void send(EngineCommand command, {String? req}) {
    try {
      _process.stdin.add(utf8.encode('${command.encode(req: req)}\n'));
    } on StateError {
      // stdin is closed: the engine is gone and [exited] reports it.
    }
  }

  @override
  Future<EngineMessage> request(EngineCommand command, {Duration timeout = const Duration(seconds: 30)}) {
    final (req, reply) = _router.open(timeout);
    send(command, req: req);
    return reply;
  }

  @override
  Future<void> close() async {
    send(EngineCommand.shutdown());
    try {
      await _process.stdin.close();
    } on Object {
      // Already closed.
    }
    await exited.timeout(
      const Duration(seconds: 3),
      onTimeout: () {
        _process.kill();
        return EngineExit(stderrTail: _stderr);
      },
    );
    await _controller.close();
  }
}
