import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:pasteboard/pasteboard.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/draft.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';

/// What a paste can bring: files, an image, or text.
class ClipboardReader {
  const ClipboardReader();
  Future<List<String>> files() => Pasteboard.files();
  Future<Uint8List?> image() => Pasteboard.image;
  Future<String?> text() async => (await Clipboard.getData(Clipboard.kTextPlain))?.text;
}

/// Ctrl+V into a box that takes attachments: copied files attach to [draft]; otherwise text
/// pastes into [box] (a long text as a chip); otherwise an image attaches. Text wins over an image
/// because copying from a document offers both. Used by the chat composer and the request composer.
Future<void> pasteInto(Draft draft, TextEditingController box, ClipboardReader clip) async {
  try {
    final files = await clip.files();
    if (files.isNotEmpty) return draft.addPaths(files);
    final text = await clip.text();
    if (text != null && text.isNotEmpty) {
      if (Draft.isLong(text)) return draft.addPasted(text);
      return _insert(box, text);
    }
    final image = await clip.image();
    if (image != null && image.isNotEmpty) await draft.addImage(image);
  } on Object catch (e) {
    debugPrint('Paste failed: $e');
  }
}

void _insert(TextEditingController box, String text) {
  final v = box.value;
  final sel = v.selection.isValid ? v.selection : TextSelection.collapsed(offset: v.text.length);
  box.value = TextEditingValue(
    text: v.text.replaceRange(sel.start, sel.end, text),
    selection: TextSelection.collapsed(offset: sel.start + text.length),
  );
}

/// *Attach files*: the system's file dialog, then the picked files go into [draft].
Future<void> pickInto(Draft draft) async {
  final files = await openFiles();
  draft.addPaths([for (final f in files) f.path]);
}

/// Wraps a text field so Ctrl+V runs [pasteInto] instead of the plain text paste.
class AttachmentPaste extends StatelessWidget {
  const AttachmentPaste({
    super.key,
    required this.draft,
    required this.box,
    required this.clipboard,
    required this.child,
  });
  final Draft draft;
  final TextEditingController box;
  final ClipboardReader clipboard;
  final Widget child;

  @override
  Widget build(BuildContext context) => Actions(
    actions: {
      PasteTextIntent: CallbackAction<PasteTextIntent>(
        onInvoke: (_) {
          pasteInto(draft, box, clipboard);
          return null;
        },
      ),
    },
    child: child,
  );
}

/// The chips of a draft's attachments, each with its ×.
class DraftChips extends StatelessWidget {
  const DraftChips({super.key, required this.draft});
  final Draft draft;

  @override
  Widget build(BuildContext context) => Wrap(
    spacing: NasaqSpace.s2,
    runSpacing: NasaqSpace.s2,
    children: [for (final p in draft.parts) AttachmentChip(part: p, onRemove: () => draft.remove(p))],
  );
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
