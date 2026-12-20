import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';

/// Multi-line input: Enter sends, Shift+Enter adds a line. Stop while busy; the token counter.
class Composer extends StatefulWidget {
  const Composer({super.key, required this.session, required this.focusNode});
  final WorkspaceSession session;
  final FocusNode focusNode;

  @override
  State<Composer> createState() => _ComposerState();
}

class _ComposerState extends State<Composer> {
  final _c = TextEditingController();

  @override
  void initState() {
    super.initState();
    widget.focusNode.onKeyEvent = _onKey;
    _c.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    widget.focusNode.onKeyEvent = null;
    _c.dispose();
    super.dispose();
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (e is! KeyDownEvent) return KeyEventResult.ignored;
    final enter = e.logicalKey == LogicalKeyboardKey.enter || e.logicalKey == LogicalKeyboardKey.numpadEnter;
    if (!enter || HardwareKeyboard.instance.isShiftPressed || HardwareKeyboard.instance.isAltPressed) {
      return KeyEventResult.ignored;
    }
    if (_c.value.composing.isValid) return KeyEventResult.ignored;
    _send();
    return KeyEventResult.handled;
  }

  void _send() {
    final text = _c.text;
    if (text.trim().isEmpty) return;
    widget.session.sendText(text);
    _c.clear();
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final session = widget.session;
    final canSend = _c.text.trim().isNotEmpty;
    return Padding(
      padding: const EdgeInsets.fromLTRB(NasaqSpace.s6, 0, NasaqSpace.s6, NasaqSpace.s4),
      child: Container(
        padding: const EdgeInsets.all(NasaqSpace.s3),
        decoration: BoxDecoration(
          color: t.raised,
          borderRadius: BorderRadius.circular(NasaqRadius.lg),
          border: Border.all(color: widget.focusNode.hasFocus ? t.focus : t.borderStrong),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (session.queued.isNotEmpty)
              Padding(
                padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s2, bottom: NasaqSpace.s2),
                child: Text(s.queuedCount(session.queued.length), style: context.text.bodySmall),
              ),
            Focus(
              onFocusChange: (_) => setState(() {}),
              child: TextField(
                controller: _c,
                focusNode: widget.focusNode,
                autofocus: true,
                minLines: 1,
                maxLines: 10,
                keyboardType: TextInputType.multiline,
                textInputAction: TextInputAction.newline,
                decoration: InputDecoration(
                  hintText: s.composerHint,
                  filled: false,
                  border: InputBorder.none,
                  enabledBorder: InputBorder.none,
                  focusedBorder: InputBorder.none,
                  contentPadding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: NasaqSpace.s2),
                ),
              ),
            ),
            const SizedBox(height: NasaqSpace.s2),
            Row(
              children: [
                const SizedBox(width: NasaqSpace.s2),
                Expanded(
                  child: Text(s.composerKeys, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
                ),
                Tooltip(
                  message: s.tokensTooltip,
                  child: Directionality(
                    textDirection: TextDirection.ltr,
                    child: Text(
                      '↑ ${compactCount(session.inputTokens)}  ↓ ${compactCount(session.outputTokens)}',
                      style: context.mono(color: t.textMuted, size: 12),
                    ),
                  ),
                ),
                const SizedBox(width: NasaqSpace.s3),
                if (session.busy) ...[
                  OutlinedButton.icon(
                    onPressed: session.stop,
                    icon: NasaqIcon('stop', size: 16, color: t.danger),
                    label: Text('${s.stop}  Ctrl+S'),
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                ],
                FilledButton.icon(
                  onPressed: canSend ? _send : null,
                  icon: NasaqIcon('send', size: 16, color: canSend ? context.colors.onPrimary : t.textSubtle),
                  label: Text(session.busy ? s.queueRequest : s.startRequest),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
