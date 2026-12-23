import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/draft.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';
import 'attachments.dart';

export 'attachments.dart' show AttachmentChip, ClipboardReader;

/// Multi-line input: Enter sends, Shift+Enter adds a line. Attachments above the text (dropped,
/// pasted or picked files, files named by path, pasted images, long pasted text); Stop while
/// busy; the token counter.
class Composer extends StatefulWidget {
  const Composer({super.key, required this.session, required this.draft, required this.focusNode, this.clipboard});
  final WorkspaceSession session;
  final Draft draft;
  final FocusNode focusNode;

  /// Reads the clipboard; tests replace it.
  final ClipboardReader? clipboard;

  @override
  State<Composer> createState() => _ComposerState();
}

class _ComposerState extends State<Composer> {
  final _c = TextEditingController();
  ClipboardReader get _clip => widget.clipboard ?? const ClipboardReader();

  @override
  void initState() {
    super.initState();
    widget.focusNode.onKeyEvent = _onKey;
    _c.addListener(_changed);
    widget.draft.addListener(_changed);
  }

  @override
  void dispose() {
    widget.focusNode.onKeyEvent = null;
    widget.draft.removeListener(_changed);
    _c.dispose();
    super.dispose();
  }

  void _changed() => setState(() {});

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (e is! KeyDownEvent) return KeyEventResult.ignored;
    if (e.logicalKey == LogicalKeyboardKey.backspace && _c.text.isEmpty && widget.draft.parts.isNotEmpty) {
      widget.draft.remove(widget.draft.parts.last);
      return KeyEventResult.handled;
    }
    final enter = e.logicalKey == LogicalKeyboardKey.enter || e.logicalKey == LogicalKeyboardKey.numpadEnter;
    if (!enter || HardwareKeyboard.instance.isShiftPressed || HardwareKeyboard.instance.isAltPressed) {
      return KeyEventResult.ignored;
    }
    if (_c.value.composing.isValid) return KeyEventResult.ignored;
    _send();
    return KeyEventResult.handled;
  }

  Future<void> _pick() async {
    await pickInto(widget.draft);
    widget.focusNode.requestFocus();
  }

  Future<void> _byPath() async {
    await attachByPath(context, widget.draft, widget.session.projectPath);
    widget.focusNode.requestFocus();
  }

  bool get _canSend => _c.text.trim().isNotEmpty || !widget.draft.isEmpty;

  void _send() {
    if (!_canSend) return;
    final d = widget.draft;
    // A typed path of a file attaches it; the message is written next.
    if (attachTypedPaths(d, _c, widget.session.projectPath)) return;
    widget.session.sendText(d.compose(_c.text), paths: d.paths, blobs: d.blobs);
    _c.clear();
    d.clear();
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final session = widget.session;
    final canSend = _canSend;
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
            if (!widget.draft.isEmpty)
              Padding(
                padding: const EdgeInsets.fromLTRB(NasaqSpace.s1, 0, NasaqSpace.s1, NasaqSpace.s2),
                child: DraftChips(draft: widget.draft),
              ),
            Focus(
              onFocusChange: (_) => setState(() {}),
              child: AttachmentPaste(
                draft: widget.draft,
                box: _c,
                clipboard: _clip,
                base: session.projectPath,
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
            ),
            const SizedBox(height: NasaqSpace.s2),
            LayoutBuilder(
              builder: (context, box) {
                // In a narrow sidebar the key hints and the token count move into tooltips.
                final narrow = box.maxWidth < 460;
                final tokens = '↑ ${compactCount(session.inputTokens)}  ↓ ${compactCount(session.outputTokens)}';
                final send = FilledButton.icon(
                  onPressed: canSend ? _send : null,
                  icon: NasaqIcon('send', size: 16, color: canSend ? context.colors.onPrimary : t.textSubtle),
                  label: Text(
                    session.busy ? s.queueRequest : s.startRequest,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                );
                final stop = session.busy
                    ? (narrow
                          ? IconButton(
                              tooltip: '${s.stop}  Ctrl+S',
                              onPressed: session.stop,
                              icon: NasaqIcon('stop', size: 18, color: t.danger),
                            )
                          : OutlinedButton.icon(
                              onPressed: session.stop,
                              icon: NasaqIcon('stop', size: 16, color: t.danger),
                              label: Text('${s.stop}  Ctrl+S'),
                            ))
                    : null;
                final attach = IconButton(
                  tooltip: narrow ? '${s.attachFiles}\n${s.attachmentsKeys}' : s.attachFiles,
                  onPressed: _pick,
                  icon: NasaqIcon('link', size: 18, color: t.textMuted),
                );
                final byPath = IconButton(
                  key: const ValueKey('attach-by-path'),
                  tooltip: s.attachByPath,
                  onPressed: _byPath,
                  icon: NasaqIcon('file', size: 18, color: t.textMuted),
                );
                if (narrow) {
                  return Row(
                    children: [
                      attach,
                      byPath,
                      ?stop,
                      Expanded(
                        child: Tooltip(
                          message: '${s.tokensTooltip}: $tokens',
                          child: Align(alignment: AlignmentDirectional.centerEnd, child: send),
                        ),
                      ),
                    ],
                  );
                }
                return Row(
                  children: [
                    attach,
                    byPath,
                    const SizedBox(width: NasaqSpace.s1),
                    Expanded(
                      child: Text(
                        s.attachmentsKeys,
                        overflow: TextOverflow.ellipsis,
                        style: context.text.bodySmall?.copyWith(color: t.textSubtle),
                      ),
                    ),
                    Tooltip(
                      message: s.tokensTooltip,
                      child: Directionality(
                        textDirection: TextDirection.ltr,
                        child: Text(tokens, style: context.mono(color: t.textMuted, size: 12)),
                      ),
                    ),
                    const SizedBox(width: NasaqSpace.s3),
                    if (stop != null) ...[stop, const SizedBox(width: NasaqSpace.s2)],
                    send,
                  ],
                );
              },
            ),
          ],
        ),
      ),
    );
  }
}
