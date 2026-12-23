import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../setup/setup_checklist.dart';
import '../widgets/app_prefs.dart';
import '../widgets/markdown.dart' show InlineCodeText;
import '../widgets/nasaq_icon.dart';
import 'mode.dart';
import 'page.dart';
import 'provider_forms.dart';

/// The permission mode NASAQ starts in when neither layer sets one.
const builtInMode = 'ask';

/// Settings: your defaults and this project's own (start mode, provider, model, whether the
/// project uses your default permission rules), providers, this session's model and mode, theme,
/// language and engine. Every value is read with `get_settings` and changed with `set_setting`;
/// the engine edits the files.
class SettingsView extends StatefulWidget {
  const SettingsView({super.key, required this.session, this.onOpenView});
  final WorkspaceSession session;

  /// Opens the view a getting-started fix names.
  final SetupViewOpener? onOpenView;

  @override
  State<SettingsView> createState() => _SettingsViewState();
}

class _SettingsViewState extends State<SettingsView> {
  String _scope = scopeProjectLayer;

  /// The engine's answer to the last change of each setting (by key), shown under its row.
  final _errors = <String, String>{};
  final _busy = <String>{};
  final _modelsAsked = <String>{};

  WorkspaceSession get session => widget.session;

  Future<void> _set(String key, String? value) async {
    setState(() {
      _busy.add(key);
      _errors.remove(key);
    });
    final err = await session.setSetting(key, scope: _scope, value: value);
    if (!mounted) return;
    setState(() {
      _busy.remove(key);
      if (err != null) _errors[key] = err;
    });
  }

