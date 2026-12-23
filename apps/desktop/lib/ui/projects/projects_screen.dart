import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import '../../app.dart';
import '../../brand/nasaq_theme.dart';
import '../../engine/engine_link.dart';
import '../../engine/engine_process.dart';
import '../../engine/projects_cli.dart';
import '../../engine/protocol.dart';
import '../../state/editor_tabs.dart' show WorkspaceView;
import '../../state/projects_model.dart';
import '../../state/settings.dart';
import '../../state/setup_model.dart';
import '../context.dart';
import '../setup/setup_checklist.dart';
import '../widgets/app_prefs.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart';
import '../widgets/nasaq_icon.dart';
import '../workspace/provider_forms.dart';
import '../workspace/workspace_screen.dart';

/// Asks the OS for a folder; null when cancelled. [confirm] labels the dialog's button.
typedef DirectoryPicker = Future<String?> Function(String confirm);

/// The system folder dialog.
Future<String?> systemDirectoryPicker(String confirm) => getDirectoryPath(confirmButtonText: confirm);

/// Starts an engine for the home screen with the `nasaq` binary [executable].
typedef HomeEngineConnector = Future<EngineLink> Function(String executable);

/// The folder the home screen's engine runs in: the user's home (it isn't a project).
String homeFolder() => Platform.environment[Platform.isWindows ? 'USERPROFILE' : 'HOME'] ?? Directory.systemTemp.path;

/// `nasaq serve --stdio` in [homeFolder], for the getting-started checklist.
Future<EngineLink> startHomeEngine(String executable) => EngineProcess.start(executable, homeFolder());

/// Home: the getting-started checklist while something isn't done, and the registered projects,
/// with Create project and Open folder.
class ProjectsScreen extends StatefulWidget {
  const ProjectsScreen({
    super.key,
    this.pickDirectory = systemDirectoryPicker,
    this.connectEngine = startHomeEngine,
    this.projectsCli = ProjectsCli.new,
    this.openWorkspace,
  });

  /// The folder dialog behind *Choose…*; tests replace it.
  final DirectoryPicker pickDirectory;

  /// Starts the engine the checklist talks to; tests give a fake.
  final HomeEngineConnector connectEngine;

  /// Runs `nasaq project …`; tests give a fake.
  final ProjectsCli Function(String executable) projectsCli;

  /// Opens a project (at a view, for a checklist fix); defaults to pushing its workspace.
  final Future<void> Function(BuildContext context, Project project, WorkspaceView? view)? openWorkspace;

  @override
  State<ProjectsScreen> createState() => _ProjectsScreenState();
}

class _ProjectsScreenState extends State<ProjectsScreen> {
  ProjectsModel? _model;
  String? _exe;

  /// The engine behind the checklist, and the checklist; null while it isn't running.
  EngineLink? _engine;
  SetupModel? _setup;

