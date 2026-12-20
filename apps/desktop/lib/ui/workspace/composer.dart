import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:pasteboard/pasteboard.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/draft.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';

/// Multi-line input: Enter sends, Shift+Enter adds a line. Attachments above the text (dropped,
/// pasted or picked files, pasted images, long pasted text); Stop while busy; the token counter.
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

/// What a paste can bring: files, an image, or text.
class ClipboardReader {
  const ClipboardReader();
  Future<List<String>> files() => Pasteboard.files();
  Future<Uint8List?> image() => Pasteboard.image;
  Future<String?> text() async => (await Clipboard.getData(Clipboard.kTextPlain))?.text;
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

  /// Ctrl+V: copied files attach; otherwise text pastes (a long text as a chip); otherwise an
  /// image attaches. Text wins over an image because copying from a document offers both.
  Future<void> _paste() async {
    try {
      final files = await _clip.files();
      if (files.isNotEmpty) return widget.draft.addPaths(files);
      final text = await _clip.text();
      if (text != null && text.isNotEmpty) {
        if (Draft.isLong(text)) return widget.draft.addPasted(text);
        return _insert(text);
      }
      final image = await _clip.image();
      if (image != null && image.isNotEmpty) await widget.draft.addImage(image);
    } on Object catch (e) {
      debugPrint('Paste failed: $e');
    }
  }

  void _insert(String text) {
    final v = _c.value;
    final sel = v.selection.isValid ? v.selection : TextSelection.collapsed(offset: v.text.length);
    _c.value = TextEditingValue(
      text: v.text.replaceRange(sel.start, sel.end, text),
      selection: TextSelection.collapsed(offset: sel.start + text.length),
    );
  }

  Future<void> _pick() async {
    final files = await openFiles();
    widget.draft.addPaths([for (final f in files) f.path]);
    widget.focusNode.requestFocus();
  }

  bool get _canSend => _c.text.trim().isNotEmpty || !widget.draft.isEmpty;

  void _send() {
    if (!_canSend) return;
    final d = widget.draft;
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
                child: Wrap(
                  spacing: NasaqSpace.s2,
                  runSpacing: NasaqSpace.s2,
                  children: [
                    for (final p in widget.draft.parts) AttachmentChip(part: p, onRemove: () => widget.draft.remove(p)),
                  ],
                ),
              ),
            Focus(
              onFocusChange: (_) => setState(() {}),
              child: Actions(
                actions: {
                  PasteTextIntent: CallbackAction<PasteTextIntent>(
                    onInvoke: (_) {
                      _paste();
                      return null;
                    },
                  ),
                },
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
                if (narrow) {
                  return Row(
                    children: [
                      attach,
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

/// One attachment: icon, name and size (or "Pasted text +464 lines"), and a remove button.
class AttachmentChip extends StatelessWidget {
  const AttachmentChip({super.key, required this.part, this.onRemove});
  final DraftPart part;
  final VoidCallback? onRemove;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final (icon, title, detail, tip) = switch (part) {
      FilePart(:final name, :final path, :final bytes) => ('file', name, bytes == null ? '' : fileSize(bytes), path),
      BlobPart(:final name, :final data) => ('eye', name, fileSize(data.length), name),
      PastedText(:final text, :final lines) => (
        'copy',
        s.pastedText,
        s.moreLines(lines),
        text.length > 600 ? '${text.substring(0, 600)}…' : text,
      ),
    };
    return Tooltip(
      message: tip,
      waitDuration: const Duration(milliseconds: 500),
      child: Container(
        constraints: const BoxConstraints(maxWidth: 280),
        padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, NasaqSpace.s1, NasaqSpace.s1, NasaqSpace.s1),
        decoration: BoxDecoration(
          color: t.surface,
          borderRadius: BorderRadius.circular(NasaqRadius.sm),
          border: Border.all(color: t.border),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            NasaqIcon(icon, size: 16, color: t.textMuted),
            const SizedBox(width: NasaqSpace.s2),
            Flexible(
              child: Text(
                title,
                overflow: TextOverflow.ellipsis,
                style: context.text.labelMedium?.copyWith(color: t.text),
              ),
            ),
            if (detail.isNotEmpty) ...[
              const SizedBox(width: NasaqSpace.s2),
              Text(detail, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            ],
            if (onRemove != null)
              SizedBox(
                width: 28,
                height: 28,
                child: IconButton(
                  padding: EdgeInsets.zero,
                  tooltip: s.removeAttachment,
                  onPressed: onRemove,
                  icon: NasaqIcon('close', size: 14, color: t.textMuted),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
