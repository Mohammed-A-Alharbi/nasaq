import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/app_prefs.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show InlineCodeText, directionOf;
import '../widgets/nasaq_icon.dart';
import 'page.dart';
import 'roles_view.dart' show BindingButton;

/// The `cloud` choices, from most private to least.
const cloudChoices = ['never', 'ask', 'allow'];

/// The model abilities a model step can ask for, in the order shown.
const modelAbilities = ['vision', 'image', 'text', 'embed'];

/// Capabilities: the project's privacy (`cloud`), each capability with the method it would use now
/// and why the others wouldn't (`list_capabilities`), pinning a method (`pin.<capability>`), the
/// connections the skills use (`list_connections`, `add_connection`, `remove_connection`) and the
/// model for each ability (`model.<ability>`). Privacy, pins and models are saved in the chosen
/// layer, your defaults or this project's; the engine checks and writes every change.
class CapabilitiesView extends StatefulWidget {
  const CapabilitiesView({super.key, required this.session});
  final WorkspaceSession session;

  @override
  State<CapabilitiesView> createState() => _CapabilitiesViewState();
}

class _CapabilitiesViewState extends State<CapabilitiesView> {
  String _scope = scopeProjectLayer;

  /// The engine's answer to the last change of each setting (by key), shown beside it.
  final _errors = <String, String>{};
  final _busy = <String>{};

  WorkspaceSession get session => widget.session;
  bool get _project => _scope == scopeProjectLayer;

  /// Project settings need a project; outside one only your defaults can change.
  bool get _disabled => _project && session.settings?.isProject == false;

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

