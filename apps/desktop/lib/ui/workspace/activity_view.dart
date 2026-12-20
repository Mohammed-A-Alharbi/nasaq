import 'dart:convert';

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import 'page.dart';

/// The event log, newest at the bottom, filtered by kind. The workspace fetches the history with
/// `events` and then keeps it live with `subscribe_events` while this view is open.
class ActivityView extends StatefulWidget {
  const ActivityView({super.key, required this.session});
  final WorkspaceSession session;

  @override
  State<ActivityView> createState() => _ActivityViewState();
}

class _ActivityViewState extends State<ActivityView> {
  String? _kind;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final events = widget.session.events;
    final kinds = {for (final e in events) e.kind}.toList()..sort();
    final shown = _kind == null ? events : events.where((e) => e.kind == _kind).toList();
    return WorkspacePage(
      title: s.activity,
      lead: s.activityLead,
      trailing: widget.session.eventsLive
          ? Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                const LiveDot(size: 7),
                const SizedBox(width: NasaqSpace.s1),
                Text(s.live, style: context.text.labelMedium?.copyWith(color: t.textMuted)),
              ],
            )
          : null,
      children: [
        Wrap(
          spacing: NasaqSpace.s2,
          runSpacing: NasaqSpace.s2,
          children: [
            ChoiceChip(
              label: Text(s.allKinds),
              selected: _kind == null,
              onSelected: (_) => setState(() => _kind = null),
            ),
            for (final k in kinds)
              ChoiceChip(
                label: Text(k, style: context.mono(size: 12)),
                selected: _kind == k,
                onSelected: (_) => setState(() => _kind = k),
              ),
          ],
        ),
        const SizedBox(height: NasaqSpace.s4),
        if (shown.isEmpty)
          Text(s.noEvents, style: context.text.bodySmall)
        else
          Container(
            decoration: BoxDecoration(
              color: t.surface,
              borderRadius: BorderRadius.circular(NasaqRadius.md),
              border: Border.all(color: t.border),
            ),
            padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
            child: Column(children: [for (final e in shown) _EventRow(e)]),
          ),
      ],
    );
  }
}

String _time(int ms) {
  final d = DateTime.fromMillisecondsSinceEpoch(ms);
  String two(int n) => n.toString().padLeft(2, '0');
  return '${d.year}-${two(d.month)}-${two(d.day)} ${two(d.hour)}:${two(d.minute)}:${two(d.second)}';
}

class _EventRow extends StatelessWidget {
  const _EventRow(this.e);
  final EventRecord e;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final ok = e.payload['ok'];
    final payload = Map.of(e.payload)..remove('conversation');
    return Directionality(
      textDirection: TextDirection.ltr,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: 3),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(
              width: 48,
              child: Text('${e.seq}', style: context.mono(color: t.textSubtle, size: 12)),
            ),
            SizedBox(
              width: 160,
              child: Text(_time(e.tsMs), style: context.mono(color: t.textMuted, size: 12)),
            ),
            SizedBox(
              width: 170,
              child: Text(
                e.kind,
                style: context.mono(size: 12, color: ok == false ? t.danger : t.text, weight: FontWeight.w500),
              ),
            ),
            Expanded(
              child: Text(
                payload.isEmpty ? '' : jsonEncode(payload),
                style: context.mono(color: t.textMuted, size: 12),
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
