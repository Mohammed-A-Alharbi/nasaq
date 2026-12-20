import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../l10n/strings.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/app_prefs.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show InlineCodeText, directionOf;
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart'
    show ConnectionCard, ConnectionStatusMark, ConnectionTester, NoticeLine, RunChip, TagChip;
import 'page.dart';

/// Asks the OS for a folder; null when cancelled. [confirm] labels the dialog's button.
typedef FolderPicker = Future<String?> Function(String confirm);

/// Asks the OS for a file with one of [extensions]; its path, or null when cancelled.
typedef FilePathPicker = Future<String?> Function(String label, List<String> extensions);

/// Reads a text file the owner picked.
typedef TextFileReader = Future<String> Function(String path);

/// The system folder dialog.
Future<String?> systemFolderPicker(String confirm) => getDirectoryPath(confirmButtonText: confirm);

/// The system file dialog.
Future<String?> systemFilePicker(String label, List<String> extensions) async => (await openFile(
  acceptedTypeGroups: [XTypeGroup(label: label, extensions: extensions)],
))?.path;

/// Reads a picked file as UTF-8.
Future<String> readTextFile(String path) => File(path).readAsString();

/// Toolchain: the installed Hiraf (`list_hiraf`) with on/off (`set_hirfa_enabled`), pins
/// (`pin_hirfa`, `unpin_hirfa`) and removal (`remove_hirfa`); installing from a folder, a `.zip` or
/// a Git URL after a preview (`inspect_hirfa`, `install_hirfa`); importing MCP configs
/// (`import_mcp`) and testing the servers (`test_connection`); and checking the project's pins
/// (`verify_hiraf`). The engine reads, checks and writes everything; this only shows it.
class ToolchainView extends StatefulWidget {
  const ToolchainView({
    super.key,
    required this.session,
    this.pickFolder = systemFolderPicker,
    this.pickFile = systemFilePicker,
    this.readText = readTextFile,
  });
  final WorkspaceSession session;

  /// The dialogs behind *Choose folder…*, *Choose .zip…* and *Choose .json…*; tests replace them.
  final FolderPicker pickFolder;
  final FilePathPicker pickFile;
  final TextFileReader readText;

  @override
  State<ToolchainView> createState() => _ToolchainViewState();
}

/// What a Hirfa's menu does.
enum _HirfaAction { pinThis, pinNewest, unpin, removeThis, removeAll }

class _ToolchainViewState extends State<ToolchainView> {
  /// Where on/off applies: this project's lock (the default) or every project.
  String _enableScope = hirfaScopeProject;

  /// The Hiraf with a command in flight, and the engine's answer to the last one, by id.
  final _busy = <String>{};
  final _errors = <String, String>{};

  WorkspaceSession get session => widget.session;

  Future<void> _run(String id, Future<String?> Function() action) async {
    setState(() {
      _busy.add(id);
      _errors.remove(id);
    });
    final err = await action();
    if (!mounted) return;
    setState(() {
      _busy.remove(id);
      if (err != null) _errors[id] = err;
    });
  }

  Future<void> _toggle(HirfaInfo h, bool on) =>
      _run(h.id, () => session.setHirfaEnabled(h.id, on, scope: _enableScope));

  Future<void> _act(HirfaInfo h, _HirfaAction a) async {
    switch (a) {
      case _HirfaAction.pinThis:
        await _run(h.id, () => session.pinHirfa(h.id, version: h.version));
      case _HirfaAction.pinNewest:
        await _run(h.id, () => session.pinHirfa(h.id));
      case _HirfaAction.unpin:
        await _run(h.id, () => session.unpinHirfa(h.id));
      case _HirfaAction.removeThis || _HirfaAction.removeAll:
        final all = a == _HirfaAction.removeAll;
        final project = h.source == 'project';
        final folder = all && !project ? h.folder : h.dir;
        if (!await _confirmRemove(h, folder) || !mounted) return;
        final messenger = ScaffoldMessenger.maybeOf(context);
        final s = context.s;
        await _run(h.id, () async {
          final (removed, err) = await session.removeHirfa(
            h.id,
            version: all || project ? null : h.version,
            scope: project ? hirfaScopeProject : hirfaScopeLibrary,
          );
          if (removed != null) messenger?.showSnackBar(SnackBar(content: Text(s.removedFolders(removed.length))));
          return err;
        });
    }
  }