  /// What this layer sets for [key]: your default, or the project's own (null when it inherits).
  String? _layerValue(String key) {
    final item = session.settings?[key];
    if (item == null) return null;
    return SettingItem.text(_project ? item.projectValue : item.defaultValue);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) => Align(
        alignment: AlignmentDirectional.topStart,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 900),
          child: WorkspacePage(
            title: s.capabilities,
            lead: s.capabilitiesLead,
            children: [
              PrefSection(title: s.privacy, lead: s.privacyLead, child: _privacy(context)),
              PrefSection(title: s.capabilityList, lead: s.capabilityListLead, child: _capabilities(context)),
              PrefSection(title: s.connections, lead: s.connectionsLead, child: _connections(context)),
              PrefSection(title: s.abilityModels, lead: s.abilityModelsLead, child: _models(context)),
            ],
          ),
        ),
      ),
    );
  }

  Widget _privacy(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final st = session.settings;
    final item = st?['cloud'];
    final own = _project && item?.projectValue != null;
    final defaultValue = SettingItem.text(item?.defaultValue) ?? 'ask';
    final selected = _project ? SettingItem.text(item?.projectValue) ?? defaultValue : defaultValue;
    final busy = _busy.contains('cloud');
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: SegmentedButton<String>(
            key: const ValueKey('capabilities-scope'),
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
          _project ? s.projectScopeLead : s.defaultsScopeLead,
          style: context.text.bodySmall?.copyWith(color: t.textMuted),
        ),
        const SizedBox(height: NasaqSpace.s3),
        if (_disabled) _Banner(text: s.notAProject, tone: t.warning, soft: t.warningSoft),
        if (session.settingsError != null) _Banner(text: session.settingsError!, tone: t.danger, soft: t.dangerSoft),
        if (st == null && session.settingsError == null)
          const Center(child: NasaqMark(size: 36, loading: true))
        else ...[
          for (final v in cloudChoices)
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
              child: _CloudOption(
                value: v,
                selected: v == selected,
                inherited: _project && !own,
                onTap: _disabled || busy ? null : () => _set('cloud', v),
              ),
            ),
          Row(
            key: const ValueKey('cloud-layer'),
            children: [
              if (own) ...[
                _Pill(s.scopeProject),
                const SizedBox(width: NasaqSpace.s2),
                TextButton(
                  key: const ValueKey('use-default-cloud'),
                  onPressed: busy ? null : () => _set('cloud', null),
                  child: Text(s.useDefault('')),
                ),
              ] else if (_project)
                Flexible(
                  child: Text(
                    '${s.inheritsLabel} ${s.cloudChoice(defaultValue)}',
                    style: context.text.bodySmall?.copyWith(color: t.textSubtle),
                  ),
                ),
              if (busy) ...[
                const SizedBox(width: NasaqSpace.s2),
                const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)),
              ],
            ],
          ),
          if (_errors['cloud'] != null) NoticeLine(_errors['cloud']!, danger: true, key: const ValueKey('error-cloud')),
        ],
      ],
    );
  }

  Widget _capabilities(BuildContext context) {
    final s = context.s;
    final caps = session.capabilities;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (session.capabilitiesError != null) NoticeLine(session.capabilitiesError!, danger: true),
        if (caps == null && session.capabilitiesError == null)
          const Center(child: NasaqMark(size: 36, loading: true))
        else if (caps != null && caps.isEmpty)
          InlineCodeText(s.noCapabilities, key: const ValueKey('no-capabilities'), style: context.text.bodyMedium)
        else
          for (final c in caps ?? const <CapabilityInfo>[])
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
              child: _CapabilityCard(
                key: ValueKey('capability-${c.id}'),
                capability: c,
                layerPin: _layerValue('pin.${c.id}'),
                effectivePin: SettingItem.text(session.settings?['pin.${c.id}']?.effective),
                project: _project,
                connections: session.connections ?? const [],
                busy: _busy.contains('pin.${c.id}'),
                disabled: _disabled,
                error: _errors['pin.${c.id}'],
                onPin: (m) => _set('pin.${c.id}', m),
              ),
            ),
      ],
    );
  }

  Widget _connections(BuildContext context) {
    final s = context.s;
    final list = session.connections;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (session.connectionsError != null) NoticeLine(session.connectionsError!, danger: true),
        if (list == null && session.connectionsError == null)
          const Center(child: NasaqMark(size: 36, loading: true))
        else if (list != null && list.isEmpty)
          Text(s.noConnections, key: const ValueKey('no-connections'), style: context.text.bodyMedium)
        else
          for (final c in list ?? const <ConnectionInfo>[])
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
              child: ConnectionCard(key: ValueKey('connection-${c.id}'), info: c, session: session),
            ),
      ],
    );
  }

  Widget _models(BuildContext context) {
    final t = context.tokens;
    return Container(
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: Column(
        children: [
          for (final (i, a) in modelAbilities.indexed) ...[
            if (i > 0) Divider(height: 1, color: t.border),
            _modelRow(context, a),
          ],
        ],
      ),
    );
  }

  /// One ability: the model set for it in this layer, and the actions for it.
  Widget _modelRow(BuildContext context, String ability) {
    final s = context.s;
    final t = context.tokens;
    final key = 'model.$ability';
    final item = session.settings?[key];
    final defaultValue = SettingItem.text(item?.defaultValue);
    final own = _project && item?.projectValue != null;
    final layer = _layerValue(key);
    final busy = _busy.contains(key);
    final error = _errors[key];
    Widget value(String? v, Color color) => v == null
        ? Text(s.notSetValue, style: context.text.bodyMedium?.copyWith(color: t.textSubtle))
        : MonoText(v, color: color, weight: FontWeight.w500, maxLines: 1);
    // A Wrap, so a long model id moves under its label instead of overflowing.
    final shown = Wrap(
      spacing: NasaqSpace.s1,
      runSpacing: NasaqSpace.s1,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: _project && !own
          ? [
              Text(s.inheritsLabel, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
              value(defaultValue, t.textMuted),
            ]
          : [if (own) _Pill(s.scopeProject), value(layer, t.text)],
    );
    final actions = <Widget>[
      if (busy)
        const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))
      else ...[
        if (own)
          TextButton(
            key: ValueKey('use-default-$key'),
            onPressed: _disabled ? null : () => _set(key, null),
            child: Text(s.useDefault('')),
          ),
        if (!_project && layer != null)
          TextButton(key: ValueKey('clear-$key'), onPressed: () => _set(key, null), child: Text(s.clearModel)),
        BindingButton(
          key: ValueKey('change-$key'),
          session: session,
          current: layer,
          includeRoutes: false,
          resetLabel: null,
          enabled: !_disabled,
          onPick: (b) {
            if (b != null) _set(key, b);
          },
        ),
      ],
    ];
    final heading = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(s.abilityLabel(ability), style: context.text.titleSmall),
            MonoText(key, color: t.textSubtle, size: 12),
          ],
        ),
        const SizedBox(height: 2),
        Text(s.abilityLead(ability), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
      ],
    );
    return Padding(
      key: ValueKey('setting-$key'),
      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          LayoutBuilder(
            builder: (context, box) {
              if (box.maxWidth < 600) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    heading,
                    const SizedBox(height: NasaqSpace.s2),
                    Align(alignment: AlignmentDirectional.centerStart, child: shown),
                    const SizedBox(height: NasaqSpace.s2),
                    Wrap(
                      spacing: NasaqSpace.s2,
                      runSpacing: NasaqSpace.s2,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: actions,
                    ),
                  ],
                );
              }
              return Row(
                children: [
                  Expanded(child: heading),
                  const SizedBox(width: NasaqSpace.s4),
                  Flexible(
                    child: Align(alignment: AlignmentDirectional.centerEnd, child: shown),
                  ),
                  const SizedBox(width: NasaqSpace.s3),
                  ...actions,
                ],
              );
            },
          ),
          if (error != null) NoticeLine(error, danger: true, key: ValueKey('error-$key')),
        ],
      ),
    );
  }
}