  /// Lists [provider]'s models once, for the model choice.
  void _wantModels(String? provider) {
    if (provider == null || session.modelsByProvider.containsKey(provider) || !_modelsAsked.add(provider)) return;
    WidgetsBinding.instance.addPostFrameCallback((_) => session.refreshModels(provider: provider));
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) => Align(
        alignment: AlignmentDirectional.topStart,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 860),
          child: WorkspacePage(
            title: s.settings,
            children: [
              PrefSection(title: s.layersTitle, lead: s.layersLead, child: _layers(context)),
              PrefSection(title: s.providers, lead: s.providersLead, child: _providers(context)),
              PrefSection(
                title: s.thisSession,
                lead: s.thisSessionLead,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(s.model, style: context.text.labelMedium),
                    const SizedBox(height: NasaqSpace.s2),
                    ModelPicker(session: session),
                    const SizedBox(height: NasaqSpace.s5),
                    Text(s.permissionMode, style: context.text.labelMedium),
                    const SizedBox(height: NasaqSpace.s1),
                    InlineCodeText(s.permissionLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                    const SizedBox(height: NasaqSpace.s2),
                    for (final m in session.modes)
                      Padding(
                        padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
                        child: _ModeOption(mode: m, session: session),
                      ),
                  ],
                ),
              ),
              PrefSection(
                title: s.theme,
                child: const Align(alignment: AlignmentDirectional.centerStart, child: ThemePicker()),
              ),
              PrefSection(
                title: s.language,
                child: const Align(alignment: AlignmentDirectional.centerStart, child: LanguagePicker()),
              ),
              PrefSection(
                title: s.engine,
                lead: s.engineHelp,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (session.ready != null)
                      Padding(
                        padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
                        child: Row(
                          children: [
                            MonoText(s.engineVersion(session.ready!.version), color: t.textMuted, size: 12),
                            const SizedBox(width: NasaqSpace.s3),
                            Flexible(child: MonoText(session.ready!.cwd, color: t.textSubtle, size: 12, maxLines: 1)),
                          ],
                        ),
                      ),
                    const EnginePathField(),
                    const SizedBox(height: NasaqSpace.s3),
                    Align(
                      alignment: AlignmentDirectional.centerStart,
                      child: OutlinedButton.icon(
                        onPressed: session.start,
                        icon: const NasaqIcon('runs', size: 16),
                        label: Text(s.restartEngine),
                      ),
                    ),
                  ],
                ),
              ),
              PrefSection(
                title: s.getStarted,
                lead: s.getStartedLead,
                child: SetupChecklist(model: session.setup, titled: false, onOpenView: widget.onOpenView ?? (_) {}),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _layers(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final st = session.settings;
    final project = _scope == scopeProjectLayer;
    final disabled = project && st != null && !st.isProject;
    final rows = <Widget>[];
    if (st != null) {
      final mode = st['mode'], provider = st['provider'], model = st['model'], inherit = st['inherit_rules'];
      if (mode != null) {
        rows.add(
          _row(
            context,
            item: mode,
            title: s.settingStartMode,
            lead: s.settingStartModeLead,
            shown: (v) => v ?? s.notSetBuiltIn(builtInMode),
            choose: (anchor) => _menu(anchor, mode.choices ?? const ['plan', 'ask', 'auto', 'bypass'], _value(mode)),
            clearable: !project && mode.defaultValue != null,
          ),
        );
      }
      if (provider != null) {
        rows.add(
          _row(
            context,
            item: provider,
            title: s.settingProvider,
            lead: s.settingProviderLead,
            shown: (v) => v ?? s.notSetValue,
            choose: (provider.choices ?? const []).isEmpty
                ? null
                : (anchor) => _menu(anchor, provider.choices!, _value(provider)),
          ),
        );
      }
      if (model != null) {
        final p = project
            ? SettingItem.text(provider?.projectValue) ?? SettingItem.text(provider?.defaultValue)
            : SettingItem.text(provider?.defaultValue);
        _wantModels(p);
        final models = p == null ? const <String>[] : session.modelsByProvider[p] ?? const <String>[];
        rows.add(
          _row(
            context,
            item: model,
            title: s.settingModel,
            lead: p == null ? s.settingModelLead : s.settingModelOf(p),
            shown: (v) => v ?? s.notSetValue,
            mono: true,
            choose: models.isEmpty ? null : (_) => _pickModel(context, models, _value(model)),
          ),
        );
      }
      final cap = st['budget_cap'];
      if (cap != null) {
        rows.add(
          _row(
            context,
            item: cap,
            title: s.settingBudgetCap,
            lead: s.settingBudgetCapLead,
            shown: (v) => v == null ? s.noCapSet : '\$$v',
            mono: true,
            choose: (_) => _askCap(context, _value(cap)),
            clearable: !project && cap.defaultValue != null,
          ),
        );
      }
      final notify = st['notify'];
      if (notify != null) {
        rows.add(
          _row(
            context,
            item: notify,
            title: s.settingNotify,
            lead: [s.settingNotifyLead, ?s.notifyOsNote(notify.os, notify.osReason)].join(' '),
            shown: s.notifyValue,
            choose: (_) => _askNotify(context, _value(notify), notify),
            clearable: !project && notify.defaultValue != null,
          ),
        );
      }
      final sound = st['sound'];
      if (sound != null) rows.add(_soundRow(context, sound));
      if (project && inherit != null) rows.add(_inheritRow(context, inherit));
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: SegmentedButton<String>(
            key: const ValueKey('settings-scope'),
            showSelectedIcon: false,
            segments: [
              ButtonSegment(value: scopeDefault, label: Text(s.scopeDefaults)),
              ButtonSegment(value: scopeProjectLayer, label: Text(s.scopeProject)),
            ],
            selected: {_scope},
            onSelectionChanged: (v) => setState(() {
              _scope = v.first;
              _errors.clear();
            }),
          ),
        ),
        const SizedBox(height: NasaqSpace.s2),
        Text(
          project ? s.projectScopeLead : s.defaultsScopeLead,
          style: context.text.bodySmall?.copyWith(color: t.textMuted),
        ),
        const SizedBox(height: NasaqSpace.s3),
        if (disabled) _Banner(text: s.notAProject, tone: t.warning, soft: t.warningSoft),
        if (session.settingsError != null) _Banner(text: session.settingsError!, tone: t.danger, soft: t.dangerSoft),
        if (st == null && session.settingsError == null)
          const Padding(
            padding: EdgeInsets.all(NasaqSpace.s4),
            child: Center(child: CircularProgressIndicator()),
          )
        else
          Container(
            decoration: BoxDecoration(
              color: t.surface,
              borderRadius: BorderRadius.circular(NasaqRadius.lg),
              border: Border.all(color: t.border),
            ),
            child: Column(
              children: [
                for (final (i, r) in rows.indexed) ...[if (i > 0) Divider(height: 1, color: t.border), r],
              ],
            ),
          ),
        if (st != null) ...[const SizedBox(height: NasaqSpace.s2), _files(context, st, project)],
      ],
    );
  }

  /// The value this layer sets for [item] (the default, or the project's own), as text.
  String? _value(SettingItem item) =>
      SettingItem.text(_scope == scopeDefault ? item.defaultValue : (item.projectSets ? item.projectValue : null));

  Widget _files(BuildContext context, SettingsMessage st, bool project) {
    final t = context.tokens;
    final paths = project
        ? [st.files['project_policy'], st.files['project']]
        : [st.files['default_policy'], st.files['default_instructions']];
    return Wrap(
      spacing: NasaqSpace.s3,
      children: [
        Text(context.s.savedIn, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
        for (final p in paths.whereType<String>()) MonoText(p, color: t.textSubtle, size: 11),
      ],
    );
  }

  /// One setting: its name, what this layer says and the actions for it.
  Widget _row(
    BuildContext context, {
    required SettingItem item,
    required String title,
    required String lead,
    required String Function(String? value) shown,
    required Future<String?> Function(BuildContext anchor)? choose,
    bool clearable = false,
    bool mono = false,
  }) {
    final s = context.s;
    final t = context.tokens;
    final project = _scope == scopeProjectLayer;
    // Only a project can have its own provider and model; the start mode and rules work in any folder.
    final disabled = project && session.settings?.isProject == false && (item.key == 'provider' || item.key == 'model');
    final own = project && item.projectSets;
    final busy = _busy.contains(item.key);
    final defaultText = shown(SettingItem.text(item.defaultValue));
    final valueText = project ? (own ? shown(SettingItem.text(item.projectValue)) : defaultText) : defaultText;
    Widget value(String text, Color color) => mono
        ? MonoText(text, color: color, weight: FontWeight.w500, maxLines: 1)
        : Text(text, style: context.text.labelLarge?.copyWith(color: color));
    final error = _errors[item.key] ?? item.error;
    return Padding(
      key: ValueKey('setting-${item.key}'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          LayoutBuilder(
            builder: (context, box) {
              final heading = Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(title, style: context.text.titleSmall),
                  const SizedBox(height: 2),
                  Text(lead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                ],
              );
              final shownValue = project && !own
                  ? Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(s.inheritsLabel, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
                        const SizedBox(width: NasaqSpace.s1),
                        Flexible(child: value(defaultText, t.textMuted)),
                      ],
                    )
                  : Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (own) ...[_Pill(s.scopeProject), const SizedBox(width: NasaqSpace.s2)],
                        Flexible(child: value(valueText, t.text)),
                      ],
                    );
              final actions = <Widget>[
                if (busy)
                  const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))
                else ...[
                  if (own)
                    TextButton(
                      key: ValueKey('use-default-${item.key}'),
                      onPressed: disabled ? null : () => _set(item.key, null),
                      child: Text(s.useDefault('')),
                    ),
                  if (clearable)
                    TextButton(
                      key: ValueKey('clear-${item.key}'),
                      onPressed: () => _set(item.key, null),
                      child: Text(s.useBuiltIn),
                    ),
                  Builder(
                    builder: (anchor) => OutlinedButton(
                      key: ValueKey('change-${item.key}'),
                      onPressed: disabled || choose == null
                          ? null
                          : () async {
                              final v = await choose(anchor);
                              if (v != null && mounted) await _set(item.key, v);
                            },
                      child: Text(project && !own ? s.customise : s.change),
                    ),
                  ),
                ],
              ];
              // Narrow: the value and actions go under the name.
              if (box.maxWidth < 600) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    heading,
                    const SizedBox(height: NasaqSpace.s2),
                    Row(
                      children: [
                        Expanded(
                          child: Align(alignment: AlignmentDirectional.centerStart, child: shownValue),
                        ),
                        const SizedBox(width: NasaqSpace.s2),
                        ...actions,
                      ],
                    ),
                  ],
                );
              }
              return Row(
                children: [
                  Expanded(child: heading),
                  const SizedBox(width: NasaqSpace.s4),
                  Flexible(
                    child: Align(alignment: AlignmentDirectional.centerEnd, child: shownValue),
                  ),
                  const SizedBox(width: NasaqSpace.s3),
                  ...actions,
                ],
              );
            },
          ),
          if (error != null)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s2),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  NasaqIcon('error', size: 14, color: t.danger),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(
                    child: InlineCodeText(error, style: context.text.bodySmall?.copyWith(color: t.danger)),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }

  Widget _inheritRow(BuildContext context, SettingItem item) {
    final s = context.s;
    final t = context.tokens;
    final inherits = item.projectValue != false;
    final error = _errors[item.key];
    return Padding(
      key: ValueKey('setting-${item.key}'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(s.settingInheritRules, style: context.text.titleSmall),
                    const SizedBox(height: 2),
                    Text(
                      inherits ? s.settingInheritRulesOn : s.settingInheritRulesOff,
                      style: context.text.bodySmall?.copyWith(color: t.textMuted),
                    ),
                  ],
                ),
              ),
              if (!inherits) ...[_Pill(s.scopeProject), const SizedBox(width: NasaqSpace.s3)],
              Switch(
                key: const ValueKey('inherit-rules'),
                value: inherits,
                onChanged: _busy.contains(item.key)
                    ? null
                    : (on) {
                        session.playSound(on ? 'toggle_on' : 'toggle_off');
                        _set(item.key, on ? null : 'false');
                      },
              ),
            ],
          ),
          if (error != null)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s2),
              child: InlineCodeText(error, style: context.text.bodySmall?.copyWith(color: t.danger)),
            ),
        ],
      ),
    );
  }

  /// Flips the `sound` setting of this layer. Turning sounds off plays `toggle_off` before the
  /// change, so it is still heard; turning them on plays `toggle_on` once they are on.
  Future<void> _setSound(bool on) async {
    if (!on) session.playSound('toggle_off');
    await _set('sound', on ? 'on' : 'off');
    if (on && mounted && !_errors.containsKey('sound')) session.playSound('toggle_on');
  }

  /// The `sound` setting as a switch: on or off in this layer; the project can keep its own value
  /// (*Use default*), and your defaults can go back to the built-in one (on).
  Widget _soundRow(BuildContext context, SettingItem item) {
    final s = context.s;
    final t = context.tokens;
    final project = _scope == scopeProjectLayer;
    final own = project && item.projectSets;
    final defaultValue = SettingItem.text(item.defaultValue);
    final value = (own ? SettingItem.text(item.projectValue) : defaultValue) ?? 'on';
    final busy = _busy.contains(item.key);
    final error = _errors[item.key] ?? item.error;
    return Padding(
      key: ValueKey('setting-${item.key}'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(s.settingSound, style: context.text.titleSmall),
                    const SizedBox(height: 2),
                    InlineCodeText(s.settingSoundLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                  ],
                ),
              ),
              const SizedBox(width: NasaqSpace.s3),
              if (project && !own)
                Text(s.inheritsLabel, style: context.text.bodySmall?.copyWith(color: t.textSubtle))
              else if (own)
                _Pill(s.scopeProject),
              const SizedBox(width: NasaqSpace.s2),
              Text(
                s.soundValue(value),
                style: context.text.labelLarge?.copyWith(color: project && !own ? t.textMuted : t.text),
              ),
              const SizedBox(width: NasaqSpace.s2),
              if (busy)
                const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))
              else ...[
                if (own)
                  TextButton(
                    key: const ValueKey('use-default-sound'),
                    onPressed: () => _set(item.key, null),
                    child: Text(s.useDefault('')),
                  ),
                if (!project && defaultValue != null)
                  TextButton(
                    key: const ValueKey('clear-sound'),
                    onPressed: () => _set(item.key, null),
                    child: Text(s.useBuiltIn),
                  ),
              ],
              Switch(key: const ValueKey('sound-switch'), value: value != 'off', onChanged: busy ? null : _setSound),
            ],
          ),
          if (error != null)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s2),
              child: InlineCodeText(error, style: context.text.bodySmall?.copyWith(color: t.danger)),
            ),
        ],
      ),
    );
  }

  /// A menu of [choices] under [anchor]; completes with the one picked.
  Future<String?> _menu(BuildContext anchor, List<String> choices, String? current) {
    final box = anchor.findRenderObject()! as RenderBox;
    final overlay = Overlay.of(anchor).context.findRenderObject()! as RenderBox;
    final rect = box.localToGlobal(Offset.zero, ancestor: overlay) & box.size;
    return showMenu<String>(
      context: anchor,
      position: RelativeRect.fromRect(rect.translate(0, rect.height), Offset.zero & overlay.size),
      items: [
        for (final c in choices)
          PopupMenuItem(
            value: c,
            child: SizedBox(
              width: 200,
              child: Row(
                children: [
                  Expanded(child: MonoText(c)),
                  if (c == current) NasaqIcon('check', size: 14, color: context.tokens.onPrimarySoft),
                ],
              ),
            ),
          ),
      ],
    );
  }

  /// A dialog listing [models] with a filter; completes with the one picked.
  /// Asks for a cost cap in USD; null when cancelled.
  Future<String?> _askCap(BuildContext context, String? current) => showDialog<String>(
    context: context,
    builder: (context) => _CapDialog(current: current),
  );

  /// Asks which OS notifications to show (M11): every kind, none, or the kinds picked.
  Future<String?> _askNotify(BuildContext context, String? current, SettingItem item) => showDialog<String>(
    context: context,
    builder: (context) =>
        NotifyDialog(current: current, choices: item.choices, osNote: context.s.notifyOsNote(item.os, item.osReason)),
  );

  Future<String?> _pickModel(BuildContext context, List<String> models, String? current) => showDialog<String>(
    context: context,
    builder: (context) => _ModelDialog(models: models, current: current),
  );

  Widget _providers(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (session.providers.isEmpty)
          Padding(
            padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
            child: Text(s.noProviders, style: context.text.bodySmall),
          ),
        for (final p in session.providers)
          Padding(
            padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
            child: Card(
              key: ValueKey('provider-${p.name}'),
              child: Padding(
                padding: const EdgeInsetsDirectional.only(
                  start: NasaqSpace.s4,
                  end: NasaqSpace.s2,
                  top: NasaqSpace.s2,
                  bottom: NasaqSpace.s2,
                ),
                child: Row(
                  children: [
                    NasaqIcon('key', size: 18, color: t.textMuted),
                    const SizedBox(width: NasaqSpace.s3),
                    MonoText(p.name, weight: FontWeight.w500),
                    const SizedBox(width: NasaqSpace.s2),
                    Text(p.kind, style: context.text.bodySmall),
                    if (p.isDefault) ...[const SizedBox(width: NasaqSpace.s2), _Pill(s.defaultBadge)],
                    const SizedBox(width: NasaqSpace.s3),
                    if (p.defaultModel != null)
                      Flexible(child: MonoText(p.defaultModel!, color: t.textMuted, size: 12, maxLines: 1))
                    else
                      const Spacer(),
                    if (p.defaultModel != null) const Spacer(),
                    if (!p.isDefault)
                      TextButton(
                        key: ValueKey('make-default-${p.name}'),
                        onPressed: () => _makeDefault(p.name),
                        child: Text(s.makeDefault),
                      ),
                    IconButton(
                      key: ValueKey('remove-${p.name}'),
                      tooltip: s.removeProvider,
                      onPressed: () => _remove(context, p.name),
                      icon: NasaqIcon('trash', size: 16, color: t.danger),
                    ),
                  ],
                ),
              ),
            ),
          ),
        if (_errors['providers'] != null)
          Padding(
            padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
            child: InlineCodeText(_errors['providers']!, style: context.text.bodySmall?.copyWith(color: t.danger)),
          ),
        const SizedBox(height: NasaqSpace.s3),
        AddProviderForm(add: session.addProvider, primary: false, onAdded: session.refreshSettings),
      ],
    );
  }

  Future<void> _makeDefault(String name) async {
    final err = await session.setSetting('provider', scope: scopeDefault, value: name);
    if (mounted) setState(() => err == null ? _errors.remove('providers') : _errors['providers'] = err);
  }

  Future<void> _remove(BuildContext context, String name) async {
    final s = context.s;
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.removeProviderTitle(name)),
        content: SizedBox(width: 420, child: Text(s.removeProviderBody)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.removeProviderConfirm),
          ),
        ],
      ),
    );
    if (yes != true) return;
    final err = await session.removeProvider(name);
    if (mounted) setState(() => err == null ? _errors.remove('providers') : _errors['providers'] = err);
  }
}