  Future<bool> _confirmRemove(HirfaInfo h, String folder) async {
    final s = context.s;
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.removeHirfaTitle(h.name)),
        content: SizedBox(
          width: 460,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(s.removeHirfaBody),
              const SizedBox(height: NasaqSpace.s2),
              MonoText(folder, key: const ValueKey('remove-folder'), size: 12),
            ],
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(
            key: const ValueKey('confirm-remove-hirfa'),
            style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.deleteFolder),
          ),
        ],
      ),
    );
    return yes == true;
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return ListenableBuilder(
      listenable: Listenable.merge([session, session.setup]),
      builder: (context, _) => Align(
        alignment: AlignmentDirectional.topStart,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 900),
          child: WorkspacePage(
            title: s.toolchain,
            lead: s.toolchainLead,
            children: [
              PrefSection(title: s.installedHiraf, lead: s.installedHirafLead, child: _installed(context)),
              PrefSection(
                title: s.installHirfa,
                lead: s.installHirfaLead,
                child: _InstallPanel(session: session, pickFolder: widget.pickFolder, pickFile: widget.pickFile),
              ),
              PrefSection(
                title: s.importMcp,
                lead: s.importMcpLead,
                child: _ImportPanel(session: session, pickFile: widget.pickFile, readText: widget.readText),
              ),
              PrefSection(
                title: s.pinnedVersions,
                lead: s.pinnedVersionsLead,
                child: _VerifyPanel(session: session),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _installed(BuildContext context) {
    final s = context.s;
    final list = session.hiraf;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s3,
          runSpacing: NasaqSpace.s2,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(s.onOffAppliesTo, style: context.text.labelMedium),
            SegmentedButton<String>(
              key: const ValueKey('enable-scope'),
              showSelectedIcon: false,
              segments: [
                ButtonSegment(value: hirfaScopeProject, label: Text(s.scopeProject)),
                ButtonSegment(value: hirfaScopeLibrary, label: Text(s.scopeAllProjects)),
              ],
              selected: {_enableScope},
              onSelectionChanged: (v) => setState(() => _enableScope = v.first),
            ),
          ],
        ),
        const SizedBox(height: NasaqSpace.s3),
        if (session.hirafError != null) NoticeLine(session.hirafError!, danger: true),
        if (list == null && session.hirafError == null)
          const Center(child: NasaqMark(size: 36, loading: true))
        else if (list != null && list.isEmpty)
          InlineCodeText(s.noHiraf, key: const ValueKey('no-hiraf'), style: context.text.bodyMedium)
        else
          for (final h in list ?? const <HirfaInfo>[])
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
              child: _HirfaCard(
                key: ValueKey('hirfa-${h.id}'),
                hirfa: h,
                busy: _busy.contains(h.id),
                error: _errors[h.id],
                onToggle: (on) => _toggle(h, on),
                onAction: (a) => _act(h, a),
                preparing: session.setup.running('env:${h.id}'),
                prepareError: session.setup.errors['env:${h.id}'],
                prepared: session.setup.prepared[h.id],
                onPrepare: () => session.setup.prepareHirfa(h.id),
              ),
            ),
      ],
    );
  }
}

/// One installed Hirfa: name, version and source, what it provides, the on/off switch and a menu.
class _HirfaCard extends StatelessWidget {
  const _HirfaCard({
    super.key,
    required this.hirfa,
    required this.busy,
    required this.error,
    required this.onToggle,
    required this.onAction,
    required this.preparing,
    required this.prepareError,
    required this.prepared,
    required this.onPrepare,
  });
  final HirfaInfo hirfa;
  final bool busy;
  final String? error;
  final ValueChanged<bool> onToggle;
  final ValueChanged<_HirfaAction> onAction;

  /// Whether `prepare_hirfa_env` for it is running, why the last one failed, and what it did.
  final bool preparing;
  final String? prepareError;
  final List<HirfaEnvResult>? prepared;
  final VoidCallback onPrepare;

