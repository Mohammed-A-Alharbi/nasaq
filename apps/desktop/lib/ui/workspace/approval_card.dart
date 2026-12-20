import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/chat_items.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/nasaq_icon.dart';

/// An inline approval: the exact tool and subject, and three answers.
class ApprovalCard extends StatefulWidget {
  const ApprovalCard({super.key, required this.item, required this.session});
  final ApprovalItem item;
  final WorkspaceSession session;

  @override
  State<ApprovalCard> createState() => _ApprovalCardState();
}

class _ApprovalCardState extends State<ApprovalCard> {
  final _feedback = TextEditingController();
  bool _denying = false;

  @override
  void dispose() {
    _feedback.dispose();
    super.dispose();
  }

  void _answer(ApprovalDecision d) =>
      widget.session.answer(widget.item, d, feedback: d == ApprovalDecision.deny ? _feedback.text : null);

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final item = widget.item;
    final pending = item.pending;
    return Container(
      margin: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
      padding: const EdgeInsets.all(NasaqSpace.s5),
      decoration: BoxDecoration(
        color: pending ? t.raised : t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: pending ? t.warning : t.border, width: pending ? 1.5 : 1),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              NasaqIcon('shield', size: 18, color: pending ? t.warning : t.textMuted),
              const SizedBox(width: NasaqSpace.s2),
              Expanded(child: Text(s.approvalTitle, style: context.text.titleSmall)),
              if (!pending) _Outcome(item: item),
            ],
          ),
          const SizedBox(height: NasaqSpace.s3),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s3),
            decoration: BoxDecoration(color: t.sunken, borderRadius: BorderRadius.circular(NasaqRadius.md)),
            child: Directionality(
              textDirection: TextDirection.ltr,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    item.tool,
                    style: context.mono(color: t.textMuted, size: 12, weight: FontWeight.w500),
                  ),
                  SelectableText(item.subject, style: context.mono()),
                ],
              ),
            ),
          ),
          if (item.reason.isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text(item.reason, style: context.text.bodySmall),
          ],
          if (!pending && item.feedback != null && item.feedback!.trim().isNotEmpty) ...[
            const SizedBox(height: NasaqSpace.s2),
            Text('«${item.feedback!.trim()}»', style: context.text.bodySmall?.copyWith(color: t.text)),
          ],
          if (pending) ...[
            const SizedBox(height: NasaqSpace.s4),
            Wrap(
              spacing: NasaqSpace.s2,
              runSpacing: NasaqSpace.s2,
              children: [
                FilledButton(onPressed: () => _answer(ApprovalDecision.once), child: Text(s.approveOnce)),
                OutlinedButton(onPressed: () => _answer(ApprovalDecision.always), child: Text(s.approveAlways)),
                TextButton(onPressed: () => setState(() => _denying = !_denying), child: Text(s.denyWithFeedback)),
              ],
            ),
            if (_denying) ...[
              const SizedBox(height: NasaqSpace.s3),
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _feedback,
                      autofocus: true,
                      minLines: 1,
                      maxLines: 4,
                      decoration: InputDecoration(hintText: s.feedbackHint),
                      onSubmitted: (_) => _answer(ApprovalDecision.deny),
                    ),
                  ),
                  const SizedBox(width: NasaqSpace.s2),
                  OutlinedButton(onPressed: () => _answer(ApprovalDecision.deny), child: Text(s.sendDenial)),
                ],
              ),
            ],
          ],
        ],
      ),
    );
  }
}

class _Outcome extends StatelessWidget {
  const _Outcome({required this.item});
  final ApprovalItem item;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final (icon, label, color) = switch (item.decision!) {
      ApprovalDecision.once => ('check', s.approvedOnce, t.success),
      ApprovalDecision.always => ('check', s.approvedAlways, t.success),
      ApprovalDecision.deny => ('close', s.denied, t.danger),
    };
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        NasaqIcon(icon, size: 14, color: color),
        const SizedBox(width: 4),
        Text(label, style: context.text.labelMedium?.copyWith(color: color)),
      ],
    );
  }
}
