import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/editor_tabs.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../preview/markdown_view.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'intake_widgets.dart';
import 'requests_view.dart' show HitRow;

/// A source's extracted text (`read_source`), one page at a time with a page selector, rendered
/// like a Markdown file preview; a search box finds words in this source (`search_sources` with
/// its id) and a hit jumps to its page.
class SourceViewerView extends StatefulWidget {
  const SourceViewerView({super.key, required this.session, required this.tab});
  final WorkspaceSession session;
  final SourceTab tab;

  @override
  State<SourceViewerView> createState() => _SourceViewerViewState();
}

class _SourceViewerViewState extends State<SourceViewerView> {
  final _query = TextEditingController();
  final _scroll = ScrollController();

  /// The page shown (1-based), or 0 for a source without pages.
  int _page = 0;
  int _jumpsSeen = 0;
  final _texts = <int, SourceTextMessage>{};
  final _limits = <int, int>{};
  bool _loading = false;
  String? _error;
  List<SourceHit>? _hits;
  String? _searchError;

  WorkspaceSession get session => widget.session;
  String get id => widget.tab.source;
  SourceInfo? get _source => session.intake.source(id);
  int get _pages => _source?.pages ?? 0;

  @override
  void initState() {
    super.initState();
    _jumpsSeen = widget.tab.jumps;
    if (_source == null) {
      session.intake.refreshSources().then((_) {
        if (mounted) _go(widget.tab.page);
      });
    } else {
      _go(widget.tab.page);
    }
  }

  @override
  void dispose() {
    _query.dispose();
    _scroll.dispose();
    super.dispose();
  }

  /// Shows [page] (clamped to the source's pages), reading it if it isn't read yet.
  void _go(int page, {bool force = false}) {
    final pages = _pages;
    final p = pages <= 0 ? 0 : page.clamp(1, pages);
    setState(() => _page = p);
    if (_scroll.hasClients) _scroll.jumpTo(0);
    if (!_texts.containsKey(p) || force) _load(p);
  }

  Future<void> _load(int page) async {
    setState(() {
      _loading = true;
      _error = null;
    });
    final (m, err) = await session.intake.readSource(id, pages: page > 0 ? '$page' : null, maxChars: _limits[page]);
    if (!mounted) return;
    setState(() {
      _loading = false;
      if (m != null) _texts[page] = m;
      _error = err;
    });
  }

  void _loadMore() {
    final now = _texts[_page]?.text.length ?? 0;
    _limits[_page] = math.max(now * 4, 200000);
    _go(_page, force: true);
  }

  Future<void> _search() async {
    final q = _query.text.trim();
    if (q.isEmpty) {
      setState(() {
        _hits = null;
        _searchError = null;
      });
      return;
    }
    final (hits, err) = await session.intake.search(q, id: id);
    if (!mounted) return;
    setState(() {
      _hits = hits;
      _searchError = err;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    if (widget.tab.jumps != _jumpsSeen) {
      _jumpsSeen = widget.tab.jumps;
      final p = widget.tab.page;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _go(p);
      });
    }
    final src = _source;
    final pages = _pages;
    final text = _texts[_page];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s6, vertical: NasaqSpace.s3),
          decoration: BoxDecoration(
            color: t.surface,
            border: Border(bottom: BorderSide(color: t.border)),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  NasaqIcon(sourceKindIcon(src?.kind), size: 18, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s2),
                  MonoText(id, size: 13, color: t.textMuted),
                  const SizedBox(width: NasaqSpace.s2),
                  Expanded(child: MonoText(src?.name ?? widget.tab.name, weight: FontWeight.w500, maxLines: 1)),
                  if (src != null) ConfidenceChip(src.confidence),
                ],
              ),
              const SizedBox(height: NasaqSpace.s3),
              Row(
                children: [
                  if (pages > 0) ...[
                    IconButton(
                      key: const ValueKey('page-prev'),
                      tooltip: s.previousPage,
                      onPressed: _page > 1 ? () => _go(_page - 1) : null,
                      icon: Transform.flip(
                        flipX: true,
                        child: NasaqIcon('chevron-right', size: 16, color: _page > 1 ? t.text : t.textSubtle),
                      ),
                    ),
                    DropdownButton<int>(
                      key: const ValueKey('page-select'),
                      icon: const NasaqIcon('chevron-down', size: 16),
                      value: _page,
                      onChanged: (v) => v == null ? null : _go(v),
                      items: [
                        for (var p = 1; p <= pages; p++) DropdownMenuItem(value: p, child: Text(s.pageOf(p, pages))),
                      ],
                    ),
                    IconButton(
                      key: const ValueKey('page-next'),
                      tooltip: s.nextPage,
                      onPressed: _page < pages ? () => _go(_page + 1) : null,
                      icon: NasaqIcon('chevron-right', size: 16, color: _page < pages ? t.text : t.textSubtle),
                    ),
                    const SizedBox(width: NasaqSpace.s4),
                  ] else
                    Text(s.sourceText, style: context.text.labelMedium),
                  const Spacer(),
                  SizedBox(
                    width: 300,
                    child: TextField(
                      key: const ValueKey('source-search'),
                      controller: _query,
                      textInputAction: TextInputAction.search,
                      onSubmitted: (_) => _search(),
                      decoration: InputDecoration(
                        isDense: true,
                        hintText: s.searchThisSource,
                        prefixIcon: Padding(
                          padding: const EdgeInsets.all(NasaqSpace.s2),
                          child: NasaqIcon('search', size: 16, color: t.textMuted),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
              if (_searchError != null) ...[const SizedBox(height: NasaqSpace.s2), InlineNote(_searchError!)],
              if (_hits != null) ...[
                const SizedBox(height: NasaqSpace.s2),
                if (_hits!.isEmpty)
                  Text(s.noHits, style: context.text.bodySmall)
                else
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxHeight: 180),
                    child: ListView(
                      key: const ValueKey('source-hits'),
                      shrinkWrap: true,
                      children: [for (final h in _hits!) HitRow(hit: h, onTap: () => _go(h.page ?? _page))],
                    ),
                  ),
              ],
            ],
          ),
        ),
        Expanded(
          child: ListView(
            controller: _scroll,
            padding: const EdgeInsets.all(NasaqSpace.s8),
            children: [
              if (_error != null) InlineNote(_error!),
              if (text == null && _loading)
                const Center(child: NasaqMark(size: 36, loading: true))
              else if (text != null) ...[
                if (text.text.trim().isEmpty)
                  Text(s.noText, style: context.text.bodyMedium?.copyWith(color: t.textMuted))
                else
                  KeyedSubtree(
                    key: ValueKey('source-page-$_page'),
                    child: MarkdownView(source: text.text),
                  ),
                if (text.truncated) ...[
                  const SizedBox(height: NasaqSpace.s4),
                  Row(
                    children: [
                      Flexible(child: InlineNote(s.textCut, danger: false)),
                      const SizedBox(width: NasaqSpace.s3),
                      OutlinedButton(onPressed: _loading ? null : _loadMore, child: Text(s.loadMoreText)),
                    ],
                  ),
                ],
              ],
            ],
          ),
        ),
      ],
    );
  }
}
