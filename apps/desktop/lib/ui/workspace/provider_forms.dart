import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/markdown.dart';
import '../widgets/nasaq_icon.dart';

/// Sends `add_provider` with a key (and the provider, when given); completes with the engine's
/// error, or null when it accepted the key.
typedef ProviderAdder = Future<String?> Function(String key, {String? provider});

/// A masked API key field and "Connect provider". Calls [onAdded] when the engine accepts the key.
class AddProviderForm extends StatefulWidget {
  const AddProviderForm({super.key, required this.add, this.onAdded, this.primary = true});

  /// Usually [WorkspaceSession.addProvider]; the home screen sends it to its own engine.
  final ProviderAdder add;
  final VoidCallback? onAdded;

  /// Whether the button is this region's primary action.
  final bool primary;

  @override
  State<AddProviderForm> createState() => _AddProviderFormState();
}

class _AddProviderFormState extends State<AddProviderForm> {
  final _key = TextEditingController();
  final _provider = TextEditingController();
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _key.dispose();
    _provider.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    if (_key.text.trim().isEmpty || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    final p = _provider.text.trim();
    final err = await widget.add(_key.text, provider: p.isEmpty ? null : p);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = err;
    });
    if (err == null) {
      _key.clear();
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(context.s.providerAdded)));
      widget.onAdded?.call();
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final button = widget.primary
        ? FilledButton.icon(
            onPressed: _busy ? null : _submit,
            icon: NasaqIcon('key', size: 16, color: _busy ? context.tokens.textSubtle : context.colors.onPrimary),
            label: Text(s.connectProvider),
          )
        : OutlinedButton.icon(
            onPressed: _busy ? null : _submit,
            icon: const NasaqIcon('key', size: 16),
            label: Text(s.connectProvider),
          );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(s.apiKey, style: context.text.labelMedium),
        const SizedBox(height: NasaqSpace.s2),
        Directionality(
          textDirection: TextDirection.ltr,
          child: TextField(
            controller: _key,
            obscureText: true,
            obscuringCharacter: '•',
            autocorrect: false,
            enableSuggestions: false,
            style: context.mono(),
            decoration: InputDecoration(hintText: 'sk-…', errorText: _error, errorMaxLines: 3),
            onSubmitted: (_) => _submit(),
          ),
        ),
        const SizedBox(height: NasaqSpace.s2),
        // Side by side when there's room; stacked in a narrow side panel.
        LayoutBuilder(
          builder: (context, box) {
            final field = Directionality(
              textDirection: TextDirection.ltr,
              child: TextField(
                controller: _provider,
                autocorrect: false,
                style: context.mono(),
                decoration: InputDecoration(hintText: s.providerIdHint),
                onSubmitted: (_) => _submit(),
              ),
            );
            if (box.maxWidth < 440) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  field,
                  const SizedBox(height: NasaqSpace.s2),
                  button,
                ],
              );
            }
            return Row(
              children: [
                SizedBox(width: 220, child: field),
                const Spacer(),
                button,
              ],
            );
          },
        ),
        const SizedBox(height: NasaqSpace.s2),
        InlineCodeText(s.apiKeyHint, style: context.text.bodySmall),
      ],
    );
  }
}

/// The provider's models with a filter; picking one sends `set_model`.
class ModelPicker extends StatefulWidget {
  const ModelPicker({super.key, required this.session, this.onPicked});
  final WorkspaceSession session;
  final VoidCallback? onPicked;

  @override
  State<ModelPicker> createState() => _ModelPickerState();
}

class _ModelPickerState extends State<ModelPicker> {
  final _filter = TextEditingController();
  bool _loading = false;

  @override
  void initState() {
    super.initState();
    _filter.addListener(() => setState(() {}));
    if (widget.session.models.isEmpty) _load();
  }

  @override
  void dispose() {
    _filter.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    setState(() => _loading = true);
    await widget.session.refreshModels(provider: widget.session.provider);
    if (mounted) setState(() => _loading = false);
  }

  Future<void> _pick(String m) async {
    final err = await widget.session.setModel(m, provider: widget.session.modelsProvider ?? widget.session.provider);
    if (err == null) widget.onPicked?.call();
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final session = widget.session;
    final q = _filter.text.trim().toLowerCase();
    final models = session.models.where((m) => m.toLowerCase().contains(q)).toList();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: TextField(
                controller: _filter,
                decoration: InputDecoration(
                  hintText: s.filterModels,
                  prefixIcon: Padding(
                    padding: const EdgeInsets.all(12),
                    child: NasaqIcon('search', size: 16, color: t.textSubtle),
                  ),
                  prefixIconConstraints: const BoxConstraints(minWidth: 40),
                ),
              ),
            ),
            const SizedBox(width: NasaqSpace.s2),
            OutlinedButton(onPressed: _loading ? null : _load, child: Text(s.loadModels)),
          ],
        ),
        const SizedBox(height: NasaqSpace.s2),
        Container(
          constraints: const BoxConstraints(maxHeight: 280),
          decoration: BoxDecoration(
            color: t.surface,
            borderRadius: BorderRadius.circular(NasaqRadius.md),
            border: Border.all(color: t.border),
          ),
          child: ListView(
            shrinkWrap: true,
            padding: const EdgeInsets.all(NasaqSpace.s1),
            children: [
              for (final m in models)
                Material(
                  color: m == session.model ? t.primarySoft : Colors.transparent,
                  borderRadius: BorderRadius.circular(NasaqRadius.xs),
                  child: InkWell(
                    borderRadius: BorderRadius.circular(NasaqRadius.xs),
                    onTap: () => _pick(m),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s3, vertical: NasaqSpace.s2),
                      child: Row(
                        children: [
                          Expanded(
                            child: MonoText(m, color: m == session.model ? t.onPrimarySoft : t.text, maxLines: 1),
                          ),
                          if (m == session.model) NasaqIcon('check', size: 16, color: t.onPrimarySoft),
                        ],
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ),
      ],
    );
  }
}
