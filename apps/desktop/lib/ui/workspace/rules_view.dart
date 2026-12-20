import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';

/// Whether a missing rule file is listed: the main instructions file and the permission rules (the
/// engine has starters for them). Other instruction files show only when they exist.
bool offersCreate(RuleFile f) => f.kind == 'policy' || (f.kind == 'instructions' && f.name == 'NASAQ.md');

/// The default file a project's [f] is customised from, if any.
RuleFile? defaultFor(RuleFile f, List<RuleFile> rules) => rules
    .where((r) => r.scope == scopeDefault && r.kind == f.kind && (f.kind == 'policy' || r.name == f.name))
    .firstOrNull;

/// What NASAQ follows, in two layers (`list_rules`): your defaults for every project (NASAQ.md and
/// policy.toml beside config.json) and this project's own files. A project file that doesn't exist
/// inherits the default; it can be customised from a copy of the default or started from scratch,
/// and removed again to go back to the defaults. Files are read and written only through the engine
/// (`read_rule`, `write_rule`, `delete_rule`), which checks permission rules before it saves them.
class RulesView extends StatefulWidget {
  const RulesView({super.key, required this.session});
  final WorkspaceSession session;

  @override
  State<RulesView> createState() => _RulesViewState();
}

class _RulesViewState extends State<RulesView> {
  RuleFile? _open;
  final _c = TextEditingController();
  String _saved = '';
  String? _problem;
  bool _saving = false;
  bool _readOnly = false;