/// A small label for where a value is set.
class _Pill extends StatelessWidget {
  const _Pill(this.text);
  final String text;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
      decoration: BoxDecoration(color: t.primarySoft, borderRadius: BorderRadius.circular(NasaqRadius.xs)),
      child: Text(text, style: context.text.labelMedium?.copyWith(color: t.onPrimarySoft, fontSize: 12)),
    );
  }
}

/// A line of news about the settings: why they can't be changed, or what failed.
class _Banner extends StatelessWidget {
  const _Banner({required this.text, required this.tone, required this.soft});
  final String text;
  final Color tone, soft;

  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.only(bottom: NasaqSpace.s3),
    padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
    decoration: BoxDecoration(color: soft, borderRadius: BorderRadius.circular(NasaqRadius.md)),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        NasaqIcon('info', size: 16, color: tone),
        const SizedBox(width: NasaqSpace.s2),
        Expanded(
          child: InlineCodeText(text, style: context.text.bodySmall?.copyWith(color: context.tokens.text)),
        ),
      ],
    ),
  );
}

/// Models with a filter, for a default or project model.
class _ModelDialog extends StatefulWidget {
  const _ModelDialog({required this.models, this.current});
  final List<String> models;
  final String? current;

  @override
  State<_ModelDialog> createState() => _ModelDialogState();
}