  List<PopupMenuEntry<_HirfaAction>> _menu(S s) {
    final h = hirfa;
    final library = h.canPin;
    PopupMenuItem<_HirfaAction> item(_HirfaAction a, String label) =>
        PopupMenuItem(key: ValueKey('${a.name}-${h.id}'), value: a, child: Text(label));
    final pins = [
      if (library && h.pinned != h.version) item(_HirfaAction.pinThis, s.pinVersion(h.version)),
      if (library && h.versions.isNotEmpty && h.pinned != h.versions.first) item(_HirfaAction.pinNewest, s.pinNewest),
      if (h.pinned != null) item(_HirfaAction.unpin, s.unpinHirfa),
    ];
    final removes = [
      if (h.canRemove && h.source != 'project') item(_HirfaAction.removeThis, s.removeVersion(h.version)),
      if (h.canRemove && h.source != 'project' && h.versions.length > 1)
        item(_HirfaAction.removeAll, s.removeAllVersions),
      if (h.canRemove && h.source == 'project') item(_HirfaAction.removeThis, s.removeFromProject),
    ];
    return [...pins, if (pins.isNotEmpty && removes.isNotEmpty) const PopupMenuDivider(), ...removes];
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final h = hirfa;
    final off = !h.enabled;
    final others = h.versions.where((v) => v != h.version).toList();
    final menu = _menu(s);
    final state = off
        ? (h.projectEnabled == false ? s.hirfaOffHere : s.hirfaOffEverywhere)
        : (h.projectEnabled == true && h.disabledEverywhere ? s.hirfaOnHere : null);
    return Card(
      color: off ? t.sunken : null,
      child: Padding(
        padding: const EdgeInsets.all(NasaqSpace.s4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: NasaqSpace.s2,
                        runSpacing: NasaqSpace.s1,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(h.name, style: context.text.titleSmall?.copyWith(color: off ? t.textMuted : null)),
                          MonoText(h.id, color: t.textSubtle, size: 12),
                          MonoText(h.version, key: ValueKey('version-${h.id}'), color: off ? t.textMuted : t.text),
                          TagChip(
                            s.hirfaSource(h.source),
                            key: ValueKey('source-${h.id}'),
                            bg: h.source == 'project' ? t.primarySoft : t.raised,
                            fg: h.source == 'project' ? t.onPrimarySoft : t.textMuted,
                          ),
                          if (h.pinned != null)
                            Container(
                              key: ValueKey('pinned-${h.id}'),
                              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
                              decoration: BoxDecoration(
                                color: t.infoSoft,
                                borderRadius: BorderRadius.circular(NasaqRadius.xs),
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  NasaqIcon('pin', size: 12, color: t.info),
                                  const SizedBox(width: NasaqSpace.s1),
                                  Text(
                                    s.pinnedBadge(h.pinned!),
                                    style: context.text.labelSmall?.copyWith(color: t.info),
                                  ),
                                ],
                              ),
                            ),
                        ],
                      ),
                      if (h.description.isNotEmpty)
                        Padding(
                          padding: const EdgeInsets.only(top: NasaqSpace.s1),
                          // The Hiraf's text is English for now; it reads in its own direction.
                          child: Text(
                            h.description,
                            textDirection: directionOf(h.description, Directionality.of(context)),
                            style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                          ),
                        ),
                    ],
                  ),
                ),
                const SizedBox(width: NasaqSpace.s2),
                if (busy)
                  const Padding(
                    padding: EdgeInsets.all(NasaqSpace.s2),
                    child: SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)),
                  ),
                Semantics(
                  label: s.hirfaSwitch(h.name),
                  child: Switch(key: ValueKey('switch-${h.id}'), value: h.enabled, onChanged: busy ? null : onToggle),
                ),
                if (menu.isNotEmpty)
                  PopupMenuButton<_HirfaAction>(
                    key: ValueKey('menu-${h.id}'),
                    tooltip: s.hirfaActions,
                    enabled: !busy,
                    icon: NasaqIcon('more', size: 18, color: t.textMuted),
                    itemBuilder: (_) => menu,
                    onSelected: onAction,
                  ),
              ],
            ),
            if (state != null)
              Padding(
                key: ValueKey('state-${h.id}'),
                padding: const EdgeInsets.only(top: NasaqSpace.s1),
                child: Text(state, style: context.text.labelMedium?.copyWith(color: t.textMuted)),
              ),
            if (others.isNotEmpty) _ChipRow(label: s.otherVersions, items: others, keyPrefix: 'other-${h.id}'),
            if (off)
              Padding(
                padding: const EdgeInsets.only(top: NasaqSpace.s2),
                child: Text(s.hirfaOffProvidesNothing, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
              )
            else ...[
              if (h.skills.isNotEmpty) _ChipRow(label: s.skills, items: h.skills),
              if (h.capabilities.isNotEmpty) _ChipRow(label: s.capabilities, items: h.capabilities),
              if (h.connections.isNotEmpty) _ChipRow(label: s.connections, items: h.connections),
            ],
            if (h.env.needsPackages && !off) _packages(context),
            if (h.note != null) NoticeLine(h.note!, danger: false, key: ValueKey('note-${h.id}')),
            if (error != null) NoticeLine(error!, danger: true, key: ValueKey('hirfa-error-${h.id}')),
          ],
        ),
      ),
    );
  }

  /// Its packages: ready or not prepared, *Prepare packages* (or progress while it runs), and
  /// packages that didn't install as a warning.
  Widget _packages(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final env = hirfa.env;
    final id = hirfa.id;
    final secs = prepared?.where((r) => r.ok).fold<int>(0, (n, r) => n + r.secs);
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s2),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              TagChip(
                env.ready ? s.packagesReady : s.packagesNotPrepared,
                key: ValueKey('env-$id'),
                bg: env.ready ? t.successSoft : t.warningSoft,
                fg: env.ready ? t.success : t.warning,
              ),
              for (final p in env.packages) _MonoChip(p),
              if (preparing)
                Row(
                  key: ValueKey('env-preparing-$id'),
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2)),
                    const SizedBox(width: NasaqSpace.s2),
                    Text(s.preparingPackages, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                  ],
                )
              else if (!env.ready)
                OutlinedButton(key: ValueKey('prepare-$id'), onPressed: onPrepare, child: Text(s.preparePackages))
              else if (secs != null && secs > 0)
                Text(s.packagesPreparedIn(secs), style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
            ],
          ),
          if (env.failed.isNotEmpty)
            NoticeLine(s.packagesFailed(env.failed.join(', ')), danger: false, key: ValueKey('env-failed-$id')),
          if (prepareError != null) NoticeLine(prepareError!, danger: true, key: ValueKey('env-error-$id')),
        ],
      ),
    );
  }
}