/// One `cloud` choice, with what it means.
class _CloudOption extends StatelessWidget {
  const _CloudOption({required this.value, required this.selected, required this.inherited, required this.onTap});
  final String value;
  final bool selected;

  /// Selected only because the project inherits your default: drawn quieter.
  final bool inherited;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final accent = inherited ? t.textMuted : t.onPrimarySoft;
    final fill = selected && !inherited;
    return Material(
      key: ValueKey('cloud-$value'),
      color: fill ? t.primarySoft : t.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        side: BorderSide(color: selected ? accent : t.border),
      ),
      child: InkWell(
        customBorder: RoundedRectangleBorder(borderRadius: BorderRadius.circular(NasaqRadius.md)),
        onTap: onTap,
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
              SizedBox(width: 96, child: Text(s.cloudChoice(value), style: context.text.labelLarge)),
              Expanded(
                child: Text(s.cloudExplain(value), style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// A capability: what it does, what would run now (or why nothing can), and, opened, every method
/// with a pin.
class _CapabilityCard extends StatefulWidget {
  const _CapabilityCard({
    super.key,
    required this.capability,
    required this.layerPin,
    required this.effectivePin,
    required this.project,
    required this.connections,
    required this.busy,
    required this.disabled,
    required this.error,
    required this.onPin,
  });
  final CapabilityInfo capability;

  /// The pin set in the chosen layer, and the one in force.
  final String? layerPin, effectivePin;
  final bool project, busy, disabled;
  final List<ConnectionInfo> connections;
  final String? error;
  final ValueChanged<String?> onPin;

  @override
  State<_CapabilityCard> createState() => _CapabilityCardState();
}

class _CapabilityCardState extends State<_CapabilityCard> {
  bool _open = false;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = widget.capability;
    final picked = c.picked;
    final inheritedPin = widget.project && widget.layerPin == null ? widget.effectivePin : null;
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
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: NasaqSpace.s2,
                        runSpacing: NasaqSpace.s1,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          MonoText(c.id, weight: FontWeight.w500),
                          TagChip(
                            s.effectLabel(c.effect),
                            key: ValueKey('effect-${c.id}'),
                            bg: c.effect == 'read' ? t.infoSoft : t.warningSoft,
                            fg: c.effect == 'read' ? t.info : t.warning,
                          ),
                          if (widget.layerPin != null)
                            _Pill(s.pinnedTo(widget.layerPin!))
                          else if (inheritedPin != null)
                            Text(s.inheritsPin(inheritedPin), style: context.text.bodySmall),
                        ],
                      ),
                      if (c.summary.isNotEmpty)
                        Padding(
                          padding: const EdgeInsets.only(top: NasaqSpace.s1),
                          // The skills' text is English for now; it reads in its own direction.
                          child: Text(
                            c.summary,
                            textDirection: directionOf(c.summary, Directionality.of(context)),
                            style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                          ),
                        ),
                    ],
                  ),
                ),
                const SizedBox(width: NasaqSpace.s2),
                TextButton(
                  key: ValueKey('methods-${c.id}'),
                  onPressed: () => setState(() => _open = !_open),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(_open ? s.hideMethods : s.showMethods),
                      const SizedBox(width: NasaqSpace.s1),
                      AnimatedRotation(
                        turns: _open ? 0.5 : 0,
                        duration: NasaqMotion.d1,
                        child: const NasaqIcon('chevron-down', size: 14),
                      ),
                    ],
                  ),
                ),
              ],
            ),
            const SizedBox(height: NasaqSpace.s3),
            if (picked != null)
              Wrap(
                key: ValueKey('picked-${c.id}'),
                spacing: NasaqSpace.s2,
                runSpacing: NasaqSpace.s1,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(s.usesNowLabel, style: context.text.labelMedium?.copyWith(color: t.textSubtle)),
                  ..._steps(context, picked.steps, picked.runs),
                ],
              )
            else ...[
              Row(
                key: ValueKey('cant-run-${c.id}'),
                children: [
                  NasaqIcon('warning', size: 14, color: t.warning),
                  const SizedBox(width: NasaqSpace.s2),
                  Text(s.cantRunHere, style: context.text.labelLarge?.copyWith(color: t.warning)),
                ],
              ),
              for (final k in c.skipped) NoticeLine('${k.method}: ${k.reason}', danger: false),
            ],
            if (widget.error != null) NoticeLine(widget.error!, danger: true, key: ValueKey('pin-error-${c.id}')),
            if (_open) ...[
              const SizedBox(height: NasaqSpace.s3),
              Divider(height: 1, color: t.border),
              for (final m in c.methods) _method(context, m),
            ],
          ],
        ),
      ),
    );
  }

  /// The steps that run, each with where it runs, joined by arrows.
  List<Widget> _steps(BuildContext context, List<String> steps, List<String> runs) => [
    for (final (i, step) in steps.indexed) ...[
      if (i > 0) NasaqIcon('arrow-right', size: 14, color: context.tokens.textSubtle),
      MonoText(step),
      if (i < runs.length) RunChip(runs[i]),
    ],
  ];

  Widget _method(BuildContext context, CapabilityMethod m) {
    final s = context.s;
    final t = context.tokens;
    final c = widget.capability;
    final skipped = c.skippedReason(m.id);
    final pinnedHere = widget.layerPin == m.id;
    final connection = widget.connections.where((x) => x.id == m.connection).firstOrNull;
    final pin = widget.busy
        ? const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))
        : pinnedHere
        ? TextButton(
            key: ValueKey('unpin-${c.id}'),
            onPressed: widget.disabled ? null : () => widget.onPin(null),
            child: Text(s.unpinMethod),
          )
        : m.chainOnly
        ? null
        : OutlinedButton.icon(
            key: ValueKey('pin-${c.id}-${m.id}'),
            onPressed: widget.disabled ? null : () => widget.onPin(m.id),
            icon: const NasaqIcon('pin', size: 14),
            label: Text(s.pinMethod),
          );
    return Padding(
      key: ValueKey('method-${c.id}-${m.id}'),
      padding: const EdgeInsets.only(top: NasaqSpace.s3),
      child: Row(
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
                    MonoText(m.id, weight: FontWeight.w500),
                    Text(s.methodKind(m.kind), style: context.text.bodySmall),
                    RunChip(m.run),
                    if (m.chainOnly) TagChip(s.chainOnly, bg: t.raised, fg: t.textMuted),
                    if (c.picked?.method == m.id) NasaqIcon('check', size: 14, color: t.success),
                  ],
                ),
                if (m.needs != null)
                  _Detail(child: InlineCodeText(s.needsModel(m.needs!), style: context.text.bodySmall)),
                if (m.connection != null)
                  _Detail(
                    child: Wrap(
                      spacing: NasaqSpace.s2,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Text(s.usesConnection(connection?.name ?? m.connection!), style: context.text.bodySmall),
                        if (connection != null) ConnectionStatusMark(connected: connection.connected),
                      ],
                    ),
                  ),
                if (m.kind == 'chain' && m.steps.isNotEmpty)
                  _Detail(
                    child: Wrap(
                      spacing: NasaqSpace.s2,
                      runSpacing: NasaqSpace.s1,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Text(s.chainSteps, style: context.text.labelMedium?.copyWith(color: t.textSubtle)),
                        ..._steps(context, m.steps, [
                          for (final id in m.steps) c.methods.where((x) => x.id == id).firstOrNull?.run ?? '',
                        ]),
                      ],
                    ),
                  ),
                if (m.goodFor.isNotEmpty)
                  _Detail(
                    child: Text(
                      s.goodFor(m.goodFor.join(', ')),
                      style: context.text.bodySmall?.copyWith(color: t.textSubtle),
                    ),
                  ),
                if (skipped != null) NoticeLine(skipped, danger: false),
              ],
            ),
          ),
          if (pin != null) ...[const SizedBox(width: NasaqSpace.s3), pin],
        ],
      ),
    );
  }
}

