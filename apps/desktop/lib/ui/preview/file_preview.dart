import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../l10n/strings.dart';
import '../../state/editor_tabs.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'code_view.dart';
import 'csv_view.dart';
import 'highlight.dart';
import 'json_view.dart';
import 'markdown_view.dart';
import 'media_view.dart';

/// [href] from a Markdown file at [from], as a project path; null for web links and anchors.
String? resolveLink(String from, String href) {
  final h = href.trim();
  if (h.isEmpty || h.startsWith('#') || RegExp(r'^[a-zA-Z][a-zA-Z0-9+.-]*:').hasMatch(h)) return null;
  final clean = h.split('#').first.split('?').first;
  if (clean.isEmpty) return null;
  final parts = clean.startsWith('/') ? <String>[] : (from.split('/')..removeLast());
  for (final p in clean.split('/')) {
    if (p.isEmpty || p == '.') continue;
    if (p == '..') {
      if (parts.isEmpty) return null;
      parts.removeLast();
    } else {
      parts.add(Uri.decodeComponent(p));
    }
  }
  return parts.isEmpty ? null : parts.join('/');
}

/// "12 KB", "3.4 MB".
String formatBytes(int n) {
  if (n < 1024) return '$n B';
  if (n < 1024 * 1024) return '${(n / 1024).toStringAsFixed(n < 10 * 1024 ? 1 : 0)} KB';
  return '${(n / (1024 * 1024)).toStringAsFixed(1)} MB';
}

/// How a text file of [language] can be shown, first the default.
List<TextMode> textModes(String language, String text) => switch (language) {
  'markdown' => const [TextMode.rendered, TextMode.source],
  'json' => tryParseJson(text) == null ? const [] : const [TextMode.rendered, TextMode.tree, TextMode.source],
  'csv' || 'tsv' => const [TextMode.rendered, TextMode.source],
  _ => const [],
};

/// One file tab's preview, by the `kind` the engine sent: highlighted code, rendered Markdown,
/// JSON as formatted text or a tree, CSV as a table, images, PDF pages, or why it can't be shown.
class FilePreview extends StatelessWidget {
  const FilePreview({
    super.key,
    required this.tab,
    required this.tabs,
    required this.onOpenPath,
    required this.onOpenFile,
    this.pdfViewer,
  });
  final FileTab tab;
  final EditorTabs tabs;

  /// Opens [path] in the system's app, or shows it in the file manager with `reveal`.
  final void Function(String path, {bool reveal}) onOpenPath;