/// A label and a row of mono chips: skill names, capability ids, versions.
class _ChipRow extends StatelessWidget {
  const _ChipRow({required this.label, required this.items, this.keyPrefix});
  final String label;
  final List<String> items;
  final String? keyPrefix;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: NasaqSpace.s2),
    child: Wrap(
      spacing: NasaqSpace.s1,
      runSpacing: NasaqSpace.s1,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        Padding(
          padding: const EdgeInsetsDirectional.only(end: NasaqSpace.s1),
          child: Text(label, style: context.text.labelMedium?.copyWith(color: context.tokens.textSubtle)),
        ),
        for (final i in items) _MonoChip(i, key: keyPrefix == null ? null : ValueKey('$keyPrefix-$i')),
      ],
    ),
  );
}

/// A small rounded label in mono: an id, a version.
class _MonoChip extends StatelessWidget {
  const _MonoChip(this.text, {super.key});
  final String text;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
    decoration: BoxDecoration(color: context.tokens.raised, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
    child: MonoText(text, size: 11, color: context.tokens.textMuted),
  );
}

/// Library or this project, for installs and imports.
class _ScopeChoice extends StatelessWidget {
  const _ScopeChoice({super.key, required this.label, required this.value, required this.onChanged});
  final String label, value;
  final ValueChanged<String>? onChanged;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return Wrap(
      spacing: NasaqSpace.s3,
      runSpacing: NasaqSpace.s2,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        Text(label, style: context.text.labelMedium),
        SegmentedButton<String>(
          showSelectedIcon: false,
          segments: [
            ButtonSegment(value: hirfaScopeLibrary, label: Text(s.scopeLibrary)),
            ButtonSegment(value: hirfaScopeProject, label: Text(s.scopeProject)),
          ],
          selected: {value},
          onSelectionChanged: onChanged == null ? null : (v) => onChanged!(v.first),
        ),
      ],
    );
  }
}

/// Install: a source, a preview of what it installs (`inspect_hirfa`), then `install_hirfa`.
class _InstallPanel extends StatefulWidget {
  const _InstallPanel({required this.session, required this.pickFolder, required this.pickFile});
  final WorkspaceSession session;
  final FolderPicker pickFolder;
  final FilePathPicker pickFile;

  @override
  State<_InstallPanel> createState() => _InstallPanelState();
}

class _InstallPanelState extends State<_InstallPanel> {
  final _source = TextEditingController();
  String _scope = hirfaScopeLibrary;
  bool _busy = false, _replace = false;
  String? _error;

