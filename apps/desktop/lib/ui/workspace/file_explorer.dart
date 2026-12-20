import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/file_tree.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';

/// How long a second click on the same row counts as a double click (which keeps the tab open).
const doubleClickTime = Duration(milliseconds: 400);

/// The project's files, like an editor's explorer: folders first, opened on demand with
/// `list_dir`; `.gitignore`d entries dimmed, secret files with a lock. A click opens a file in a
/// preview tab, a double click keeps it open.
class FileExplorer extends StatefulWidget {
  const FileExplorer({super.key, required this.tree, required this.onOpen, this.selected, this.onContextMenu});
  final FileTree tree;

  /// Opens a file; `pin` for a double click.
  final void Function(String path, {bool pin}) onOpen;

  /// The file showing in the editor, highlighted here.
  final String? selected;

  /// A right click on an entry, at a global position.
  final void Function(DirEntry entry, Offset at)? onContextMenu;

  @override
  State<FileExplorer> createState() => _FileExplorerState();
}

class _FileExplorerState extends State<FileExplorer> {
  String? _lastPath;
  DateTime _lastTap = DateTime(0);

  void _tap(DirEntry e) {
    final now = DateTime.now();
    final twice = _lastPath == e.path && now.difference(_lastTap) < doubleClickTime;
    _lastPath = e.path;
    _lastTap = now;
    if (e.isDir) {
      if (!twice) widget.tree.toggle(e.path);
      return;
    }
    widget.onOpen(e.path, pin: twice);
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    return ListenableBuilder(
      listenable: widget.tree,
      builder: (context, _) {
        final tree = widget.tree;
        final rows = tree.rows;
        if (!tree.children.containsKey('')) {
          if (tree.errors[''] != null) return _hint(context, tree.errors['']!, t.danger);
          return const Center(child: NasaqMark(size: 28, loading: true));
        }
        if (rows.isEmpty) return _hint(context, s.folderEmpty, t.textSubtle);
        return ListView.builder(
          padding: const EdgeInsets.only(bottom: NasaqSpace.s4),
          itemCount: rows.length + (tree.truncated.contains('') ? 1 : 0),
          itemExtent: 28,
          itemBuilder: (context, i) {
            if (i >= rows.length) return _note(context, 0, s.folderTruncated);
            final r = rows[i];
            return _Row(
              entry: r.entry,
              depth: r.depth,
              open: tree.expanded.contains(r.entry.path),
              loading: tree.loading.contains(r.entry.path),
              error: tree.errors[r.entry.path],
              selected: r.entry.path == widget.selected,
              onTap: () => _tap(r.entry),
              onSecondary: widget.onContextMenu == null ? null : (at) => widget.onContextMenu!(r.entry, at),
            );
          },
        );
      },
    );
  }

  Widget _hint(BuildContext context, String text, Color color) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s2),
    child: Text(text, style: context.text.bodySmall?.copyWith(color: color)),
  );

  Widget _note(BuildContext context, int depth, String text) => Padding(
    padding: EdgeInsetsDirectional.only(start: NasaqSpace.s4 + depth * 14.0),
    child: Align(
      alignment: AlignmentDirectional.centerStart,
      child: Text(text, style: context.text.bodySmall?.copyWith(color: context.tokens.textSubtle)),
    ),
  );
}

class _Row extends StatefulWidget {
  const _Row({
    required this.entry,
    required this.depth,
    required this.open,
    required this.loading,
    required this.selected,
    required this.onTap,
    this.error,
    this.onSecondary,
  });
  final DirEntry entry;
  final int depth;
  final bool open, loading, selected;
  final String? error;
  final VoidCallback onTap;
  final ValueChanged<Offset>? onSecondary;

  @override
  State<_Row> createState() => _RowState();
}

class _RowState extends State<_Row> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final e = widget.entry;
    final dim = e.ignored;
    final color = widget.selected ? t.text : (dim ? t.textSubtle : t.textMuted);
    final icon = e.isDir ? 'folder' : (e.secret ? 'lock' : (e.link ? 'link' : 'file'));
    final tip = [
      if (e.secret) s.secretHint,
      if (e.ignored) s.ignoredHint,
      if (widget.error != null) widget.error!,
    ].join('\n');
    Widget row = MouseRegion(
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: widget.onTap,
        onSecondaryTapUp: widget.onSecondary == null ? null : (d) => widget.onSecondary!(d.globalPosition),
        child: Container(
          key: ValueKey('tree-${e.path}'),
          margin: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2),
          padding: EdgeInsetsDirectional.only(start: NasaqSpace.s1 + widget.depth * 14.0, end: NasaqSpace.s2),
          decoration: BoxDecoration(
            color: widget.selected ? t.primarySoft : (_hover ? t.raised : null),
            borderRadius: BorderRadius.circular(NasaqRadius.xs),
          ),
          child: Row(
            children: [
              SizedBox(
                width: 16,
                child: e.isDir
                    ? (widget.loading
                          ? Padding(
                              padding: const EdgeInsets.all(3),
                              child: CircularProgressIndicator(strokeWidth: 1.5, color: t.textMuted),
                            )
                          : NasaqIcon(widget.open ? 'chevron-down' : 'chevron-right', size: 14, color: t.textMuted))
                    : null,
              ),
              const SizedBox(width: 2),
              NasaqIcon(
                icon,
                size: 15,
                color: e.secret ? t.warning : (e.isDir ? (dim ? t.textSubtle : t.onPrimarySoft) : color),
              ),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(
                child: Text(
                  e.name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  textDirection: TextDirection.ltr,
                  textAlign: Directionality.of(context) == TextDirection.rtl ? TextAlign.right : TextAlign.left,
                  style: context.text.bodySmall?.copyWith(
                    color: widget.error != null ? t.danger : color,
                    fontStyle: dim ? FontStyle.italic : null,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
    if (tip.isNotEmpty) row = Tooltip(message: tip, waitDuration: const Duration(milliseconds: 600), child: row);
    return row;
  }
}
