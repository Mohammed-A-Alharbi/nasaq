import 'package:flutter/foundation.dart';

import '../engine/protocol.dart';

/// The workspace views that open as tabs in the editor area, beside files.
enum WorkspaceView {
  board,

  /// Adopting a folder that isn't a NASAQ project yet; in the sidebar only while it isn't.
  adopt,
  requests,
  plan,
  assign,
  env,

  /// Building one brick at a time (M8): the run, the review queue, the brick's checks and evidence.
  run,
  roles,
  activity,
  skills,
  capabilities,
  toolchain,
  rules,
  settings,
}

/// Reads a project file for preview: the `file` reply, or the engine's error.
typedef FileReader = Future<(FileMessage?, String?)> Function(String path, {int? maxBytes});

/// The text limit `read_file` uses by default, and the most it sends (engine-protocol.md).
const defaultTextLimit = 512 * 1024, maxTextLimit = 4 * 1024 * 1024;

/// One tab in the editor area.
sealed class EditorTab {
  /// Stable across rebuilds: `view:<name>` or `file:<path>`.
  String get id;
}

/// A workspace view (Board, Roles…) as a tab.
final class ViewTab extends EditorTab {
  ViewTab(this.view);
  final WorkspaceView view;

  @override
  String get id => 'view:${view.name}';
}

/// How a text file is shown: rendered (Markdown, CSV), its source, or as a tree (JSON).
enum TextMode { rendered, source, tree }

/// A project file as a tab, with its preview once the engine sent it.
final class FileTab extends EditorTab {
  FileTab(this.path, {this.preview = true});

  /// Relative to the project, with `/`.
  final String path;

  /// A preview tab (italic title) is replaced by the next file opened with a single click.
  bool preview;

  FileMessage? file;
  String? error;
  bool loading = false;

  /// The text limit asked for; raised by *Load more*.
  int? maxBytes;

  /// How a text file is shown; null picks the kind's default.
  TextMode? mode;

  String get name => path.split('/').last;

  @override
  String get id => 'file:$path';
}

/// One request (`REQ-0001`) in full, as a tab; [focus] is a source to scroll to and mark.
final class RequestTab extends EditorTab {
  RequestTab(this.request, {this.focus});
  final String request;

  /// The source to show first (a G0 gate's), changed when the tab is opened again for another.
  String? focus;

  @override
  String get id => 'request:$request';
}

/// One source's extracted text (`SRC3`), as a tab, at [page] (1-based; 0 for a source without pages).
final class SourceTab extends EditorTab {
  SourceTab(this.source, {this.name = '', this.page = 0});
  final String source;

  /// The file name, for the tab title.
  String name;

  /// The page to show; changed when the tab is opened again at another (a search hit).
  int page;

  /// Bumped each time the tab is asked to show [page], so the viewer jumps there again.
  int jumps = 0;

  @override
  String get id => 'source:$source';
}

/// The tabs open in the editor area and which one shows. Views and files sit side by side; at most
/// one file tab is a preview, replaced by the next single-click open (like VS Code).
class EditorTabs extends ChangeNotifier {
  EditorTabs({required this.read, this.onSwitch, this.onClose});

  final FileReader read;

  /// Called when the active tab changes (either may be null).
  void Function(EditorTab? from, EditorTab? to)? onSwitch;

  /// Called after a tab is closed.
  void Function(EditorTab tab)? onClose;

  final tabs = <EditorTab>[];
  int _active = -1;

  /// The tab showing, or null when none is open.
  EditorTab? get active => _active >= 0 && _active < tabs.length ? tabs[_active] : null;

  /// The view showing, if the active tab is a view.
  WorkspaceView? get activeView => switch (active) {
    ViewTab(:final view) => view,
    _ => null,
  };

  /// The file showing, if the active tab is a file.
  String? get activePath => switch (active) {
    FileTab(:final path) => path,
    _ => null,
  };

  EditorTab? _find(String id) => tabs.where((t) => t.id == id).firstOrNull;

  /// Whether [view] has a tab.
  bool hasView(WorkspaceView view) => _find('view:${view.name}') != null;

  void _activate(int i) {
    final from = active;
    _active = i;
    final to = active;
    notifyListeners();
    if (!identical(from, to)) onSwitch?.call(from, to);
  }

  /// Shows [tab].
  void activate(EditorTab tab) {
    final i = tabs.indexOf(tab);
    if (i >= 0) _activate(i);
  }