  /// The preview, and the source and scope it was made for.
  HirfaPreview? _preview;
  String? _previewOf;

  @override
  void initState() {
    super.initState();
    _source.addListener(() {
      // A preview belongs to the source it was read from.
      if (_preview != null && _source.text.trim() != _previewOf) {
        setState(() {
          _preview = null;
          _replace = false;
        });
      }
    });
  }

  @override
  void dispose() {
    _source.dispose();
    super.dispose();
  }

  Future<void> _inspect() async {
    final src = _source.text.trim();
    if (src.isEmpty) {
      setState(() => _error = context.s.sourceRequired);
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    final (p, err) = await widget.session.inspectHirfa(src, scope: _scope);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
      _preview = p;
      _previewOf = p == null ? null : src;
      _replace = false;
    });
  }

  Future<void> _install() async {
    final p = _preview;
    final src = _previewOf;
    if (p == null || src == null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    final (done, err) = await widget.session.installHirfa(src, scope: _scope, replace: _replace);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
      if (done != null) {
        _preview = null;
        _previewOf = null;
        _replace = false;
        _source.clear();
      }
    });
    if (done != null) {
      ScaffoldMessenger.maybeOf(context)
          ?.showSnackBar(SnackBar(content: Text(context.s.installedSnack(done.id, done.version))));
    }
  }

  Future<void> _pick(Future<String?> Function() picker) async {
    final path = await picker();
    if (path == null || !mounted) return;
    _source.text = path;
    await _inspect();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final p = _preview;
    final blocked = p != null && p.exists && !_replace;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(NasaqSpace.s4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(s.hirfaSourceLabel, style: context.text.labelMedium),
            const SizedBox(height: NasaqSpace.s1),
            Directionality(
              textDirection: TextDirection.ltr,
              child: TextField(
                key: const ValueKey('hirfa-source'),
                controller: _source,
                autocorrect: false,
                style: context.mono(),
                decoration: const InputDecoration(hintText: 'https://github.com/…/hirfa.git'),
                onSubmitted: (_) => _inspect(),
              ),
            ),
            const SizedBox(height: NasaqSpace.s2),
            Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              children: [
                OutlinedButton.icon(
                  key: const ValueKey('pick-hirfa-folder'),
                  onPressed: _busy ? null : () => _pick(() => widget.pickFolder(s.useThisFolder)),
                  icon: const NasaqIcon('folder', size: 14),
                  label: Text(s.chooseFolderButton),
                ),
                OutlinedButton.icon(
                  key: const ValueKey('pick-hirfa-zip'),
                  onPressed: _busy ? null : () => _pick(() => widget.pickFile('zip', const ['zip'])),
                  icon: const NasaqIcon('file', size: 14),
                  label: Text(s.chooseZip),
                ),
              ],
            ),
            const SizedBox(height: NasaqSpace.s3),
            _ScopeChoice(
              key: const ValueKey('install-scope'),
              label: s.installTo,
              value: _scope,
              onChanged: _busy
                  ? null
                  : (v) {
                      setState(() => _scope = v);
                      // The destination depends on the scope: read it again.
                      if (_preview != null) _inspect();
                    },
            ),
            if (p != null) ...[const SizedBox(height: NasaqSpace.s3), _PreviewCard(preview: p)],
            if (p != null && p.exists)
              Padding(
                padding: const EdgeInsets.only(top: NasaqSpace.s2),
                child: CheckboxListTile(
                  key: const ValueKey('replace-installed'),
                  contentPadding: EdgeInsets.zero,
                  controlAffinity: ListTileControlAffinity.leading,
                  value: _replace,
                  onChanged: _busy ? null : (v) => setState(() => _replace = v ?? false),
                  title: Text(s.replaceInstalled),
                  subtitle: Text(s.alreadyInstalled(p.id, p.version)),
                ),
              ),
            if (_error != null) NoticeLine(_error!, danger: true, key: const ValueKey('install-error')),
            const SizedBox(height: NasaqSpace.s3),
            Wrap(
              alignment: WrapAlignment.end,
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (_busy) const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)),
                if (p == null)
                  FilledButton(
                    key: const ValueKey('inspect-hirfa'),
                    onPressed: _busy ? null : _inspect,
                    child: Text(_busy ? s.readingSource : s.showWhatItInstalls),
                  )
                else
                  FilledButton.icon(
                    key: const ValueKey('install-hirfa'),
                    onPressed: _busy || blocked ? null : _install,
                    icon: NasaqIcon(
                      'download',
                      size: 16,
                      color: _busy || blocked ? context.tokens.textSubtle : context.colors.onPrimary,
                    ),
                    label: Text(s.installAction(p.id, p.version)),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// What a source would install: what it provides, needs and connects to, whether it uses the
/// cloud, and where it goes.
class _PreviewCard extends StatelessWidget {
  const _PreviewCard({required this.preview});
  final HirfaPreview preview;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final p = preview;
    final provides = p.skills.isNotEmpty || p.capabilities.isNotEmpty;
    return Container(
      key: const ValueKey('hirfa-preview'),
      padding: const EdgeInsets.all(NasaqSpace.s4),
      decoration: BoxDecoration(
        color: t.sunken,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: NasaqSpace.s2,
            runSpacing: NasaqSpace.s1,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(p.name, style: context.text.titleSmall),
              MonoText(p.id, color: t.textSubtle, size: 12),
              MonoText(p.version, weight: FontWeight.w500),
            ],
          ),
          if (p.description.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s1),
              child: Text(
                p.description,
                textDirection: directionOf(p.description, Directionality.of(context)),
                style: context.text.bodyMedium?.copyWith(color: t.textMuted),
              ),
            ),
          if (p.usesCloud)
            Container(
              key: const ValueKey('uses-cloud'),
              margin: const EdgeInsets.only(top: NasaqSpace.s3),
              padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
              decoration: BoxDecoration(color: t.warningSoft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: NasaqIcon('warning', size: 16, color: t.warning),
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(
                    child: Text(s.usesCloudWarning, style: context.text.bodySmall?.copyWith(color: t.text)),
                  ),
                ],
              ),
            ),
          const SizedBox(height: NasaqSpace.s2),
          _label(context, s.providesLabel),
          if (!provides) Text(s.providesNothing, style: context.text.bodySmall),
          if (p.skills.isNotEmpty) _ChipRow(label: s.skills, items: p.skills),
          if (p.capabilities.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s2),
              child: Wrap(
                spacing: NasaqSpace.s2,
                runSpacing: NasaqSpace.s1,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(s.capabilities, style: context.text.labelMedium?.copyWith(color: t.textSubtle)),
                  for (final c in p.capabilities)
                    Wrap(
                      key: ValueKey('preview-capability-${c.id}'),
                      spacing: NasaqSpace.s1,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [_MonoChip(c.id), for (final r in c.runs.toSet()) RunChip(r)],
                    ),
                ],
              ),
            ),
          if (p.needs.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            _ChipRow(label: s.needsLabel, items: p.needs, keyPrefix: 'needs'),
          ],
          if (p.connections.isNotEmpty) _ChipRow(label: s.usesConnectionsLabel, items: p.connections),
          if (p.imported)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s2),
              child: Text(s.importedManifest, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
            ),
          if (p.destination != null) ...[
            const SizedBox(height: NasaqSpace.s3),
            _label(context, s.destinationLabel),
            MonoText(p.destination!, key: const ValueKey('preview-destination'), size: 12),
          ],
        ],
      ),
    );
  }

  Widget _label(BuildContext context, String text) =>
      Text(text, style: context.text.labelMedium?.copyWith(color: context.tokens.textSubtle));
}

