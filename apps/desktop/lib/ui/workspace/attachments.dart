import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:pasteboard/pasteboard.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/attach_paths.dart';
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

/// Ctrl+V into a box that takes attachments: copied files attach to [draft]; text that is
/// nothing but paths of existing files (see [filePathsIn], relative ones from [base]) attaches
/// those files; other text pastes into [box] (a long text as a chip); otherwise an image
/// attaches. Text wins over an image because copying from a document offers both. Used by the
/// chat composer and the request composer.
Future<void> pasteInto(Draft draft, TextEditingController box, ClipboardReader clip, {String? base}) async {
  try {
    final files = await clip.files();
    if (files.isNotEmpty) return draft.addPaths(files);
    final text = await clip.text();
    if (text != null && text.isNotEmpty) {
      final paths = base == null ? null : filePathsIn(text, base: base, home: homeDir());
      if (paths != null) return draft.addPaths(paths);
      if (Draft.isLong(text)) return draft.addPasted(text);
      return _insert(box, text);
    }
    final image = await clip.image();
    if (image != null && image.isNotEmpty) await draft.addImage(image);
  } on Object catch (e) {
    debugPrint('Paste failed: $e');
  }
}

/// When everything typed in [box] is paths of existing files, attaches them to [draft], empties
/// the box and returns true; otherwise leaves both alone. Enter (chat) and *Start intake* call
/// it first, so a typed path becomes a chip instead of being sent as text.
bool attachTypedPaths(Draft draft, TextEditingController box, String base) {
  final paths = filePathsIn(box.text, base: base, home: homeDir());
  if (paths == null) return false;
  draft.addPaths(paths);
  box.clear();
  return true;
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

/// *Attach a file by path*: a dialog to type or paste a path; Enter attaches it to [draft], or
/// says why it can't (no such file, a folder, over 200 MB). Relative paths are from [base].
Future<void> attachByPath(BuildContext context, Draft draft, String base) => showDialog<void>(
  context: context,
  builder: (_) => AttachPathDialog(draft: draft, base: base),
);

/// The dialog behind [attachByPath].
class AttachPathDialog extends StatefulWidget {
  const AttachPathDialog({super.key, required this.draft, required this.base, this.stat = statPath});
  final Draft draft;
  final String base;

  /// Reads a path from disk; tests replace it.
  final PathStat Function(String path) stat;

  @override
  State<AttachPathDialog> createState() => _AttachPathDialogState();
}

class _AttachPathDialogState extends State<AttachPathDialog> {
  final _c = TextEditingController();
  String? _error;

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  void _attach() {
    final s = context.s;
    final path = normalizePath(_c.text, base: widget.base, home: homeDir());
    if (path == null) return setState(() => _error = s.pathEmpty);
    final problem = attachProblem(path, stat: widget.stat);
    if (problem != null) {
      return setState(
        () => _error = switch (problem) {
          PathProblem.missing => s.pathMissing,
          PathProblem.folder => s.pathFolder,
          PathProblem.tooLarge => s.pathTooLarge(fileSize(widget.stat(path).size)),
        },
      );
    }
    widget.draft.addPaths([path]);
    Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return AlertDialog(
      title: Text(s.attachByPath),
      content: SizedBox(
        width: 520,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(s.attachPathLead, style: context.text.bodySmall?.copyWith(color: t.textMuted)),
            const SizedBox(height: NasaqSpace.s3),
            Directionality(
              textDirection: TextDirection.ltr,
              child: TextField(
                key: const ValueKey('attach-path'),
                controller: _c,
                autofocus: true,
                style: context.mono(color: t.text, size: 13),
                decoration: InputDecoration(hintText: s.attachPathHint),
                onChanged: (_) {
                  if (_error != null) setState(() => _error = null);
                },
                onSubmitted: (_) => _attach(),
              ),
            ),
            if (_error != null) ...[
              const SizedBox(height: NasaqSpace.s2),
              Row(
                key: const ValueKey('attach-path-error'),
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  NasaqIcon('error', size: 14, color: t.danger),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(
                    child: Text(_error!, style: context.text.bodySmall?.copyWith(color: t.danger)),
                  ),
                ],
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(s.cancel)),
        FilledButton(key: const ValueKey('attach-path-go'), onPressed: _attach, child: Text(s.attachFile)),
      ],
    );
  }
}

/// Wraps a text field so Ctrl+V runs [pasteInto] instead of the plain text paste. Text that
/// arrives in [box] some other way in one go (the context menu's *Paste*, a middle-click on
/// Linux, dragged text) attaches too when it is nothing but paths of existing files.
class AttachmentPaste extends StatefulWidget {
  const AttachmentPaste({
    super.key,
    required this.draft,
    required this.box,
    required this.clipboard,
    required this.child,
    this.base,
  });
  final Draft draft;
  final TextEditingController box;
  final ClipboardReader clipboard;
  final Widget child;

  /// The open project, for relative paths; null attaches no typed or pasted paths.
  final String? base;

  @override
  State<AttachmentPaste> createState() => _AttachmentPasteState();
}

class _AttachmentPasteState extends State<AttachmentPaste> {
  late TextEditingValue _before = widget.box.value;

  @override
  void initState() {
    super.initState();
    widget.box.addListener(_changed);
  }

  @override
  void didUpdateWidget(AttachmentPaste old) {
    super.didUpdateWidget(old);
    if (old.box != widget.box) {
      old.box.removeListener(_changed);
      widget.box.addListener(_changed);
      _before = widget.box.value;
    }
  }

  @override
  void dispose() {
    widget.box.removeListener(_changed);
    super.dispose();
  }

  /// Text inserted in one go that names only existing files becomes chips.
  void _changed() {
    final before = _before;
    final now = widget.box.value;
    _before = now;
    final base = widget.base;
    if (base == null || now.composing.isValid || now.text.length - before.text.length < 2) return;
    final a = before.text, b = now.text;
    var start = 0;
    while (start < a.length && a[start] == b[start]) {
      start++;
    }
    var end = 0;
    while (end < a.length - start && a[a.length - 1 - end] == b[b.length - 1 - end]) {
      end++;
    }
    final inserted = b.substring(start, b.length - end);
    if (inserted.length < 2) return;
    final paths = filePathsIn(inserted, base: base, home: homeDir());
    if (paths == null) return;
    final restored = TextEditingValue(
      text: b.replaceRange(start, b.length - end, ''),
      selection: TextSelection.collapsed(offset: start),
    );
    _before = restored;
    widget.box.value = restored;
    widget.draft.addPaths(paths);
  }

  @override
  Widget build(BuildContext context) => Actions(
    actions: {
      PasteTextIntent: CallbackAction<PasteTextIntent>(
        onInvoke: (_) {
          pasteInto(widget.draft, widget.box, widget.clipboard, base: widget.base);
          return null;
        },
      ),
    },
    child: widget.child,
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