  /// Opens [view] in a tab (or shows the one it has).
  void openView(WorkspaceView view) {
    final t = _find('view:${view.name}');
    if (t != null) return activate(t);
    tabs.insert(_active + 1, ViewTab(view));
    _activate(_active + 1);
  }

  /// Opens request [request] in a tab (or shows the one it has), at source [focus] if given.
  void openRequest(String request, {String? focus}) {
    final t = _find('request:$request');
    if (t is RequestTab) {
      if (focus != null) t.focus = focus;
      return activate(t);
    }
    tabs.insert(_active + 1, RequestTab(request, focus: focus));
    _activate(_active + 1);
  }

  /// Opens source [source]'s text in a tab (or shows the one it has), at [page] if given.
  void openSource(String source, {String name = '', int? page}) {
    final t = _find('source:$source');
    if (t is SourceTab) {
      if (name.isNotEmpty) t.name = name;
      if (page != null) {
        t.page = page;
        t.jumps++;
      }
      notifyListeners();
      return activate(t);
    }
    tabs.insert(_active + 1, SourceTab(source, name: name, page: page ?? 0));
    _activate(_active + 1);
  }

  /// Opens a project file: as a preview tab that the next one replaces, or kept with [pin]
  /// (double click). A file that has a tab is shown there (and kept with [pin]).
  void openFile(String path, {bool pin = false}) {
    final existing = _find('file:$path');
    if (existing is FileTab) {
      if (pin) existing.preview = false;
      return activate(existing);
    }
    final tab = FileTab(path, preview: !pin);
    final i = tabs.indexWhere((t) => t is FileTab && t.preview);
    if (i >= 0) {
      // The new tab takes the preview's place and shows.
      final old = tabs[i], from = active;
      tabs[i] = tab;
      _active = i;
      notifyListeners();
      onSwitch?.call(from, tab);
      onClose?.call(old);
    } else {
      tabs.insert(_active + 1, tab);
      _activate(_active + 1);
    }
    load(tab);
  }

  /// Keeps a preview tab open.
  void pin(EditorTab tab) {
    if (tab is FileTab && tab.preview) {
      tab.preview = false;
      notifyListeners();
    }
  }

  /// Shows a text file another way (rendered, source, tree).
  void setMode(FileTab tab, TextMode mode) {
    tab.mode = mode;
    notifyListeners();
  }

  /// Reads [tab]'s file from the engine (again), with [maxBytes] when given.
  Future<void> load(FileTab tab, {int? maxBytes}) async {
    if (maxBytes != null) tab.maxBytes = maxBytes;
    tab.loading = true;
    tab.error = null;
    notifyListeners();
    final (file, error) = await read(tab.path, maxBytes: tab.maxBytes);
    if (!tabs.contains(tab)) return;
    tab
      ..loading = false
      ..file = file ?? tab.file
      ..error = error;
    notifyListeners();
  }

  /// Asks for more of a truncated text file: four times the limit, up to [maxTextLimit].
  Future<void> loadMore(FileTab tab) {
    final now = tab.maxBytes ?? defaultTextLimit;
    return load(tab, maxBytes: (now * 4).clamp(defaultTextLimit, maxTextLimit));
  }

  /// Whether [loadMore] can ask for more of [tab].
  static bool canLoadMore(FileTab tab) =>
      tab.file?.truncated == true && (tab.maxBytes ?? defaultTextLimit) < maxTextLimit;

  /// Closes [tab]; the one beside it shows if it was showing.
  void close(EditorTab tab) {
    final i = tabs.indexOf(tab);
    if (i < 0) return;
    final wasActive = i == _active;
    final from = active;
    tabs.removeAt(i);
    if (i < _active || (wasActive && _active >= tabs.length)) _active--;
    notifyListeners();
    onClose?.call(tab);
    if (wasActive || !identical(from, active)) onSwitch?.call(from, active);
  }

  /// Closes the showing tab.
  void closeActive() {
    final a = active;
    if (a != null) close(a);
  }

  /// Closes every tab but [keep].
  void closeOthers(EditorTab keep) {
    for (final t in [...tabs]) {
      if (!identical(t, keep)) close(t);
    }
    activate(keep);
  }

  /// Shows the next tab ([step] 1) or the previous one (-1), wrapping around.
  void cycle([int step = 1]) {
    if (tabs.length < 2) return;
    _activate((_active + step) % tabs.length);
  }
}
