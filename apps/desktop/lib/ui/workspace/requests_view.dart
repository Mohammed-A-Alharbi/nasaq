import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/draft.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart' show directionOf;
import '../widgets/nasaq_icon.dart';
import 'attachments.dart';
import 'intake_widgets.dart';
import 'page.dart';
import 'request_composer.dart';

/// Opens a source's text at [page] (0: the first).
typedef OpenSource = void Function(String id, {String name, int? page});

/// The Requests view (Istilam): every request from `list_tasks`, newest first, with its status,
/// size, risk and mode, how many sources it has and a warning when some are flagged; *New request*
/// opens the composer; a search across every source's text (`search_sources`). Read again on
/// `intake.*` events while open.
class RequestsView extends StatefulWidget {
  const RequestsView({
    super.key,
    required this.session,
    required this.draft,
    required this.composerOpen,
    required this.onOpenRequest,
    required this.onOpenSource,
    this.clipboard,
  });
  final WorkspaceSession session;

  /// The new request's attachments; files dropped on the workspace land here while the composer shows.
  final Draft draft;
  final ValueNotifier<bool> composerOpen;
  final ValueChanged<String> onOpenRequest;
  final OpenSource onOpenSource;
  final ClipboardReader? clipboard;

  @override
  State<RequestsView> createState() => _RequestsViewState();
}

class _RequestsViewState extends State<RequestsView> {
  final _query = TextEditingController();
  List<SourceHit>? _hits;
  String? _searchError;
  bool _searching = false;

  WorkspaceSession get session => widget.session;

  @override
  void dispose() {
    _query.dispose();
    super.dispose();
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
    setState(() => _searching = true);
    final (hits, err) = await session.intake.search(q);
    if (!mounted) return;
    setState(() {
      _searching = false;
      _hits = hits;
      _searchError = err;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final intake = session.intake;
    final tasks = intake.tasks;
    return ValueListenableBuilder<bool>(
      valueListenable: widget.composerOpen,
      builder: (context, open, _) {
        final showComposer = open || (tasks != null && tasks.isEmpty);
        return WorkspacePage(
          title: s.requests,
          lead: s.requestsLead,
          trailing: showComposer
              ? null
              : FilledButton.icon(
                  key: const ValueKey('new-request'),
                  onPressed: () => widget.composerOpen.value = true,
                  icon: NasaqIcon('plus', size: 16, color: context.colors.onPrimary),
                  label: Text(s.newRequest),
                ),
          children: [
            if (showComposer) ...[
              RequestComposer(
                session: session,
                draft: widget.draft,
                clipboard: widget.clipboard,
                onCancel: () {
                  widget.draft.clear();
                  widget.composerOpen.value = false;
                },
                onSubmitted: (task) {
                  widget.composerOpen.value = false;
                  widget.onOpenRequest(task.id);
                },
              ),
              const SizedBox(height: NasaqSpace.s6),
            ],
            _searchBox(context),
            if (_hits != null || _searchError != null) ...[const SizedBox(height: NasaqSpace.s3), _results(context)],
            const SizedBox(height: NasaqSpace.s6),
            if (intake.tasksError != null) InlineNote(intake.tasksError!),
            if (tasks == null && intake.tasksError == null)
              const Center(child: NasaqMark(size: 36, loading: true))
            else if (tasks != null && tasks.isEmpty)
              _Empty()
            else if (tasks != null)
              Container(
                decoration: BoxDecoration(
                  color: t.surface,
                  borderRadius: BorderRadius.circular(NasaqRadius.lg),
                  border: Border.all(color: t.border),
                ),
                child: Column(
                  children: [
                    for (var i = 0; i < tasks.length; i++) ...[
                      if (i > 0) Divider(height: 1, color: t.border),
                      _RequestRow(task: tasks[i], onTap: () => widget.onOpenRequest(tasks[i].id)),
                    ],
                  ],
                ),
              ),
          ],
        );
      },
    );
  }

  Widget _searchBox(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return TextField(
      key: const ValueKey('sources-search'),
      controller: _query,
      textInputAction: TextInputAction.search,
      onSubmitted: (_) => _search(),
      decoration: InputDecoration(
        labelText: s.searchSources,
        hintText: s.searchSourcesHint,
        prefixIcon: Padding(
          padding: const EdgeInsets.all(NasaqSpace.s3),
          child: NasaqIcon('search', size: 16, color: t.textMuted),
        ),
        suffixIcon: _searching
            ? const Padding(padding: EdgeInsets.all(NasaqSpace.s2), child: NasaqMark(size: 20, loading: true))
            : null,
      ),
    );
  }

  Widget _results(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    if (_searchError != null) return InlineNote(_searchError!);
    final hits = _hits!;
    if (hits.isEmpty) return Text(s.noHits, style: context.text.bodySmall);
    return Container(
      key: const ValueKey('search-results'),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.md),
        border: Border.all(color: t.border),
      ),
      child: Column(
        children: [
          for (final h in hits)
            HitRow(
              hit: h,
              sourceName: session.intake.source(h.id)?.name,
              onTap: () => widget.onOpenSource(h.id, name: session.intake.source(h.id)?.name ?? '', page: h.page),
            ),
        ],
      ),
    );
  }
}