  /// The owner asked to see the checklist even though it would be hidden.
  bool _showSetup = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final settings = SettingsScope.of(context);
    final exe = resolveEngine(settings.enginePath);
    if (_model == null) {
      _exe = exe;
      _model = ProjectsModel(widget.projectsCli(exe))..reload();
      _startEngine(exe);
    } else if (exe != _exe) {
      _exe = exe;
      _model!
        ..cli = widget.projectsCli(exe)
        ..reload();
      _startEngine(exe);
    }
  }

  @override
  void dispose() {
    _model?.dispose();
    _stopEngine();
    super.dispose();
  }

  /// Starts the checklist's engine; if it can't start, the checklist stays hidden.
  Future<void> _startEngine(String exe) async {
    await _stopEngine();
    final EngineLink link;
    try {
      link = await widget.connectEngine(exe);
    } on EngineStartFailure {
      return;
    }
    if (!mounted || exe != _exe) {
      await link.close();
      return;
    }
    final setup = SetupModel((c, timeout) => link.request(c, timeout: timeout))
      ..lang = context.s.isArabic ? 'ar' : 'en';
    setState(() {
      _engine = link;
      _setup = setup;
    });
    SoundsScope.maybeOf(context)?.appOpened(link);
    link.exited.then((_) {
      if (!mounted || _engine != link) return;
      setState(() {
        _engine = null;
        _setup = null;
      });
      setup.dispose();
    });
    await setup.refresh();
  }

  Future<void> _stopEngine() async {
    final link = _engine;
    final setup = _setup;
    _engine = null;
    _setup = null;
    setup?.dispose();
    await link?.close();
  }

  Future<void> _open(Project p, {WorkspaceView? view}) async {
    final open = widget.openWorkspace;
    if (open != null) {
      await open(context, p, view);
    } else {
      await Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (_) => WorkspaceScreen(project: p, initialView: view),
        ),
      );
    }
    if (mounted) {
      _model!.reload();
      // A provider, a connection or packages may have changed in the project.
      _setup?.refresh();
    }
  }

  /// A checklist fix's view: a provider key here, a new project, or a project's view.
  Future<void> _openSetupView(String view) async {
    if (view == 'projects') return _create();
    if (view == 'settings') return _connectProvider();
    final target = setupWorkspaceView(view);
    final p = _model!.projects.where((p) => p.exists).firstOrNull;
    if (target == null) return;
    if (p == null) {
      _toast(context.s.openProjectFirst);
      return;
    }
    await _open(p, view: target);
  }

  /// Sends `add_provider` to the home engine.
  Future<String?> _addProvider(String key, {String? provider}) async {
    final link = _engine;
    if (link == null) return context.s.engineStopped;
    final r = await link.request(
      EngineCommand.addProvider(key.trim(), provider: provider),
      timeout: const Duration(seconds: 60),
    );
    if (r is ErrorMessage) return r.message;
    if (mounted) SoundsScope.maybeOf(context)?.play(link, 'key_connected');
    return null;
  }

  Future<void> _connectProvider() async {
    final s = context.s;
    await showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.onboardTitle),
        content: SizedBox(
          width: 520,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(s.onboardLead, style: context.text.bodyMedium?.copyWith(color: context.tokens.textMuted)),
              const SizedBox(height: NasaqSpace.s4),
              AddProviderForm(add: _addProvider, onAdded: () => Navigator.pop(context)),
            ],
          ),
        ),
        actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel))],
      ),
    );
    await _setup?.refresh();
  }

  /// Whether the checklist shows: something required is missing, something isn't done and it
  /// wasn't hidden, or the owner asked for it.
  bool _setupShown(AppSettings settings) {
    final m = _setup;
    if (m == null || m.status == null) return false;
    return _showSetup || m.shouldShow(hidden: settings.setupHidden);
  }

  void _toast(String text) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));

  Future<void> _create() async {
    final r = await showDialog<(String, String?)>(
      context: context,
      builder: (_) => CreateProjectDialog(pickDirectory: widget.pickDirectory),
    );
    if (r == null || !mounted) return;
    try {
      final p = await _model!.create(r.$1, path: r.$2);
      _setup?.refresh();
      if (mounted) _open(p);
    } on ProjectsError catch (e) {
      _toast(e.message);
    }
  }

  Future<void> _addFolder() async {
    final dir = await showDialog<String>(
      context: context,
      builder: (_) => OpenFolderDialog(pickDirectory: widget.pickDirectory),
    );
    if (dir == null || !mounted) return;
    try {
      final p = await _model!.add(dir);
      _setup?.refresh();
      if (mounted) _open(p);
    } on ProjectsError catch (e) {
      _toast(e.message);
    }
  }

  Future<void> _remove(Project p) async {
    final s = context.s;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.removeProjectTitle(p.name)),
        content: SizedBox(width: 420, child: Text(s.removeProjectBody)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: Text(s.removeFromList)),
        ],
      ),
    );
    if (ok != true) return;
    try {
      await _model!.remove(p);
      _setup?.refresh();
    } on ProjectsError catch (e) {
      _toast(e.message);
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final settings = SettingsScope.of(context);
    return Scaffold(
      body: Column(
        children: [
          Container(
            height: 64,
            padding: const EdgeInsetsDirectional.symmetric(horizontal: NasaqSpace.s6),
            decoration: BoxDecoration(
              color: t.bg,
              border: Border(bottom: BorderSide(color: t.border)),
            ),
            child: Row(
              children: [
                const NasaqLockup(size: 26),
                const Spacer(),
                TextButton(
                  onPressed: () => settings.language = settings.language == Language.ar ? Language.en : Language.ar,
                  child: Text(settings.language == Language.ar ? 'English' : 'العربية'),
                ),
                IconButton(
                  tooltip: s.theme,
                  onPressed: () => settings.theme = Theme.of(context).brightness == Brightness.dark
                      ? ThemeChoice.day
                      : ThemeChoice.night,
                  icon: NasaqIcon(Theme.of(context).brightness == Brightness.dark ? 'sun' : 'moon'),
                ),
                if (_setup != null)
                  ListenableBuilder(
                    listenable: _setup!,
                    builder: (context, _) => _setup!.status != null && !_setupShown(settings)
                        ? IconButton(
                            key: const ValueKey('show-setup'),
                            tooltip: s.getStarted,
                            onPressed: () => setState(() => _showSetup = true),
                            icon: const NasaqIcon('help'),
                          )
                        : const SizedBox.shrink(),
                  ),
                IconButton(
                  tooltip: s.appSettings,
                  onPressed: () => showAppSettings(context),
                  icon: const NasaqIcon('settings'),
                ),
              ],
            ),
          ),
          Expanded(
            child: ListenableBuilder(
              listenable: Listenable.merge([_model!, ?_setup]),
              builder: (context, _) => Align(
                alignment: AlignmentDirectional.topCenter,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 880),
                  child: ListView(
                    padding: const EdgeInsets.all(NasaqSpace.s8),
                    children: [
                      Text(s.projectsTitle, style: context.text.displaySmall),
                      const SizedBox(height: NasaqSpace.s1),
                      Text(s.projectsLead, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
                      const SizedBox(height: NasaqSpace.s6),
                      if (_setupShown(settings)) ...[
                        SetupChecklist(
                          model: _setup!,
                          onOpenView: _openSetupView,
                          onHide: () {
                            setState(() => _showSetup = false);
                            settings.setupHidden = true;
                          },
                        ),
                        const SizedBox(height: NasaqSpace.s6),
                      ],
                      Row(
                        children: [
                          FilledButton.icon(
                            onPressed: _create,
                            icon: NasaqIcon('plus', size: 16, color: context.colors.onPrimary),
                            label: Text(s.createProject),
                          ),
                          const SizedBox(width: NasaqSpace.s3),
                          OutlinedButton.icon(
                            onPressed: _addFolder,
                            icon: const NasaqIcon('folder', size: 16),
                            label: Text(s.openFolder),
                          ),
                          const Spacer(),
                          TextButton(onPressed: _model!.loading ? null : _model!.reload, child: Text(s.reload)),
                        ],
                      ),
                      const SizedBox(height: NasaqSpace.s6),
                      if (_model!.error != null) _ErrorBanner(error: _model!.error!, onRetry: _model!.reload),
                      if (_model!.loading && _model!.projects.isEmpty)
                        const Padding(
                          padding: EdgeInsets.all(NasaqSpace.s10),
                          child: Center(child: NasaqMark(size: 40, loading: true)),
                        )
                      else if (_model!.projects.isEmpty && _model!.error == null)
                        _EmptyProjects()
                      else
                        for (final p in _model!.projects)
                          Padding(
                            padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
                            child: _ProjectRow(project: p, onOpen: () => _open(p), onRemove: () => _remove(p)),
                          ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// "Opened 2 h ago".
String relativeTime(BuildContext context, int unix) {
  final s = context.s;
  if (unix <= 0) return s.neverOpened;
  final d = DateTime.now().difference(DateTime.fromMillisecondsSinceEpoch(unix * 1000));
  final when = d.inMinutes < 1
      ? s.ago(0, 'min')
      : d.inHours < 1
      ? s.ago(d.inMinutes, 'min')
      : d.inDays < 1
      ? s.ago(d.inHours, 'h')
      : s.ago(d.inDays, 'd');
  return s.lastOpened(when);
}

class _ProjectRow extends StatelessWidget {
  const _ProjectRow({required this.project, required this.onOpen, required this.onRemove});
  final Project project;
  final VoidCallback onOpen, onRemove;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final missing = !project.exists;
    return Card(
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: missing ? null : onOpen,
        child: Padding(
          padding: const EdgeInsets.all(NasaqSpace.s4),
          child: Row(
            children: [
              Opacity(
                opacity: missing ? 0.5 : 1,
                child: Container(
                  width: 40,
                  height: 40,
                  decoration: BoxDecoration(color: t.primarySoft, borderRadius: BorderRadius.circular(NasaqRadius.sm)),
                  alignment: Alignment.center,
                  child: NasaqIcon('folder', color: t.onPrimarySoft),
                ),
              ),
              const SizedBox(width: NasaqSpace.s4),
              Expanded(
                child: Opacity(
                  opacity: missing ? 0.55 : 1,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          Flexible(
                            child: Text(project.name, style: context.text.titleSmall, overflow: TextOverflow.ellipsis),
                          ),
                          if (missing) ...[
                            const SizedBox(width: NasaqSpace.s2),
                            _Badge(text: s.folderMissing, color: t.warning, background: t.warningSoft),
                          ],
                        ],
                      ),
                      const SizedBox(height: 2),
                      Align(
                        alignment: AlignmentDirectional.centerStart,
                        child: MonoText(project.path, color: t.textMuted, size: 12, maxLines: 1),
                      ),
                      Text(relativeTime(context, project.lastOpenedUnix), style: context.text.bodySmall),
                    ],
                  ),
                ),
              ),
              IconButton(
                tooltip: s.removeFromList,
                onPressed: onRemove,
                icon: NasaqIcon('trash', size: 18, color: t.textMuted),
              ),
              if (!missing) NasaqIcon('chevron-right', size: 18, color: t.textSubtle),
            ],
          ),
        ),
      ),
    );
  }
}

class _Badge extends StatelessWidget {
  const _Badge({required this.text, required this.color, required this.background});
  final String text;
  final Color color, background;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 2),
    decoration: BoxDecoration(color: background, borderRadius: BorderRadius.circular(NasaqRadius.xs)),
    child: Text(text, style: context.text.labelMedium?.copyWith(color: color, fontSize: 12)),
  );
}

class _EmptyProjects extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return Container(
      padding: const EdgeInsets.all(NasaqSpace.s10),
      decoration: BoxDecoration(
        color: context.tokens.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: context.tokens.border),
      ),
      child: Column(
        children: [
          const NasaqMark(size: 48),
          const SizedBox(height: NasaqSpace.s4),
          Text(s.noProjects, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s2),
          Text(
            s.noProjectsLead,
            textAlign: TextAlign.center,
            style: context.text.bodyMedium?.copyWith(color: context.tokens.textMuted),
          ),
        ],
      ),
    );
  }
}