/// A connection: its status, docs and form. Secret fields are never filled in from the engine
/// (it never sends them); plain fields start with the saved value or the default.
class ConnectionCard extends StatefulWidget {
  const ConnectionCard({super.key, required this.info, required this.session});
  final ConnectionInfo info;
  final WorkspaceSession session;

  @override
  State<ConnectionCard> createState() => _ConnectionCardState();
}

class _ConnectionCardState extends State<ConnectionCard> {
  final _fields = <String, TextEditingController>{};
  bool _busy = false;
  String? _error;

  static String _initial(ConnectionField f) => f.secret ? '' : f.value ?? f.defaultValue ?? '';

  @override
  void initState() {
    super.initState();
    for (final f in widget.info.fields) {
      _fields[f.name] = TextEditingController(text: _initial(f));
    }
  }

  @override
  void didUpdateWidget(ConnectionCard old) {
    super.didUpdateWidget(old);
    final before = {for (final f in old.info.fields) f.name: f};
    for (final f in widget.info.fields) {
      final c = _fields[f.name];
      if (c == null) {
        _fields[f.name] = TextEditingController(text: _initial(f));
      } else if (!f.secret && before[f.name]?.value != f.value) {
        // Saved elsewhere (or just now): show what the engine has.
        c.text = _initial(f);
      }
    }
    for (final name in [..._fields.keys]) {
      if (!widget.info.fields.any((f) => f.name == name)) _fields.remove(name)?.dispose();
    }
  }