class _ModelDialogState extends State<_ModelDialog> {
  final _filter = TextEditingController();

  @override
  void initState() {
    super.initState();
    _filter.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _filter.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final q = _filter.text.trim().toLowerCase();
    final models = widget.models.where((m) => m.toLowerCase().contains(q)).toList();
    return AlertDialog(
      title: Text(s.chooseModel),
      content: SizedBox(
        width: 460,
        height: 380,
        child: Column(
          children: [
            TextField(
              controller: _filter,
              autofocus: true,
              decoration: InputDecoration(hintText: s.filterModels),
            ),
            const SizedBox(height: NasaqSpace.s2),
            Expanded(
              child: ListView(
                children: [
                  for (final m in models)
                    ListTile(
                      dense: true,
                      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(NasaqRadius.xs)),
                      selected: m == widget.current,
                      title: MonoText(m, color: m == widget.current ? t.onPrimarySoft : t.text, maxLines: 1),
                      onTap: () => Navigator.pop(context, m),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel))],
    );
  }
}

class _ModeOption extends StatelessWidget {
  const _ModeOption({required this.mode, required this.session});
  final String mode;
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final selected = session.mode == mode;
    final danger = mode == 'bypass';
    final accent = danger ? t.danger : t.onPrimarySoft;
    return Material(
      color: selected ? (danger ? t.dangerSoft : t.primarySoft) : t.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        side: BorderSide(color: selected ? accent : (danger ? t.danger.withValues(alpha: 0.4) : t.border)),
      ),
      child: InkWell(
        customBorder: RoundedRectangleBorder(borderRadius: BorderRadius.circular(NasaqRadius.md)),
        onTap: () => chooseMode(context, session, mode),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
          child: Row(
            children: [
              Container(
                width: 18,
                height: 18,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  border: Border.all(color: selected ? accent : t.borderStrong, width: selected ? 5 : 1.5),
                ),
              ),
              const SizedBox(width: NasaqSpace.s3),
              SizedBox(
                width: 64,
                child: MonoText(mode, color: danger ? t.danger : t.text, weight: FontWeight.w500),
              ),
              Expanded(
                child: Text(
                  context.s.modeExplain(mode),
                  style: context.text.bodyMedium?.copyWith(color: danger ? t.danger : t.textMuted),
                ),
              ),
              if (danger) NasaqIcon('warning', size: 18, color: t.danger),
            ],
          ),
        ),
      ),
    );
  }
}

