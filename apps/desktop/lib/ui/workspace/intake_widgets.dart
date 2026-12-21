import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/intake_model.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';
import 'capabilities_view.dart' show TagChip;

/// The icon for a source of [kind] (`text`, `pdf`, `docx`, `image`, `other`).
String sourceKindIcon(String? kind) => switch (kind) {
  'text' => 'file',
  'pdf' => 'print',
  'docx' => 'edit',
  'image' => 'eye',
  _ => 'help',
};

/// The latest intake stage run that began at or after [since] (any, when null).
StageRun? intakeRun(WorkspaceSession session, {DateTime? since}) {
  StageRun? best;
  for (final id in intakeStageIds) {
    final r = session.stageRuns[id];
    if (r == null) continue;
    if (since != null && r.startedAt.isBefore(since.subtract(const Duration(seconds: 1)))) continue;
    if (best == null || r.startedAt.isAfter(best.startedAt)) best = r;
  }
  return best;
}

/// "3 min ago" for a unix time in seconds; empty when unknown.
String agoUnix(BuildContext context, int unix) {
  if (unix <= 0) return '';
  final d = DateTime.now().difference(DateTime.fromMillisecondsSinceEpoch(unix * 1000));
  final s = context.s;
  if (d.inMinutes < 1) return s.ago(0, 'min');
  if (d.inHours < 1) return s.ago(d.inMinutes, 'min');
  if (d.inDays < 1) return s.ago(d.inHours, 'h');
  return s.ago(d.inDays, 'd');
}

/// A request's status as a chip, with an icon as well as a colour.
class RequestStatusChip extends StatelessWidget {
  const RequestStatusChip(this.status, {super.key});
  final String status;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final (bg, fg, icon) = switch (status) {
      'ready' => (t.successSoft, t.success, 'check'),
      'needs_input' => (t.warningSoft, t.warning, 'help'),
      'failed' => (t.dangerSoft, t.danger, 'close'),
      'intake' => (t.infoSoft, t.info, 'runs'),
      _ => (t.raised, t.textMuted, 'edit'),
    };
    return Container(
      key: ValueKey('status-$status'),
      padding: const EdgeInsetsDirectional.fromSTEB(NasaqSpace.s2, 1, NasaqSpace.s2, 1),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          NasaqIcon(icon, size: 12, color: fg),
          const SizedBox(width: NasaqSpace.s1),
          Text(context.s.requestStatus(status), style: context.text.labelSmall?.copyWith(color: fg)),
        ],
      ),
    );
  }
}

/// Size, risk and planning mode as chips; nothing for what isn't known yet.
class ClassificationChips extends StatelessWidget {
  const ClassificationChips(this.c, {super.key, this.showType = true});
  final TaskClassification c;

  /// Shows the change type and the fast lane (false where [ClassificationDetail] shows them).
  final bool showType;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final (riskBg, riskFg) = switch (c.risk) {
      'high' => (t.dangerSoft, t.danger),
      'medium' => (t.warningSoft, t.warning),
      _ => (t.raised, t.textMuted),
    };
    return Wrap(
      spacing: NasaqSpace.s2,
      runSpacing: NasaqSpace.s1,
      children: [
        if (c.size.isNotEmpty) TagChip(s.sizeLabel(c.size), bg: t.raised, fg: t.text),
        if (c.risk.isNotEmpty) TagChip(s.riskLabel(c.risk), bg: riskBg, fg: riskFg),
        if (c.mode.isNotEmpty) TagChip(s.modeName(c.mode), bg: t.primarySoft, fg: t.onPrimarySoft),
        if (showType && c.type.isNotEmpty) TagChip(s.changeType(c.type), bg: t.raised, fg: t.textMuted),
        if (showType && c.fastLane)
          TagChip(s.laneLabel('fast'), key: const ValueKey('chip-fast-lane'), bg: t.successSoft, fg: t.success),
      ],
    );
  }
}

/// A source's confidence, marked when it is low.
class ConfidenceChip extends StatelessWidget {
  const ConfidenceChip(this.confidence, {super.key});
  final String confidence;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    if (confidence.isEmpty) return const SizedBox.shrink();
    final (bg, fg) = switch (confidence) {
      'high' => (t.successSoft, t.success),
      'medium' => (t.infoSoft, t.info),
      _ => (t.warningSoft, t.warning),
    };
    final chip = TagChip(
      context.s.confidenceLabel(confidence),
      key: ValueKey('confidence-$confidence'),
      bg: bg,
      fg: fg,
    );
    if (confidence != 'low') return chip;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        NasaqIcon('warning', size: 14, color: fg),
        const SizedBox(width: NasaqSpace.s1),
        chip,
      ],
    );
  }
}

/// A one-line inline error or warning: an icon, then the text.
class InlineNote extends StatelessWidget {
  const InlineNote(this.text, {super.key, this.danger = true});
  final String text;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final c = danger ? t.danger : t.warning;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: const EdgeInsets.only(top: 2),
          child: NasaqIcon(danger ? 'error' : 'warning', size: 14, color: c),
        ),
        const SizedBox(width: NasaqSpace.s2),
        Expanded(
          child: Text(text, style: context.text.bodySmall?.copyWith(color: c)),
        ),
      ],
    );
  }
}