  @override
  void dispose() {
    for (final c in _fields.values) {
      c.dispose();
    }
    super.dispose();
  }

  void _clearSecrets() {
    for (final f in widget.info.fields) {
      if (f.secret) _fields[f.name]?.clear();
    }
  }

  Future<void> _save() async {
    if (_busy) return;
    final values = <String, String>{
      for (final f in widget.info.fields)
        if ((_fields[f.name]?.text.trim() ?? '').isNotEmpty) f.name: _fields[f.name]!.text.trim(),
    };
    setState(() {
      _busy = true;
      _error = null;
    });
    final err = await widget.session.addConnection(widget.info.id, values);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
      if (err == null) _clearSecrets();
    });
    if (err == null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(context.s.connectionSaved(widget.info.name))));
    }
  }

  Future<void> _remove() async {
    final s = context.s;
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.removeConnectionTitle(widget.info.name)),
        content: SizedBox(width: 420, child: Text(s.removeConnectionBody)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(
            key: const ValueKey('confirm-remove-connection'),
            style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.removeConnectionConfirm),
          ),
        ],
      ),
    );
    if (yes != true || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    final err = await widget.session.removeConnection(widget.info.id);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
      if (err == null) _clearSecrets();
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final c = widget.info;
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
                      Text(c.name, style: context.text.titleSmall),
                      MonoText(c.id, color: t.textSubtle, size: 12),
                      TagChip(s.connectionKind(c.kind), bg: t.raised, fg: t.textMuted),
                    ],
                  ),
                ),
                const SizedBox(width: NasaqSpace.s3),
                ConnectionStatusMark(key: ValueKey('status-${c.id}'), connected: c.connected),
              ],
            ),
            if (c.docs.isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(top: NasaqSpace.s1),
                // The skills' text is English for now; it reads in its own direction.
                child: Directionality(
                  textDirection: directionOf(c.docs, Directionality.of(context)),
                  child: InlineCodeText(c.docs, style: context.text.bodySmall),
                ),
              ),
            for (final f in c.fields) ...[
              const SizedBox(height: NasaqSpace.s3),
              Text(f.label, style: context.text.labelMedium),
              const SizedBox(height: NasaqSpace.s1),
              Directionality(
                textDirection: TextDirection.ltr,
                child: TextField(
                  key: ValueKey('field-${c.id}-${f.name}'),
                  controller: _fields[f.name],
                  obscureText: f.secret,
                  obscuringCharacter: '•',
                  autocorrect: false,
                  enableSuggestions: !f.secret,
                  style: context.mono(),
                  decoration: InputDecoration(hintText: f.secret ? null : f.defaultValue),
                  onSubmitted: (_) => _save(),
                ),
              ),
              if (f.secret && f.set)
                Padding(
                  padding: const EdgeInsets.only(top: NasaqSpace.s1),
                  child: Text(s.secretSaved, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
                ),
            ],
            if (_error != null) NoticeLine(_error!, danger: true, key: ValueKey('connection-error-${c.id}')),
            if (c.kind == 'mcp' && c.connected) ...[
              const SizedBox(height: NasaqSpace.s3),
              ConnectionTester(id: c.id, session: widget.session),
            ],
            const SizedBox(height: NasaqSpace.s3),
            Wrap(
              alignment: WrapAlignment.end,
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (_busy) const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)),
                if (c.connected)
                  OutlinedButton.icon(
                    key: ValueKey('remove-${c.id}'),
                    onPressed: _busy ? null : _remove,
                    icon: NasaqIcon('trash', size: 14, color: t.danger),
                    label: Text(s.removeConnection),
                  ),
                FilledButton.icon(
                  key: ValueKey('connect-${c.id}'),
                  onPressed: _busy ? null : _save,
                  icon: NasaqIcon('link', size: 16, color: _busy ? t.textSubtle : context.colors.onPrimary),
                  label: Text(c.connected ? s.saveChanges : s.connect),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// A *Test* button for a connected MCP server (`test_connection`) and what the test found: the
/// server's name and version and its tools, or the error.
class ConnectionTester extends StatefulWidget {
  const ConnectionTester({super.key, required this.id, required this.session});
  final String id;
  final WorkspaceSession session;

  @override
  State<ConnectionTester> createState() => _ConnectionTesterState();
}

class _ConnectionTesterState extends State<ConnectionTester> {
  bool _busy = false;
  ConnectionTest? _result;
  String? _error;

  Future<void> _test() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    final (r, err) = await widget.session.testConnection(widget.id);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _result = r;
      _error = err;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = _result;
    return Column(
      key: ValueKey('tester-${widget.id}'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          runSpacing: NasaqSpace.s1,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            OutlinedButton.icon(
              key: ValueKey('test-${widget.id}'),
              onPressed: _busy ? null : _test,
              icon: const NasaqIcon('test', size: 14),
              label: Text(_busy ? s.testingConnection : s.testConnection),
            ),
            if (_busy) const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)),
          ],
        ),
        if (_error != null) NoticeLine(_error!, danger: true, key: ValueKey('test-error-${widget.id}')),
        if (r != null && _error == null)
          Container(
            key: ValueKey('test-result-${widget.id}'),
            margin: const EdgeInsets.only(top: NasaqSpace.s2),
            padding: const EdgeInsets.all(NasaqSpace.s3),
            decoration: BoxDecoration(color: t.sunken, borderRadius: BorderRadius.circular(NasaqRadius.md)),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: NasaqSpace.s2,
                  runSpacing: NasaqSpace.s1,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    NasaqIcon('success', size: 14, color: t.success),
                    if (r.serverName != null) Text(r.serverName!, style: context.text.labelLarge),
                    if (r.serverVersion != null) MonoText(r.serverVersion!, color: t.textMuted, size: 12),
                    if (r.kind == 'mcp') Text(s.toolCount(r.tools.length), style: context.text.bodySmall),
                  ],
                ),
                if (r.detail != null)
                  Padding(
                    padding: const EdgeInsets.only(top: NasaqSpace.s1),
                    child: Text(
                      r.detail!,
                      textDirection: directionOf(r.detail!, Directionality.of(context)),
                      style: context.text.bodySmall,
                    ),
                  ),
                for (final tool in r.tools)
                  Padding(
                    padding: const EdgeInsets.only(top: NasaqSpace.s1),
                    child: Wrap(
                      spacing: NasaqSpace.s2,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        MonoText(tool.name, weight: FontWeight.w500, size: 12),
                        if (tool.description.isNotEmpty)
                          Text(
                            tool.description,
                            textDirection: directionOf(tool.description, Directionality.of(context)),
                            style: context.text.bodySmall?.copyWith(color: t.textMuted),
                          ),
                      ],
                    ),
                  ),
                if (r.summaryUpdated)
                  Padding(
                    padding: const EdgeInsets.only(top: NasaqSpace.s2),
                    child: Text(s.toolsWrittenToSummary, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
                  ),
              ],
            ),
          ),
      ],
    );
  }
}