/// Asks for an AI cost cap in USD.
class _CapDialog extends StatefulWidget {
  const _CapDialog({required this.current});
  final String? current;

  @override
  State<_CapDialog> createState() => _CapDialogState();
}

class _CapDialogState extends State<_CapDialog> {
  late final _ctl = TextEditingController(text: widget.current ?? '');

  @override
  void dispose() {
    _ctl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return AlertDialog(
      title: Text(s.settingBudgetCap),
      content: TextField(
        key: const ValueKey('budget-cap-field'),
        controller: _ctl,
        autofocus: true,
        keyboardType: const TextInputType.numberWithOptions(decimal: true),
        textDirection: TextDirection.ltr,
        decoration: const InputDecoration(prefixText: '\$ '),
        onSubmitted: (v) => Navigator.of(context).pop(v.trim()),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('budget-cap-save'),
          onPressed: () => Navigator.of(context).pop(_ctl.text.trim()),
          child: Text(s.setCap),
        ),
      ],
    );
  }
}

/// Which OS notifications to show (the `notify` setting): every kind, none, or only the kinds
/// picked. Completes with `on`, `off` or the kinds separated by commas.
class NotifyDialog extends StatefulWidget {
  const NotifyDialog({super.key, this.current, this.choices, this.osNote});
  final String? current;