  @override
  void initState() {
    super.initState();
    _c.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  bool get _dirty => _open != null && _open!.exists && _c.text != _saved;

  static bool _same(RuleFile? a, RuleFile b) => a != null && a.scope == b.scope && a.name == b.name;

  Future<void> _select(RuleFile f, {bool confirm = true}) async {
    if (confirm && _dirty && !await _confirmDiscard()) return;
    if (!f.exists) {
      setState(() {
        _open = f;
        _saved = _c.text = '';
        _problem = null;
      });
      return;
    }
    final (rule, error) = await widget.session.readRule(f.name, scope: f.scope);
    if (!mounted) return;
    setState(() {
      _open = f;
      _saved = rule?.text ?? '';
      _c.text = _saved;
      _readOnly = rule?.readOnly ?? f.kind == 'project';
      _problem = error;
    });
  }

  /// Creates [f] from the engine's starter, or with [fromDefault] from a copy of your default.
  Future<void> _create(RuleFile f, {bool fromDefault = false}) async {
    setState(() => _problem = null);
    final problem = await widget.session.writeRule(f.name, scope: f.scope, create: true, fromDefault: fromDefault);
    if (!mounted) return;
    if (problem != null) {
      setState(() => _problem = problem);
      return;
    }
    await _select(f.created(), confirm: false);
  }

  Future<void> _useDefaults(RuleFile f) async {
    final s = context.s;
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.useDefaultsTitle(f.name)),
        content: SizedBox(width: 440, child: Text(s.useDefaultsBody(f.path))),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: context.tokens.danger, foregroundColor: context.tokens.bg),
            onPressed: () => Navigator.pop(context, true),
            child: Text(s.deleteAndInherit),
          ),
        ],
      ),
    );
    if (yes != true || !mounted) return;
    final problem = await widget.session.deleteRule(f.name, scope: f.scope);
    if (!mounted) return;
    setState(() {
      _problem = problem;
      if (problem == null) {
        _open = RuleFile(scope: f.scope, kind: f.kind, name: f.name, path: f.path, exists: false, starter: f.starter);
        _saved = _c.text = '';
      }
    });
  }

  Future<void> _save() async {
    final f = _open;
    if (f == null || _readOnly) return;
    final text = _c.text;
    setState(() {
      _saving = true;
      _problem = null;
    });
    final problem = await widget.session.writeRule(f.name, scope: f.scope, text: text);
    if (!mounted) return;
    setState(() {
      _saving = false;
      _problem = problem;
      if (problem == null) _saved = text;
    });
    if (problem == null) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(context.s.saved)));
  }

  Future<bool> _confirmDiscard() async {
    final s = context.s;
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.unsaved),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: Text(s.discardChanges)),
        ],
      ),
    );
    return yes ?? false;
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return ListenableBuilder(
      listenable: widget.session,
      builder: (context, _) {
        final rules = widget.session.rules;
        // The list's newest state for the open file (it may have been created or removed).
        final open = _open;
        if (open != null && rules != null) {
          final now = rules.where((r) => _same(open, r)).firstOrNull;
          if (now != null && now.exists != open.exists && !_saving) _open = now;
        }
        Widget group(String scope, String title, String lead) {
          final items = (rules ?? const <RuleFile>[]).where((r) => r.scope == scope).where((f) {
            if (f.kind == 'project') return f.exists;
            return f.exists || offersCreate(f);
          });
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(title, style: context.text.titleSmall),
              const SizedBox(height: NasaqSpace.s1),
              Text(lead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
              const SizedBox(height: NasaqSpace.s2),
              for (final f in items)
                _RuleTile(
                  key: ValueKey('rule-${f.scope}-${f.name}'),
                  file: f,
                  selected: _same(_open, f),
                  onTap: () => _select(f),
                ),
            ],
          );
        }

        return LayoutBuilder(
          builder: (context, box) => Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SizedBox(
                width: box.maxWidth < 760 ? 260 : 340,
                child: ListView(
                  padding: const EdgeInsets.all(NasaqSpace.s6),
                  children: [
                    Text(s.rules, style: context.text.displaySmall),
                    const SizedBox(height: NasaqSpace.s1),
                    Text(s.rulesLead, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
                    const SizedBox(height: NasaqSpace.s6),
                    if (rules == null)
                      const Center(child: NasaqMark(size: 36, loading: true))
                    else ...[
                      group(scopeDefault, s.scopeDefaults, s.rulesDefaultsLead),
                      const SizedBox(height: NasaqSpace.s6),
                      group(scopeProjectLayer, s.scopeProject, s.rulesProjectLayerLead),
                    ],
                  ],
                ),
              ),
              VerticalDivider(width: 1, color: t.border),
              Expanded(child: _editor(context, rules ?? const [])),
            ],
          ),
        );
      },
    );
  }

  Widget _problemLine(BuildContext context) {
    final t = context.tokens;
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          NasaqIcon('error', size: 16, color: t.danger),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: SelectableText(_problem!, style: context.mono(color: t.danger, size: 12)),
          ),
        ],
      ),
    );
  }

  Widget _header(BuildContext context, RuleFile f, List<Widget> actions) {
    final s = context.s;
    final t = context.tokens;
    final title = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Flexible(child: MonoText(f.name, weight: FontWeight.w500, maxLines: 1)),
            const SizedBox(width: NasaqSpace.s2),
            _ScopePill(f.scope == scopeDefault ? s.scopeDefaults : s.scopeProject),
          ],
        ),
        MonoText(f.path, color: t.textSubtle, size: 11, maxLines: 1),
      ],
    );
    if (actions.isEmpty) return title;
    return LayoutBuilder(
      builder: (context, box) {
        // When the editor is narrow the actions go under the name.
        if (box.maxWidth < 620) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              title,
              const SizedBox(height: NasaqSpace.s3),
              Wrap(
                spacing: NasaqSpace.s2,
                runSpacing: NasaqSpace.s2,
                crossAxisAlignment: WrapCrossAlignment.center,
                alignment: WrapAlignment.end,
                children: actions,
              ),
            ],
          );
        }
        return Row(
          children: [
            Expanded(child: title),
            Wrap(spacing: NasaqSpace.s2, crossAxisAlignment: WrapCrossAlignment.center, children: actions),
          ],
        );
      },
    );
  }

  /// A file that doesn't exist yet: what that means and how to start it.
  Widget _missing(BuildContext context, RuleFile f, List<RuleFile> rules) {
    final s = context.s;
    final t = context.tokens;
    final project = f.scope == scopeProjectLayer;
    final base = project ? defaultFor(f, rules) : null;
    final canCopy = base?.exists ?? false;
    return Padding(
      padding: const EdgeInsets.all(NasaqSpace.s6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _header(context, f, const []),
          const SizedBox(height: NasaqSpace.s6),
          Container(
            padding: const EdgeInsets.all(NasaqSpace.s5),
            decoration: BoxDecoration(
              color: t.surface,
              borderRadius: BorderRadius.circular(NasaqRadius.lg),
              border: Border.all(color: t.border),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    NasaqIcon(project ? 'branch' : 'file', size: 18, color: t.onPrimarySoft),
                    const SizedBox(width: NasaqSpace.s2),
                    Text(project ? s.inheritsDefaults : s.notCreated, style: context.text.titleSmall),
                  ],
                ),
                const SizedBox(height: NasaqSpace.s2),
                Text(
                  project
                      ? (f.kind == 'policy' ? s.inheritsPolicyLead : s.inheritsInstructionsLead)
                      : (f.kind == 'policy' ? s.defaultPolicyMissing : s.defaultInstructionsMissing),
                  style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                ),
                const SizedBox(height: NasaqSpace.s4),
                Wrap(
                  spacing: NasaqSpace.s3,
                  runSpacing: NasaqSpace.s2,
                  children: [
                    if (project) ...[
                      Tooltip(
                        message: canCopy ? '' : s.noDefaultYet(base?.name ?? f.name),
                        child: FilledButton.icon(
                          key: const ValueKey('customise-from-defaults'),
                          onPressed: canCopy ? () => _create(f, fromDefault: true) : null,
                          icon: NasaqIcon('copy', size: 16, color: canCopy ? context.colors.onPrimary : t.textSubtle),
                          label: Text(s.customiseFromDefaults),
                        ),
                      ),
                      OutlinedButton(
                        key: const ValueKey('start-from-scratch'),
                        onPressed: () => _create(f),
                        child: Text(s.startFromScratch),
                      ),
                    ] else
                      FilledButton.icon(
                        key: const ValueKey('create-default'),
                        onPressed: () => _create(f),
                        icon: NasaqIcon('plus', size: 16, color: context.colors.onPrimary),
                        label: Text(s.createFromStarter),
                      ),
                  ],
                ),
                if (project && !canCopy)
                  Padding(
                    padding: const EdgeInsets.only(top: NasaqSpace.s2),
                    child: Text(
                      s.noDefaultYet(base?.name ?? f.name),
                      style: context.text.bodySmall?.copyWith(color: t.textSubtle),
                    ),
                  ),
              ],
            ),
          ),
          if (_problem != null) _problemLine(context),
        ],
      ),
    );
  }

  Widget _editor(BuildContext context, List<RuleFile> rules) {
    final s = context.s;
    final t = context.tokens;
    final f = _open;
    if (f == null) {
      return Center(
        child: Text(s.selectRule, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
      );
    }
    if (!f.exists) return _missing(context, f, rules);
    final canInherit = f.scope == scopeProjectLayer && f.kind != 'project' && offersCreate(f);
    return Padding(
      padding: const EdgeInsets.all(NasaqSpace.s6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _header(context, f, [
            if (_readOnly)
              Text(s.readOnlyFile, style: context.text.bodySmall?.copyWith(color: t.textMuted))
            else ...[
              if (_dirty) ...[
                Text(s.unsaved, style: context.text.bodySmall?.copyWith(color: t.warning)),
                TextButton(onPressed: () => _c.text = _saved, child: Text(s.discardChanges)),
              ],
              if (canInherit)
                OutlinedButton(
                  key: const ValueKey('use-defaults-instead'),
                  onPressed: _saving ? null : () => _useDefaults(f),
                  child: Text(s.useDefaultsInstead),
                ),
              FilledButton(onPressed: _dirty && !_saving ? _save : null, child: Text(s.saveFile)),
            ],
          ]),
          if (f.kind == 'policy' && f.inherit == false)
            Padding(
              padding: const EdgeInsets.only(top: NasaqSpace.s2),
              child: Text(s.ignoresDefaultsLead, style: context.text.bodySmall?.copyWith(color: t.warning)),
            ),
          if (_problem != null) _problemLine(context),
          const SizedBox(height: NasaqSpace.s4),
          Expanded(
            child: Container(
              decoration: BoxDecoration(
                color: t.raised,
                borderRadius: BorderRadius.circular(NasaqRadius.md),
                border: Border.all(color: t.border),
              ),
              child: Directionality(
                textDirection: TextDirection.ltr,
                child: TextField(
                  key: const ValueKey('rule-editor'),
                  controller: _c,
                  readOnly: _readOnly,
                  expands: true,
                  maxLines: null,
                  textAlignVertical: TextAlignVertical.top,
                  style: context.mono(color: t.text, size: 13),
                  decoration: const InputDecoration(
                    filled: false,
                    border: InputBorder.none,
                    enabledBorder: InputBorder.none,
                    focusedBorder: InputBorder.none,
                    contentPadding: EdgeInsets.all(NasaqSpace.s4),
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

class _ScopePill extends StatelessWidget {
  const _ScopePill(this.text);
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

class _RuleTile extends StatelessWidget {
  const _RuleTile({super.key, required this.file, required this.selected, required this.onTap});
  final RuleFile file;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final project = file.scope == scopeProjectLayer;
    final (status, color) = !file.exists
        ? (project ? s.inheritsDefaults : s.notCreated, project ? t.textMuted : t.textSubtle)
        : file.truncated
        ? (s.tooLong, t.warning)
        : (file.kind == 'policy' && file.inherit == false)
        ? (s.ignoresDefaults, t.warning)
        : (project && offersCreate(file) ? s.customised : s.inUse, t.success);
    return Padding(
      padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
      child: Material(
        color: selected ? t.primarySoft : t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.sm),
        child: InkWell(
          borderRadius: BorderRadius.circular(NasaqRadius.sm),
          onTap: onTap,
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(NasaqRadius.sm),
              border: Border.all(color: selected ? t.focus : t.border),
            ),
            child: Row(
              children: [
                NasaqIcon(file.kind == 'policy' ? 'shield' : 'file', size: 16, color: t.textMuted),
                const SizedBox(width: NasaqSpace.s2),
                Expanded(child: MonoText(file.name, size: 12, maxLines: 1)),
                const SizedBox(width: NasaqSpace.s2),
                Flexible(
                  child: Tooltip(
                    message: file.truncated ? s.tooLongDetail : '',
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Container(
                          width: 6,
                          height: 6,
                          decoration: BoxDecoration(color: color, shape: BoxShape.circle),
                        ),
                        const SizedBox(width: NasaqSpace.s1),
                        Flexible(
                          child: Text(
                            status,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: context.text.bodySmall?.copyWith(color: color),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
