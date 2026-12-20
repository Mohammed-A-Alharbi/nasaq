import 'dart:io';

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';

/// The project's rules (`list_rules`): the instruction files the agent reads (NASAQ.md first),
/// the permission rules and the project file. Instructions and permission rules can be created
/// and edited here; permission rules are checked by the engine before they're saved.
class RulesView extends StatefulWidget {
  const RulesView({super.key, required this.session});
  final WorkspaceSession session;

  @override
  State<RulesView> createState() => _RulesViewState();
}

/// Starting content for a rule file created here.
const ruleTemplates = {
  'NASAQ.md': '''# Rules for NASAQ in this project

NASAQ reads this file at the start of every request in this folder. Keep it short and specific.

## What this project is
-

## How to work here
- Build:
- Test:
- Style:

## Never
-
''',
  '.nasaq/policy.toml': '''# Permission rules for this project. Built-in rules always apply first: secret files and
# destructive commands are denied, and read-only commands are allowed.

[defaults]
mode = "ask"   # plan, ask, auto or bypass

# Run without asking.
# [[allow]]
# tool = "shell.run"
# match = ["npm test*", "npm run build*"]

# Always ask first, even in auto mode.
# [[ask]]
# tool = "shell.run"
# match = ["git push*"]

# Never allowed.
# [[deny]]
# tool = "fs.write"
# match = ["*.lock"]
''',
};

class _RulesViewState extends State<RulesView> {
  RuleFile? _open;
  final _c = TextEditingController();
  String _saved = '';
  String? _problem;
  bool _saving = false;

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

  bool get _dirty => _open != null && _c.text != _saved;
  bool get _readOnly => _open?.kind == 'project';

  Future<void> _select(RuleFile f) async {
    if (_dirty && !await _confirmDiscard()) return;
    var text = '';
    try {
      text = await File(f.path).readAsString();
    } on FileSystemException {
      text = '';
    }
    setState(() {
      _open = f;
      _saved = text;
      _c.text = text;
      _problem = null;
    });
  }

  Future<void> _create(RuleFile f) async {
    if (_dirty && !await _confirmDiscard()) return;
    final ok = await _write(f.path, ruleTemplates[f.name] ?? '');
    if (!ok) return;
    widget.session.refreshRules();
    await _select(RuleFile(kind: f.kind, name: f.name, path: f.path, exists: true));
  }

  Future<void> _save() async {
    final f = _open;
    if (f == null || _readOnly) return;
    setState(() {
      _saving = true;
      _problem = null;
    });
    if (f.kind == 'policy') {
      final problem = await widget.session.checkPolicy(_c.text);
      if (problem != null) {
        setState(() {
          _saving = false;
          _problem = problem;
        });
        return;
      }
    }
    final ok = await _write(f.path, _c.text);
    setState(() {
      _saving = false;
      if (ok) _saved = _c.text;
    });
    if (ok) {
      widget.session.refreshRules();
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(context.s.saved)));
    }
  }

  /// Writes atomically: a temporary file next to it, then a rename.
  Future<bool> _write(String path, String text) async {
    try {
      final file = File(path);
      await file.parent.create(recursive: true);
      final tmp = File('$path.nasaq-tmp');
      await tmp.writeAsString(text, flush: true);
      await tmp.rename(path);
      return true;
    } on FileSystemException catch (e) {
      setState(() => _problem = '${e.message}: ${e.path ?? path}');
      return false;
    }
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
    final rules = widget.session.rules;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SizedBox(
          width: 340,
          child: ListView(
            padding: const EdgeInsets.all(NasaqSpace.s6),
            children: [
              Text(s.rules, style: context.text.displaySmall),
              const SizedBox(height: NasaqSpace.s1),
              Text(s.rulesLead, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
              const SizedBox(height: NasaqSpace.s6),
              if (rules == null)
                const Center(child: NasaqMark(size: 36, loading: true))
              else
                for (final (kind, title, lead) in [
                  ('instructions', s.rulesInstructions, s.rulesInstructionsLead),
                  ('policy', s.rulesPolicy, s.rulesPolicyLead),
                  ('project', s.rulesProject, s.rulesProjectLead),
                ]) ...[
                  Text(title, style: context.text.titleSmall),
                  const SizedBox(height: NasaqSpace.s1),
                  Text(lead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                  const SizedBox(height: NasaqSpace.s2),
                  for (final f in rules.where((r) => r.kind == kind))
                    if (f.exists || ruleTemplates.containsKey(f.name))
                      _RuleTile(
                        file: f,
                        selected: _open?.path == f.path,
                        onOpen: f.exists ? () => _select(f) : null,
                        onCreate: f.exists ? null : () => _create(f),
                      ),
                  const SizedBox(height: NasaqSpace.s5),
                ],
            ],
          ),
        ),
        VerticalDivider(width: 1, color: t.border),
        Expanded(child: _editor(context)),
      ],
    );
  }

  Widget _editor(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final f = _open;
    if (f == null) {
      return Center(
        child: Text(s.selectRule, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
      );
    }
    return Padding(
      padding: const EdgeInsets.all(NasaqSpace.s6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    MonoText(f.name, weight: FontWeight.w500),
                    MonoText(f.path, color: t.textSubtle, size: 11),
                  ],
                ),
              ),
              if (_readOnly)
                Text(s.readOnlyFile, style: context.text.bodySmall?.copyWith(color: t.textMuted))
              else ...[
                if (_dirty) ...[
                  Text(s.unsaved, style: context.text.bodySmall?.copyWith(color: t.warning)),
                  const SizedBox(width: NasaqSpace.s3),
                  TextButton(onPressed: () => _c.text = _saved, child: Text(s.discardChanges)),
                  const SizedBox(width: NasaqSpace.s2),
                ],
                FilledButton(onPressed: _dirty && !_saving ? _save : null, child: Text(s.saveFile)),
              ],
            ],
          ),
          if (_problem != null)
            Padding(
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
            ),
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

class _RuleTile extends StatelessWidget {
  const _RuleTile({required this.file, required this.selected, this.onOpen, this.onCreate});
  final RuleFile file;
  final bool selected;
  final VoidCallback? onOpen, onCreate;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final (status, color) = !file.exists
        ? (s.notCreated, t.textSubtle)
        : file.truncated
        ? (s.tooLong, t.warning)
        : (s.inUse, t.success);
    return Padding(
      padding: const EdgeInsets.only(bottom: NasaqSpace.s2),
      child: Material(
        color: selected ? t.primarySoft : t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.sm),
        child: InkWell(
          borderRadius: BorderRadius.circular(NasaqRadius.sm),
          onTap: onOpen ?? onCreate,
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
                Expanded(child: MonoText(file.name, size: 12)),
                const SizedBox(width: NasaqSpace.s2),
                if (onCreate != null)
                  TextButton.icon(
                    style: TextButton.styleFrom(
                      visualDensity: VisualDensity.compact,
                      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2),
                      minimumSize: Size.zero,
                    ),
                    onPressed: onCreate,
                    icon: NasaqIcon('plus', size: 14, color: t.text),
                    label: Text(s.createFile),
                  )
                else
                  Tooltip(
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
                        Text(status, style: context.text.bodySmall?.copyWith(color: color)),
                      ],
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
