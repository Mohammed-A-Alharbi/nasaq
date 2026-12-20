import 'package:flutter/foundation.dart';

import '../engine/projects_cli.dart';

/// The project list on the home screen.
class ProjectsModel extends ChangeNotifier {
  ProjectsModel(this.cli);

  /// Replaced when the engine path changes.
  ProjectsCli cli;

  bool loading = false;
  ProjectsError? error;
  List<Project> projects = const [];

  /// Most recently opened first; never-opened ones by creation time.
  static List<Project> sorted(List<Project> ps) => [...ps]
    ..sort((a, b) {
      final ka = a.lastOpenedUnix > 0 ? a.lastOpenedUnix : a.createdUnix;
      final kb = b.lastOpenedUnix > 0 ? b.lastOpenedUnix : b.createdUnix;
      return kb.compareTo(ka);
    });

  Future<void> reload() async {
    loading = true;
    notifyListeners();
    try {
      projects = sorted(await cli.list());
      error = null;
    } on ProjectsError catch (e) {
      error = e;
    } finally {
      loading = false;
      notifyListeners();
    }
  }

  /// Creates a project; throws [ProjectsError].
  Future<Project> create(String name, {String? path}) async {
    final p = await cli.create(name, path: path);
    await reload();
    return p;
  }

  /// Registers a folder; throws [ProjectsError].
  Future<Project> add(String dir) async {
    final p = await cli.add(dir);
    await reload();
    return p;
  }

  /// Removes a project from the list; throws [ProjectsError].
  Future<void> remove(Project p) async {
    await cli.remove(p.id);
    await reload();
  }
}