/// Import MCP servers: a config's JSON, pasted or read from a file, given to `import_mcp`.
class _ImportPanel extends StatefulWidget {
  const _ImportPanel({required this.session, required this.pickFile, required this.readText});
  final WorkspaceSession session;
  final FilePathPicker pickFile;
  final TextFileReader readText;

  @override
  State<_ImportPanel> createState() => _ImportPanelState();
}

class _ImportPanelState extends State<_ImportPanel> {
  final _text = TextEditingController();
  String _scope = hirfaScopeLibrary;
  bool _busy = false;
  String? _error;
  List<McpImport>? _results;

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  Future<void> _pick() async {
    final path = await widget.pickFile('JSON', const ['json']);
    if (path == null || !mounted) return;
    try {
      final text = await widget.readText(path);
      if (!mounted) return;
      setState(() {
        _text.text = text;
        _error = null;
      });
    } on Object catch (e) {
      if (mounted) setState(() => _error = context.s.readFileFailed('$e'));
    }
  }

  Future<void> _import() async {
    final text = _text.text.trim();
    if (text.isEmpty) {
      setState(() => _error = context.s.pasteConfigFirst);
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    final (items, err) = await widget.session.importMcp(text, scope: _scope);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
      if (items != null) _results = items;
    });
  }

  Future<void> _setUp(McpImport r) => showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(context.s.setUpTitle(r.name)),
      content: SizedBox(
        width: 520,
        child: SingleChildScrollView(
          child: ListenableBuilder(
            listenable: widget.session,
            builder: (context, _) {
              final info = widget.session.connections?.where((c) => c.id == r.id).firstOrNull;
              return info == null
                  ? const Center(child: NasaqMark(size: 36, loading: true))
                  : ConnectionCard(key: ValueKey('setup-form-${r.id}'), info: info, session: widget.session);
            },
          ),
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(context.s.done))],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final results = _results;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Card(
          child: Padding(
            padding: const EdgeInsets.all(NasaqSpace.s4),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Directionality(
                  textDirection: TextDirection.ltr,
                  child: TextField(
                    key: const ValueKey('mcp-config'),
                    controller: _text,
                    minLines: 4,
                    maxLines: 12,
                    autocorrect: false,
                    enableSuggestions: false,
                    style: context.mono(size: 12),
                    decoration: const InputDecoration(hintText: '{ "mcpServers": { … } }'),
                  ),
                ),
                const SizedBox(height: NasaqSpace.s2),
                Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: OutlinedButton.icon(
                    key: const ValueKey('pick-mcp-json'),
                    onPressed: _busy ? null : _pick,
                    icon: const NasaqIcon('file', size: 14),
                    label: Text(s.chooseJson),
                  ),
                ),
                const SizedBox(height: NasaqSpace.s3),
                _ScopeChoice(
                  key: const ValueKey('import-scope'),
                  label: s.importTo,
                  value: _scope,
                  onChanged: _busy ? null : (v) => setState(() => _scope = v),
                ),
                if (_error != null) NoticeLine(_error!, danger: true, key: const ValueKey('import-error')),
                const SizedBox(height: NasaqSpace.s3),
                Wrap(
                  alignment: WrapAlignment.end,
                  spacing: NasaqSpace.s2,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    if (_busy) const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)),
                    FilledButton.icon(
                      key: const ValueKey('import-mcp'),
                      onPressed: _busy ? null : _import,
                      icon: NasaqIcon(
                        'upload',
                        size: 16,
                        color: _busy ? context.tokens.textSubtle : context.colors.onPrimary,
                      ),
                      label: Text(s.importServers),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
        if (results != null && results.isEmpty)
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s3),
            child: Text(s.noServersImported, key: const ValueKey('no-servers'), style: context.text.bodyMedium),
          ),
        for (final r in results ?? const <McpImport>[])
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s3),
            child: _ImportRow(
              key: ValueKey('imported-${r.id}'),
              result: r,
              session: widget.session,
              onSetUp: () => _setUp(r),
            ),
          ),
      ],
    );
  }
}