  /// The engine says this computer can't show OS notifications (or they are off in its
  /// environment), when it does.
  final String? osNote;

  /// The values the engine lists, if it does; the kinds in them are offered.
  final List<String>? choices;

  @override
  State<NotifyDialog> createState() => _NotifyDialogState();
}

class _NotifyDialogState extends State<NotifyDialog> {
  late String _mode;
  late final Set<String> _kinds;

  List<String> get _offered {
    final listed = [
      for (final c in widget.choices ?? const <String>[])
        if (c != 'on' && c != 'off') c,
    ];
    return listed.isEmpty ? noticeKinds : listed;
  }

  @override
  void initState() {
    super.initState();
    final v = (widget.current ?? 'on').trim();
    _mode = v.isEmpty || v == 'on' ? 'on' : (v == 'off' ? 'off' : 'only');
    _kinds = _mode == 'only'
        ? {
            for (final k in v.split(','))
              if (k.trim().isNotEmpty) k.trim(),
          }
        : {};
  }

  String? get _value => switch (_mode) {
    'only' =>
      _kinds.isEmpty
          ? null
          : [
              for (final k in _offered)
                if (_kinds.contains(k)) k,
            ].join(','),
    final m => m,
  };

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return AlertDialog(
      title: Text(s.settingNotify),
      content: SizedBox(
        width: 460,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SegmentedButton<String>(
                key: const ValueKey('notify-mode'),
                showSelectedIcon: false,
                segments: [
                  ButtonSegment(value: 'on', label: Text(s.notifyEvery)),
                  ButtonSegment(value: 'only', label: Text(s.notifyOnly)),
                  ButtonSegment(value: 'off', label: Text(s.notifyOff)),
                ],
                selected: {_mode},
                onSelectionChanged: (v) => setState(() => _mode = v.first),
              ),
              if (_mode == 'only') ...[
                const SizedBox(height: NasaqSpace.s2),
                for (final k in _offered)
                  CheckboxListTile(
                    key: ValueKey('notify-kind-$k'),
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    controlAffinity: ListTileControlAffinity.leading,
                    value: _kinds.contains(k),
                    onChanged: (on) => setState(() => on == true ? _kinds.add(k) : _kinds.remove(k)),
                    title: Text(s.noticeKind(k)),
                    subtitle: Text(s.noticeKindLead(k), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                  ),
                if (_kinds.isEmpty) Text(s.notifyPickOne, style: context.text.bodySmall?.copyWith(color: t.warning)),
              ],
              if (widget.osNote case final note?) ...[
                const SizedBox(height: NasaqSpace.s3),
                InlineCodeText(
                  note,
                  key: const ValueKey('notify-os-note'),
                  style: context.text.bodySmall?.copyWith(color: t.warning),
                ),
              ],
              const SizedBox(height: NasaqSpace.s3),
              InlineCodeText(s.notifyEnvNote, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(s.cancel)),
        FilledButton(
          key: const ValueKey('notify-save'),
          onPressed: _value == null ? null : () => Navigator.of(context).pop(_value),
          child: Text(s.saveNotify),
        ),
      ],
    );
  }
}
