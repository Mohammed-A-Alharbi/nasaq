import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

/// Night, Day or follow the system.
enum ThemeChoice { night, day, system }

/// The UI language.
enum Language { en, ar }

/// The settings file's folder: `%APPDATA%\nasaq` on Windows, `$XDG_CONFIG_HOME/nasaq` (or `~/.config/nasaq`) on Linux.
Directory settingsDir([Map<String, String>? env]) {
  final e = env ?? Platform.environment;
  if (Platform.isWindows) {
    final base = e['APPDATA'] ?? '${e['USERPROFILE'] ?? '.'}\\AppData\\Roaming';
    return Directory('$base\\nasaq');
  }
  final xdg = e['XDG_CONFIG_HOME'];
  final base = (xdg != null && xdg.isNotEmpty) ? xdg : '${e['HOME'] ?? '.'}/.config';
  return Directory('$base/nasaq');
}

/// App-wide settings, saved to `desktop.json` in [settingsDir].
class AppSettings extends ChangeNotifier {
  AppSettings({this._file, Language? language}) : _language = language ?? _systemLanguage();

  static const schema = 1;

  final File? _file;
  ThemeChoice _theme = ThemeChoice.night;
  Language _language;
  String _enginePath = '';
  double _railWidth = defaultRailWidth;
  bool _railCollapsed = false;
  double _chatWidth = defaultChatWidth;
  bool _chatOpen = true;
  bool _setupHidden = false;

  static const defaultRailWidth = 232.0, minRailWidth = 180.0, maxRailWidth = 420.0, collapsedRailWidth = 60.0;
  static const defaultChatWidth = 420.0, minChatWidth = 300.0, maxChatWidth = 760.0;

  static Language _systemLanguage() =>
      PlatformDispatcher.instance.locale.languageCode == 'ar' ? Language.ar : Language.en;

  ThemeChoice get theme => _theme;
  Language get language => _language;

  /// The `nasaq` binary chosen in Settings; empty means `NASAQ_BIN` or `nasaq` on PATH.
  String get enginePath => _enginePath;

  set theme(ThemeChoice v) => _update(() => _theme = v);
  set language(Language v) => _update(() => _language = v);
  set enginePath(String v) => _update(() => _enginePath = v.trim());

  /// The left sidebar's width when expanded, and whether it shows icons only.
  double get railWidth => _railWidth;
  bool get railCollapsed => _railCollapsed;
  set railWidth(double v) => _update(() => _railWidth = v.clamp(minRailWidth, maxRailWidth));
  set railCollapsed(bool v) => _update(() => _railCollapsed = v);

  /// The right sidebar (chat and inspector): its width and whether it's open.
  double get chatWidth => _chatWidth;
  bool get chatOpen => _chatOpen;
  set chatWidth(double v) => _update(() => _chatWidth = v.clamp(minChatWidth, maxChatWidth));
  set chatOpen(bool v) => _update(() => _chatOpen = v);

  /// Whether the owner hid the getting-started checklist on the home screen (it still shows while
  /// something required is missing).
  bool get setupHidden => _setupHidden;
  set setupHidden(bool v) => _update(() => _setupHidden = v);

  void _update(void Function() f) {
    f();
    notifyListeners();
    save();
  }

  /// Loads the settings file, keeping defaults for anything missing or unreadable.
  static Future<AppSettings> load() async {
    final file = File('${settingsDir().path}${Platform.pathSeparator}desktop.json');
    final s = AppSettings(file: file);
    try {
      if (await file.exists()) {
        final j = jsonDecode(await file.readAsString());
        if (j is Map) s._apply(j.cast<String, dynamic>());
      }
    } on Object catch (e) {
      debugPrint('Settings not loaded: $e');
    }
    return s;
  }

  void _apply(Map<String, dynamic> j) {
    _theme = ThemeChoice.values.asNameMap()[j['theme']] ?? _theme;
    _language = Language.values.asNameMap()[j['language']] ?? _language;
    _enginePath = j['engine_path'] is String ? j['engine_path'] as String : '';
    double size(String k, double d, double lo, double hi) => j[k] is num ? (j[k] as num).toDouble().clamp(lo, hi) : d;
    _railWidth = size('rail_width', defaultRailWidth, minRailWidth, maxRailWidth);
    _railCollapsed = j['rail_collapsed'] == true;
    _chatWidth = size('chat_width', defaultChatWidth, minChatWidth, maxChatWidth);
    _chatOpen = j['chat_open'] != false;
    _setupHidden = j['setup_hidden'] == true;
  }

  /// The JSON saved to disk.
  Map<String, dynamic> toJson() => {
    'schema': schema,
    'theme': _theme.name,
    'language': _language.name,
    'engine_path': _enginePath,
    'rail_width': _railWidth,
    'rail_collapsed': _railCollapsed,
    'chat_width': _chatWidth,
    'chat_open': _chatOpen,
    'setup_hidden': _setupHidden,
  };

  /// Writes the file atomically (temp file, then rename).
  Future<void> save() async {
    final file = _file;
    if (file == null) return;
    try {
      await file.parent.create(recursive: true);
      final tmp = File('${file.path}.tmp');
      await tmp.writeAsString(const JsonEncoder.withIndent('  ').convert(toJson()), flush: true);
      await tmp.rename(file.path);
    } on Object catch (e) {
      debugPrint('Settings not saved: $e');
    }
  }
}