/// One imported server: transport, capability, whether it is connected (or the fields it needs),
/// which values went to the keychain, the engine's notes, and a test once it is connected.
class _ImportRow extends StatelessWidget {
  const _ImportRow({super.key, required this.result, required this.session, required this.onSetUp});
  final McpImport result;
  final WorkspaceSession session;
  final VoidCallback onSetUp;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = result;
    // Set up since the import: the connection list knows.
    final connected = session.connections?.where((c) => c.id == r.id).firstOrNull?.connected ?? r.connected;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(NasaqSpace.s4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Wrap(
                    spacing: NasaqSpace.s2,
                    runSpacing: NasaqSpace.s1,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      Text(r.name, style: context.text.titleSmall),
                      MonoText(r.id, color: t.textSubtle, size: 12),
                      TagChip(s.transportLabel(r.transport), bg: t.raised, fg: t.textMuted),
                      _MonoChip(r.capability),
                    ],
                  ),
                ),
                const SizedBox(width: NasaqSpace.s3),
                ConnectionStatusMark(key: ValueKey('import-status-${r.id}'), connected: connected),
              ],
            ),
            if (!connected && r.missing.isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(top: NasaqSpace.s2),
                child: Row(
                  children: [
                    Expanded(child: NoticeLine(s.needsFields(r.missing.join(', ')), danger: false)),
                    const SizedBox(width: NasaqSpace.s2),
                    OutlinedButton.icon(
                      key: ValueKey('setup-${r.id}'),
                      onPressed: onSetUp,
                      icon: const NasaqIcon('key', size: 14),
                      label: Text(s.setUpConnection),
                    ),
                  ],
                ),
              ),
            if (r.secrets.isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(top: NasaqSpace.s2),
                child: Row(
                  key: ValueKey('secrets-${r.id}'),
                  children: [
                    NasaqIcon('lock', size: 14, color: t.textMuted),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(child: Text(s.keptInKeychain(r.secrets.join(', ')), style: context.text.bodySmall)),
                  ],
                ),
              ),
            for (final n in r.notes)
              Padding(
                padding: const EdgeInsets.only(top: NasaqSpace.s1),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Padding(
                      padding: const EdgeInsets.only(top: 2),
                      child: NasaqIcon('info', size: 14, color: t.info),
                    ),
                    const SizedBox(width: NasaqSpace.s2),
                    Expanded(
                      // The engine's notes are English; they read in their own direction.
                      child: Directionality(
                        textDirection: directionOf(n, Directionality.of(context)),
                        child: InlineCodeText(n, style: context.text.bodySmall),
                      ),
                    ),
                  ],
                ),
              ),
            if (connected) ...[const SizedBox(height: NasaqSpace.s3), ConnectionTester(id: r.id, session: session)],
          ],
        ),
      ),
    );
  }
}