class _ErrorBanner extends StatelessWidget {
  const _ErrorBanner({required this.error, required this.onRetry});
  final ProjectsError error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    return Container(
      margin: const EdgeInsets.only(bottom: NasaqSpace.s6),
      padding: const EdgeInsets.all(NasaqSpace.s5),
      decoration: BoxDecoration(
        color: t.dangerSoft,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.danger.withValues(alpha: 0.4)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              NasaqIcon('error', color: t.danger),
              const SizedBox(width: NasaqSpace.s2),
              Text(
                error.notFound ? s.engineNotFound : s.engineStopped,
                style: context.text.titleSmall?.copyWith(color: t.danger),
              ),
            ],
          ),
          const SizedBox(height: NasaqSpace.s2),
          MonoText(error.message, color: t.text, size: 12),
          if (error.notFound) ...[
            const SizedBox(height: NasaqSpace.s3),
            InlineCodeText(s.engineHelp, style: context.text.bodySmall),
            const SizedBox(height: NasaqSpace.s3),
            EnginePathField(onSaved: onRetry),
          ] else ...[
            const SizedBox(height: NasaqSpace.s3),
            OutlinedButton(onPressed: onRetry, child: Text(s.reload)),
          ],
        ],
      ),
    );
  }
}

/// A folder path field (Mono, left to right) with *Choose…* for the system folder dialog.
class FolderField extends StatelessWidget {
  const FolderField({
    super.key,
    required this.controller,
    required this.pickDirectory,
    this.hint,
    this.error,
    this.autofocus = false,
    this.onChanged,
    this.onSubmitted,
  });
  final TextEditingController controller;
  final DirectoryPicker pickDirectory;
  final String? hint, error;
  final bool autofocus;
  final VoidCallback? onChanged;
  final VoidCallback? onSubmitted;

