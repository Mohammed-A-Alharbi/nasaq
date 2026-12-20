import 'dart:convert';
import 'dart:io';

/// A project folder registered with NASAQ (`nasaq project list --json`).
class Project {
  const Project({
    required this.id,
    required this.name,
    required this.path,
    required this.createdUnix,
    required this.lastOpenedUnix,
    required this.exists,
  });

  factory Project.fromJson(Map<String, dynamic> j) {
    int n(String k) => j[k] is num ? (j[k] as num).toInt() : 0;
    return Project(
      id: '${j['id'] ?? ''}',
      name: '${j['name'] ?? ''}',
      path: '${j['path'] ?? ''}',
      createdUnix: n('created_unix'),
      lastOpenedUnix: n('last_opened_unix'),
      exists: j['exists'] != false,
    );
  }

  final String id, name, path;
  final int createdUnix, lastOpenedUnix;

  /// False when the folder is gone; the app greys it out.
  final bool exists;
}

/// [ProcessException.message] without the Dart runtime's source location.
String cleanProcessError(String message) => message.replaceAll(RegExp(r'\s*\(at [^)]*\)\s*$'), '').trim();

/// A `nasaq project …` command failed.
class ProjectsError implements Exception {
  const ProjectsError(this.message, {this.notFound = false});
  final String message;

  /// True when the `nasaq` binary itself couldn't be started.
  final bool notFound;

  @override
  String toString() => message;
}

/// Runs the one-shot `nasaq project …` commands.
class ProjectsCli {
  const ProjectsCli(this.executable);
  final String executable;

  Future<Map<String, dynamic>> _run(List<String> args) async {
    final ProcessResult r;
    try {
      r = await Process.run(executable, ['project', ...args, '--json'], stdoutEncoding: utf8, stderrEncoding: utf8);
    } on ProcessException catch (e) {
      throw ProjectsError('Couldn\'t start `$executable`: ${cleanProcessError(e.message)}', notFound: true);
    }
    final out = (r.stdout as String).trim();
    if (r.exitCode != 0) {
      final err = (r.stderr as String).trim();
      throw ProjectsError(err.isNotEmpty ? err : 'nasaq project ${args.first} exited with code ${r.exitCode}.');
    }
    try {
      final j = jsonDecode(out.split('\n').lastWhere((l) => l.trim().startsWith('{'), orElse: () => out));
      if (j is Map) return j.cast<String, dynamic>();
    } on FormatException {
      // Falls through to the error below.
    }
    throw ProjectsError('nasaq project ${args.first} printed something that isn\'t JSON: ${_clip(out)}');
  }

  static String _clip(String s) => s.length > 200 ? '${s.substring(0, 200)}…' : s;

  /// Every registered project.
  Future<List<Project>> list() async {
    final j = await _run(['list']);
    final items = j['projects'];
    if (items is! List) return const [];
    return [
      for (final p in items)
        if (p is Map) Project.fromJson(p.cast<String, dynamic>()),
    ];
  }

  Project _project(Map<String, dynamic> j) {
    final p = j['project'];
    if (p is! Map) throw const ProjectsError('The reply had no "project".');
    return Project.fromJson(p.cast<String, dynamic>());
  }

  /// Creates a project folder (default `~/NasaqProjects/<slug>`) and registers it.
  Future<Project> create(String name, {String? path}) async => _project(
    await _run([
      'new',
      name,
      if (path != null && path.trim().isNotEmpty) ...['--path', path.trim()],
    ]),
  );

  /// Registers an existing folder.
  Future<Project> add(String dir) async => _project(await _run(['add', dir]));

  /// Removes a project from the list; the folder is not touched.
  Future<void> remove(String id) async => _run(['remove', id]);
}