/// Connected or not, as a static mark: several connections can show at once, and only one live
/// dot belongs in a region (DESIGN-GUIDE §3).
class ConnectionStatusMark extends StatelessWidget {
  const ConnectionStatusMark({super.key, required this.connected});
  final bool connected;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (connected)
          NasaqIcon('success', size: 14, color: t.success)
        else
          Container(
            width: 10,
            height: 10,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              border: Border.all(color: t.textSubtle, width: 1.5),
            ),
          ),
        const SizedBox(width: NasaqSpace.s1),
        Text(
          connected ? s.connectedLabel : s.notConnectedLabel,
          style: context.text.labelMedium?.copyWith(color: connected ? t.success : t.textMuted),
        ),
      ],
    );
  }
}

/// Where a method runs: local, self-hosted or cloud.
class RunChip extends StatelessWidget {
  const RunChip(this.run, {super.key});
  final String run;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg) = switch (run) {
      'local' => (t.successSoft, t.success),
      'self' => (t.infoSoft, t.info),
      'cloud' => (t.warningSoft, t.warning),
      _ => (t.raised, t.textMuted),
    };
    if (run.isEmpty) return const SizedBox.shrink();
    return TagChip(context.s.runLabel(run), bg: bg, fg: fg);
  }
}

/// A small rounded label.
class TagChip extends StatelessWidget {
  const TagChip(this.label, {super.key, required this.bg, required this.fg});
  final String label;
  final Color bg, fg;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
    decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
    child: Text(label, style: context.text.labelSmall?.copyWith(color: fg)),
  );
}

/// Where a value is set (this project), or which method is pinned.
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

/// A line under a method's name.
class _Detail extends StatelessWidget {
  const _Detail({required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: NasaqSpace.s1),
    child: child,
  );
}

/// A line with an icon in a feedback colour: why a method can't run, or an error.
class NoticeLine extends StatelessWidget {
  const NoticeLine(this.text, {required this.danger, super.key});
  final String text;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final color = danger ? t.danger : t.warning;
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s1),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: NasaqIcon(danger ? 'error' : 'warning', size: 14, color: color),
          ),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            // Reasons come from the engine in English; they read in their own direction.
            child: Directionality(
              textDirection: directionOf(text, Directionality.of(context)),
              child: InlineCodeText(text, style: context.text.bodySmall?.copyWith(color: color)),
            ),
          ),
        ],
      ),
    );
  }
}

/// Why the settings can't change here, or what failed reading them.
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