class _Empty extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s6),
      child: Column(
        children: [
          NasaqIcon('tasks', size: 32, color: t.textSubtle),
          const SizedBox(height: NasaqSpace.s3),
          Text(s.noRequests, style: context.text.titleMedium),
          const SizedBox(height: NasaqSpace.s1),
          SizedBox(
            width: 460,
            child: Text(
              s.noRequestsLead,
              textAlign: TextAlign.center,
              style: context.text.bodyMedium?.copyWith(color: t.textMuted),
            ),
          ),
        ],
      ),
    );
  }
}

/// One request in the list.
class _RequestRow extends StatelessWidget {
  const _RequestRow({required this.task, required this.onTap});
  final TaskSummary task;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final when = agoUnix(context, task.createdUnix);
    return InkWell(
      key: ValueKey('request-${task.id}'),
      onTap: onTap,
      borderRadius: BorderRadius.circular(NasaqRadius.lg),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(width: 92, child: MonoText(task.id, weight: FontWeight.w500, size: 13)),
            const SizedBox(width: NasaqSpace.s3),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    task.text.isEmpty ? '—' : task.text,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    textDirection: directionOf(task.text, Directionality.of(context)),
                    style: context.text.bodyMedium,
                  ),
                  const SizedBox(height: NasaqSpace.s2),
                  Wrap(
                    spacing: NasaqSpace.s2,
                    runSpacing: NasaqSpace.s1,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      RequestStatusChip(task.status),
                      ClassificationChips(task.classification),
                      Text(s.sourceCount(task.sources), style: context.text.bodySmall?.copyWith(color: t.textMuted)),
                      if (task.flagged > 0)
                        Text.rich(
                          key: ValueKey('flagged-${task.id}'),
                          TextSpan(
                            children: [
                              WidgetSpan(
                                alignment: PlaceholderAlignment.middle,
                                child: Padding(
                                  padding: const EdgeInsetsDirectional.only(end: NasaqSpace.s1),
                                  child: NasaqIcon('warning', size: 14, color: t.warning),
                                ),
                              ),
                              TextSpan(text: s.flaggedCount(task.flagged)),
                            ],
                          ),
                          style: context.text.bodySmall?.copyWith(color: t.warning),
                        ),
                    ],
                  ),
                ],
              ),
            ),
            if (when.isNotEmpty) ...[
              const SizedBox(width: NasaqSpace.s3),
              Text(when, style: context.text.bodySmall?.copyWith(color: t.textSubtle)),
            ],
          ],
        ),
      ),
    );
  }
}

/// One search hit: the source, the page and the snippet.
class HitRow extends StatelessWidget {
  const HitRow({super.key, required this.hit, this.sourceName, required this.onTap});
  final SourceHit hit;
  final String? sourceName;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return InkWell(
      key: ValueKey('hit-${hit.id}-${hit.page}'),
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s2),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Wrap(
                    spacing: NasaqSpace.s2,
                    children: [
                      MonoText(hit.id, size: 12, color: t.textMuted),
                      if (sourceName != null && sourceName!.isNotEmpty) MonoText(sourceName!, size: 12),
                      if (hit.page != null)
                        Text(s.hitPage(hit.page!), style: context.text.labelSmall?.copyWith(color: t.textMuted)),
                    ],
                  ),
                  const SizedBox(height: 2),
                  Text(
                    hit.snippet,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    textDirection: directionOf(hit.snippet, Directionality.of(context)),
                    style: context.text.bodySmall?.copyWith(color: t.text),
                  ),
                ],
              ),
            ),
            NasaqIcon('chevron-right', size: 14, color: t.textSubtle),
          ],
        ),
      ),
    );
  }
}