/// Check pins: `verify_hiraf`, then each pin with ✓ or ✗ and what was found.
class _VerifyPanel extends StatefulWidget {
  const _VerifyPanel({required this.session});
  final WorkspaceSession session;

  @override
  State<_VerifyPanel> createState() => _VerifyPanelState();
}

class _VerifyPanelState extends State<_VerifyPanel> {
  bool _busy = false;
  String? _error;
  List<PinCheck>? _checks;

  Future<void> _verify() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    final (items, err) = await widget.session.verifyHiraf();
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
      _checks = items;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final checks = _checks;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            OutlinedButton.icon(
              key: const ValueKey('verify-hiraf'),
              onPressed: _busy ? null : _verify,
              icon: const NasaqIcon('shield', size: 14),
              label: Text(s.checkPins),
            ),
            if (_busy) const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)),
          ],
        ),
        if (_error != null) NoticeLine(_error!, danger: true, key: const ValueKey('verify-error')),
        if (checks != null && checks.isEmpty)
          Padding(
            padding: const EdgeInsets.only(top: NasaqSpace.s3),
            child: Text(s.noPins, key: const ValueKey('no-pins'), style: context.text.bodyMedium),
          ),
        if (checks != null && checks.isNotEmpty)
          Container(
            margin: const EdgeInsets.only(top: NasaqSpace.s3),
            decoration: BoxDecoration(
              color: t.surface,
              borderRadius: BorderRadius.circular(NasaqRadius.lg),
              border: Border.all(color: t.border),
            ),
            child: Column(
              children: [
                for (final (i, c) in checks.indexed) ...[
                  if (i > 0) Divider(height: 1, color: t.border),
                  Padding(
                    key: ValueKey('pin-check-${c.id}'),
                    padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Padding(
                          padding: const EdgeInsets.only(top: 2),
                          child: NasaqIcon(
                            c.ok ? 'check' : 'close',
                            key: ValueKey('pin-${c.ok ? 'ok' : 'bad'}-${c.id}'),
                            size: 16,
                            color: c.ok ? t.success : t.danger,
                          ),
                        ),
                        const SizedBox(width: NasaqSpace.s3),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Wrap(
                                spacing: NasaqSpace.s2,
                                crossAxisAlignment: WrapCrossAlignment.center,
                                children: [
                                  MonoText(c.id, weight: FontWeight.w500),
                                  MonoText(c.version, color: t.textMuted),
                                  Text(
                                    s.pinState(c.state),
                                    style: context.text.labelMedium?.copyWith(color: c.ok ? t.success : t.danger),
                                  ),
                                ],
                              ),
                              if (c.detail.isNotEmpty)
                                Directionality(
                                  textDirection: directionOf(c.detail, Directionality.of(context)),
                                  child: InlineCodeText(c.detail, style: context.text.bodySmall),
                                ),
                            ],
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ],
            ),
          ),
      ],
    );
  }
}