  /// Opens a project file in a tab (a Markdown link).
  final ValueChanged<String> onOpenFile;
  final PdfViewerBuilder? pdfViewer;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final f = tab.file;
    if (f == null) {
      if (tab.error != null) {
        return _Message(
          icon: 'error',
          tone: t.danger,
          title: s.fileUnreadable,
          body: tab.error!,
          action: OutlinedButton(onPressed: () => tabs.load(tab), child: Text(s.readAgain)),
        );
      }
      return const Center(child: NasaqMark(size: 40, loading: true));
    }
    return switch (f.kind) {
      FileKind.text => _text(context, f),
      FileKind.image => _image(context, f),
      FileKind.pdf => _pdf(context, f),
      FileKind.secret => _Message(icon: 'lock', tone: t.warning, title: s.secretFile, body: s.secretFileLead),
      FileKind.tooLarge => _Message(
        icon: 'file',
        tone: t.textMuted,
        title: s.fileTooLarge(formatBytes(f.size)),
        body: s.fileTooLargeLead,
        action: _openButton(context, f.path),
      ),
      FileKind.binary => _Message(
        icon: 'file',
        tone: t.textMuted,
        title: s.binaryFile,
        body: s.binaryFileLead(formatBytes(f.size)),
        action: _openButton(context, f.path),
      ),
    };
  }

  Widget _openButton(BuildContext context, String path) => FilledButton.icon(
    onPressed: () => onOpenPath(path),
    icon: NasaqIcon('arrow-up-right', size: 16, color: context.colors.onPrimary),
    label: Text(context.s.openInSystemApp),
  );

  Widget _text(BuildContext context, FileMessage f) {
    final s = context.s;
    final text = f.text ?? '';
    final language = languageFromName(f.name, f.language);
    final modes = textModes(language, text);
    final mode = modes.contains(tab.mode) ? tab.mode! : (modes.isEmpty ? TextMode.source : modes.first);
    final invalidJson = language == 'json' && modes.isEmpty && text.trim().isNotEmpty;
    final Widget body = switch ((language, mode)) {
      ('markdown', TextMode.rendered) => _markdown(context, f.path, text),
      ('json', TextMode.rendered) => CodeView(code: prettyJson(tryParseJson(text)!.value), language: 'json'),
      ('json', TextMode.tree) => JsonTree(value: tryParseJson(text)!.value),
      ('csv' || 'tsv', TextMode.rendered) => CsvTable(rows: parseCsv(text, separator: language == 'tsv' ? '\t' : ',')),
      _ => CodeView(code: text, language: language),
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Bar(
          path: f.path,
          detail: '${s.lines(f.lines)} · ${formatBytes(f.size)}',
          modes: [for (final m in modes) (m, _modeLabel(s, language, m))],
          mode: mode,
          onMode: (m) => tabs.setMode(tab, m),
        ),
        if (f.truncated) _truncatedNote(context, f, text),
        if (invalidJson) _Note(text: s.invalidJson, tone: context.tokens.warning),
        Expanded(child: body),
      ],
    );
  }

  String _modeLabel(S s, String language, TextMode m) => switch (m) {
    TextMode.rendered => language == 'json' ? s.formatted : (language == 'markdown' ? s.preview : s.table),
    TextMode.source => language == 'json' ? s.raw : s.source,
    TextMode.tree => s.tree,
  };

  Widget _truncatedNote(BuildContext context, FileMessage f, String text) {
    final s = context.s;
    final more = EditorTabs.canLoadMore(tab);
    return _Note(
      text: s.truncatedNote(formatBytes(text.length), formatBytes(f.size)),
      tone: context.tokens.warning,
      action: more
          ? TextButton(onPressed: tab.loading ? null : () => tabs.loadMore(tab), child: Text(s.loadMore))
          : TextButton(onPressed: () => onOpenPath(f.path), child: Text(s.openInSystemApp)),
    );
  }

  Widget _markdown(BuildContext context, String path, String text) => LayoutBuilder(
    builder: (context, box) => SingleChildScrollView(
      padding: EdgeInsets.symmetric(
        horizontal: box.maxWidth > 920 ? (box.maxWidth - 860) / 2 : NasaqSpace.s8,
        vertical: NasaqSpace.s8,
      ),
      child: MarkdownView(
        source: text,
        onLink: (href) => _openLink(path, href),
        image: (src, alt) {
          final p = resolveLink(path, src);
          return p == null ? null : _ProjectImage(path: p, alt: alt, read: tabs.read);
        },
      ),
    ),
  );

  void _openLink(String from, String href) {
    final p = resolveLink(from, href);
    if (p != null) return onOpenFile(p);
    final uri = Uri.tryParse(href.trim());
    if (uri != null && (uri.scheme == 'http' || uri.scheme == 'https' || uri.scheme == 'mailto')) {
      launchUrl(uri);
    }
  }

  Widget _image(BuildContext context, FileMessage f) {
    final s = context.s;
    final svg = f.mediaType == 'image/svg+xml';
    final modes = svg && f.text != null ? const [TextMode.rendered, TextMode.source] : const <TextMode>[];
    final mode = modes.contains(tab.mode) ? tab.mode! : TextMode.rendered;
    final bytes = Uint8List.fromList(f.bytes);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Bar(
          path: f.path,
          detail: '${f.mediaType ?? ''} · ${formatBytes(f.size)}',
          modes: [for (final m in modes) (m, m == TextMode.rendered ? s.image : s.source)],
          mode: mode,
          onMode: (m) => tabs.setMode(tab, m),
        ),
        Expanded(
          child: mode == TextMode.source
              ? CodeView(code: f.text!, language: 'xml')
              : ImagePreview(
                  key: ValueKey('image-${f.path}'),
                  bytes: bytes,
                  svg: svg,
                  onSvgFailed: (context) => CodeView(code: f.text ?? '', language: 'xml'),
                ),
        ),
      ],
    );
  }

  Widget _pdf(BuildContext context, FileMessage f) {
    final bytes = Uint8List.fromList(f.bytes);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Bar(path: f.path, detail: 'PDF · ${formatBytes(f.size)}'),
        Expanded(
          child:
              pdfViewer?.call(context, bytes, f.name) ??
              PdfPreview(key: ValueKey('pdf-${f.path}'), bytes: bytes, name: f.path),
        ),
      ],
    );
  }
}