  Future<void> _choose(BuildContext context) async {
    final dir = await pickDirectory(context.s.useThisFolder);
    if (dir == null || dir.isEmpty) return;
    controller.text = dir;
    onChanged?.call();
  }

  @override
  Widget build(BuildContext context) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Expanded(
        child: Directionality(
          textDirection: TextDirection.ltr,
          child: TextField(
            controller: controller,
            autofocus: autofocus,
            style: context.mono(),
            decoration: InputDecoration(hintText: hint, errorText: error),
            onChanged: (_) => onChanged?.call(),
            onSubmitted: (_) => onSubmitted?.call(),
          ),
        ),
      ),
      const SizedBox(width: NasaqSpace.s2),
      SizedBox(
        height: 44,
        child: OutlinedButton.icon(
          onPressed: () => _choose(context),
          icon: const NasaqIcon('folder', size: 16),
          label: Text(context.s.chooseFolder),
        ),
      ),
    ],
  );
}

/// "Create project": a name and an optional folder.
class CreateProjectDialog extends StatefulWidget {
  const CreateProjectDialog({super.key, this.pickDirectory = systemDirectoryPicker});
  final DirectoryPicker pickDirectory;

  @override
  State<CreateProjectDialog> createState() => _CreateProjectDialogState();
}

class _CreateProjectDialogState extends State<CreateProjectDialog> {
  final _name = TextEditingController();
  final _path = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _name.dispose();
    _path.dispose();
    super.dispose();
  }

  static String slug(String name) {
    final s = name.trim().toLowerCase().replaceAll(RegExp(r'[^a-z0-9\u0600-\u06FF]+'), '-');
    return s.replaceAll(RegExp(r'^-+|-+$'), '');
  }

  void _submit() {
    if (_name.text.trim().isEmpty) {
      setState(() => _error = context.s.nameRequired);
      return;
    }
    Navigator.pop(context, (_name.text.trim(), _path.text.trim().isEmpty ? null : _path.text.trim()));
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return AlertDialog(
      title: Text(s.createProject),
      content: SizedBox(
        width: 480,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(s.projectName, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s2),
            TextField(
              controller: _name,
              autofocus: true,
              decoration: InputDecoration(errorText: _error),
              onChanged: (_) => setState(() => _error = null),
              onSubmitted: (_) => _submit(),
            ),
            const SizedBox(height: NasaqSpace.s4),
            Text(s.folderOptional, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s2),
            FolderField(
              controller: _path,
              pickDirectory: widget.pickDirectory,
              hint: s.folderDefaultHint(slug(_name.text).isEmpty ? 'my-app' : slug(_name.text)),
              onSubmitted: _submit,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(onPressed: _submit, child: Text(s.createProject)),
      ],
    );
  }
}

