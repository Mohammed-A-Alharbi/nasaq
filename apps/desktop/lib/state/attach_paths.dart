import 'dart:io';

/// The largest file the engine copies in as an attachment (engine-protocol.md, `send`).
const maxAttachmentBytes = 200 * 1024 * 1024;

/// How many lines a text can have and still be read as a list of paths.
const _maxPathLines = 100;

/// Where a path names nothing attachable.
enum PathProblem { missing, folder, tooLarge }

/// What a path is on disk: a file and its size, a folder, or nothing.
typedef PathStat = ({FileSystemEntityType type, int size});

/// Reads [path] from disk.
PathStat statPath(String path) {
  final st = FileStat.statSync(path);
  return (type: st.type, size: st.size);
}

/// The user's home folder, for `~/` paths.
String? homeDir() => Platform.environment[Platform.isWindows ? 'USERPROFILE' : 'HOME'];

/// [line] as a path: without surrounding spaces, PowerShell's `& ` call prefix and matching
/// quotes; a `file://` URL as its file path (percent-decoded); `~/` from [home]; and, when
/// relative, from [base]. Null when nothing is left, or a URL isn't a file URL.
String? normalizePath(String line, {required String base, String? home, bool? windows}) {
  final win = windows ?? Platform.isWindows;
  var p = line.trim();
  if (p.startsWith('& ')) p = p.substring(2).trimLeft();
  if (p.length >= 2 && (p[0] == '"' || p[0] == "'") && p[p.length - 1] == p[0]) {
    p = p.substring(1, p.length - 1).trim();
  }
  if (p.isEmpty) return null;
  if (p.toLowerCase().startsWith('file:')) {
    try {
      p = Uri.parse(p).toFilePath(windows: win);
    } on Object {
      return null;
    }
  }
  if (p == '~' || p.startsWith('~/') || (win && p.startsWith(r'~\'))) {
    if (home == null || home.isEmpty) return null;
    p = p.length <= 2 ? home : _join(home, p.substring(2), win);
  }
  if (!_isAbsolute(p, win)) p = _join(base, p, win);
  return p;
}

bool _isAbsolute(String p, bool win) {
  if (!win) return p.startsWith('/');
  return RegExp(r'^[A-Za-z]:[\\/]').hasMatch(p) || p.startsWith(r'\\') || p.startsWith('//');
}

String _join(String base, String rel, bool win) {
  final sep = win ? r'\' : '/';
  var r = rel;
  if (r.startsWith('./') || (win && r.startsWith(r'.\'))) r = r.substring(2);
  if (win) r = r.replaceAll('/', r'\');
  final b = base.endsWith('/') || base.endsWith(r'\') ? base.substring(0, base.length - 1) : base;
  return '$b$sep$r';
}

/// The files [text] names when it is nothing but paths of existing files, one per line (see
/// [normalizePath]; a bash-escaped `a\ b` on Linux too); null when any line is something else, so
/// the text stays text. [base] is the open project, for relative paths.
List<String>? filePathsIn(
  String text, {
  required String base,
  String? home,
  bool? windows,
  PathStat Function(String path) stat = statPath,
}) {
  final win = windows ?? Platform.isWindows;
  final lines = [
    for (final l in text.split(RegExp(r'\r?\n')))
      if (l.trim().isNotEmpty) l,
  ];
  if (lines.isEmpty || lines.length > _maxPathLines) return null;
  final out = <String>[];
  for (final l in lines) {
    // A line this long is text, not a path.
    if (l.length > 4096) return null;
    final found = _existingFile(l, base: base, home: home, win: win, stat: stat);
    if (found == null) return null;
    if (!out.contains(found)) out.add(found);
  }
  return out;
}

String? _existingFile(
  String line, {
  required String base,
  String? home,
  required bool win,
  required PathStat Function(String) stat,
}) {
  final candidates = [line, if (!win && line.contains(r'\ ')) line.replaceAll(r'\ ', ' ')];
  for (final c in candidates) {
    final p = normalizePath(c, base: base, home: home, windows: win);
    if (p == null) continue;
    try {
      if (stat(p).type == FileSystemEntityType.file) return p;
    } on Object {
      continue;
    }
  }
  return null;
}

/// Why [path] can't be attached, or null when it is a file of at most [maxAttachmentBytes].
PathProblem? attachProblem(String path, {PathStat Function(String path) stat = statPath}) {
  final PathStat st;
  try {
    st = stat(path);
  } on Object {
    return PathProblem.missing;
  }
  return switch (st.type) {
    FileSystemEntityType.file => st.size > maxAttachmentBytes ? PathProblem.tooLarge : null,
    FileSystemEntityType.directory => PathProblem.folder,
    _ => PathProblem.missing,
  };
}