/// The bar above a preview: the path in Mono, size, and the ways to show the file.
class _Bar extends StatelessWidget {
  const _Bar({required this.path, required this.detail, this.modes = const [], this.mode, this.onMode});
  final String path, detail;
  final List<(TextMode, String)> modes;
  final TextMode? mode;
  final ValueChanged<TextMode>? onMode;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      height: 40,
      padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s4, end: NasaqSpace.s2),
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: t.border)),
      ),
      child: Row(
        children: [
          Flexible(child: MonoText(path.split('/').join('  ›  '), color: t.textMuted, size: 12, maxLines: 1)),
          const SizedBox(width: NasaqSpace.s3),
          Text(detail, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
          const Spacer(),
          if (modes.length > 1)
            SegmentedButton<TextMode>(
              showSelectedIcon: false,
              style: const ButtonStyle(visualDensity: VisualDensity(horizontal: -2, vertical: -3)),
              segments: [for (final (m, label) in modes) ButtonSegment(value: m, label: Text(label))],
              selected: {mode ?? modes.first.$1},
              onSelectionChanged: (v) => onMode?.call(v.first),
            ),
        ],
      ),
    );
  }
}

/// A one-line note above a preview, with an optional action.
class _Note extends StatelessWidget {
  const _Note({required this.text, required this.tone, this.action});
  final String text;
  final Color tone;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s4, end: NasaqSpace.s2, top: 2, bottom: 2),
      color: tone == t.warning ? t.warningSoft : t.surface,
      child: Row(
        children: [
          NasaqIcon('info', size: 16, color: tone),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: Text(text, style: context.text.bodySmall?.copyWith(color: t.text)),
          ),
          ?action,
        ],
      ),
    );
  }
}

/// Why a file isn't previewed, and what to do instead.
class _Message extends StatelessWidget {
  const _Message({required this.icon, required this.tone, required this.title, required this.body, this.action});
  final String icon, title, body;
  final Color tone;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 440),
        child: Padding(
          padding: const EdgeInsets.all(NasaqSpace.s6),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 56,
                height: 56,
                decoration: BoxDecoration(color: t.surface, borderRadius: BorderRadius.circular(NasaqRadius.lg)),
                child: Center(child: NasaqIcon(icon, size: 26, color: tone)),
              ),
              const SizedBox(height: NasaqSpace.s4),
              Text(title, textAlign: TextAlign.center, style: context.text.titleMedium),
              const SizedBox(height: NasaqSpace.s2),
              Text(
                body,
                textAlign: TextAlign.center,
                style: context.text.bodyMedium?.copyWith(color: t.textMuted),
              ),
              if (action != null) ...[const SizedBox(height: NasaqSpace.s5), action!],
            ],
          ),
        ),
      ),
    );
  }
}

/// An image a Markdown file links to inside the project, read through the engine.
class _ProjectImage extends StatefulWidget {
  const _ProjectImage({required this.path, required this.alt, required this.read});
  final String path, alt;
  final FileReader read;

  @override
  State<_ProjectImage> createState() => _ProjectImageState();
}

class _ProjectImageState extends State<_ProjectImage> {
  late final Future<(FileMessage?, String?)> _file = widget.read(widget.path);

  @override
  Widget build(BuildContext context) => FutureBuilder(
    future: _file,
    builder: (context, snap) {
      final f = snap.data?.$1;
      if (f == null || f.kind != FileKind.image) {
        return Text(widget.alt, style: context.text.bodySmall?.copyWith(color: context.tokens.textMuted));
      }
      return ConstrainedBox(
        constraints: const BoxConstraints(maxHeight: 480),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(NasaqRadius.md),
          child: Image.memory(Uint8List.fromList(f.bytes), fit: BoxFit.contain),
        ),
      );
    },
  );
}