/// "Open folder": a path, typed or chosen, checked before it goes to `nasaq project add`.
class OpenFolderDialog extends StatefulWidget {
  const OpenFolderDialog({super.key, this.pickDirectory = systemDirectoryPicker});
  final DirectoryPicker pickDirectory;

  @override
  State<OpenFolderDialog> createState() => _OpenFolderDialogState();
}

class _OpenFolderDialogState extends State<OpenFolderDialog> {
  final _path = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _path.dispose();
    super.dispose();
  }

  void _submit() {
    var p = _path.text.trim();
    if (p.length > 1 && p.startsWith('"') && p.endsWith('"')) p = p.substring(1, p.length - 1);
    if (p.startsWith('~')) {
      final home = Platform.environment[Platform.isWindows ? 'USERPROFILE' : 'HOME'] ?? '';
      p = home + p.substring(1);
    }
    if (p.isEmpty || !Directory(p).existsSync()) {
      setState(() => _error = context.s.folderNotExist);
      return;
    }
    Navigator.pop(context, p);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return AlertDialog(
      title: Text(s.openFolder),
      content: SizedBox(
        width: 520,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(s.folderPath, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s2),
            FolderField(
              controller: _path,
              pickDirectory: widget.pickDirectory,
              autofocus: true,
              hint: Platform.isWindows ? r'C:\Users\me\code\my-app' : '~/code/my-app',
              error: _error,
              onChanged: () => setState(() => _error = null),
              onSubmitted: _submit,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(onPressed: _submit, child: Text(s.addFolder)),
      ],
    );
  }
}
