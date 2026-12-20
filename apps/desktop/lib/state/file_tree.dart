import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';

/// Lists one project folder: the `dir` reply, or the engine's error.
typedef DirLister = Future<(DirMessage?, String?)> Function(String path);

/// One row of the explorer: an entry and how deep it is.
typedef TreeRow = ({DirEntry entry, int depth});

/// The project's files as a lazy tree: each folder is listed with `list_dir` when it is first
/// expanded, and kept until [refresh].
class FileTree extends ChangeNotifier {
  FileTree(this._list);
  final DirLister _list;

  /// Each listed folder's entries, by its path (`""` for the project folder).
  final children = <String, List<DirEntry>>{};

  /// Folders that are open.
  final expanded = <String>{};

  /// Folders being listed, and those the engine couldn't list (with why).
  final loading = <String>{};
  final errors = <String, String>{};

  /// Folders with more entries than the engine lists.
  final truncated = <String>{};

  /// Lists [path] (again).
  Future<void> load(String path) async {
    loading.add(path);
    notifyListeners();
    final (dir, error) = await _list(path);
    loading.remove(path);
    if (dir != null) {
      children[path] = dir.items;
      errors.remove(path);
      if (dir.truncated) {
        truncated.add(path);
      } else {
        truncated.remove(path);
      }
    } else {
      errors[path] = error ?? 'The folder could not be listed.';
    }
    notifyListeners();
  }

  /// Opens or closes a folder; it is listed the first time it opens.
  Future<void> toggle(String path) async {
    if (expanded.remove(path)) {
      notifyListeners();
      return;
    }
    expanded.add(path);
    notifyListeners();
    if (!children.containsKey(path)) await load(path);
  }

  /// Closes every folder.
  void collapseAll() {
    expanded.clear();
    notifyListeners();
  }

  /// Lists the project folder and every open folder again; folders that are gone are dropped.
  Future<void> refresh() async {
    final open = ['', ...expanded];
    children.removeWhere((k, _) => !open.contains(k));
    await Future.wait([for (final p in open) load(p)]);
    final dirs = <String>{''};
    void walk(String p) {
      for (final e in children[p] ?? const <DirEntry>[]) {
        if (e.isDir) {
          dirs.add(e.path);
          if (expanded.contains(e.path)) walk(e.path);
        }
      }
    }

    walk('');
    expanded.removeWhere((p) => !dirs.contains(p));
    errors.removeWhere((p, _) => !dirs.contains(p));
    children.removeWhere((p, _) => !dirs.contains(p));
    notifyListeners();
  }

  /// The rows shown: every listed entry under an open folder, in order.
  List<TreeRow> get rows {
    final out = <TreeRow>[];
    void walk(String path, int depth) {
      for (final e in children[path] ?? const <DirEntry>[]) {
        out.add((entry: e, depth: depth));
        if (e.isDir && expanded.contains(e.path)) walk(e.path, depth + 1);
      }
    }

    walk('', 0);
    return out;
  }
}
