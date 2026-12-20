import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'page.dart';

/// The skills the engine reports (`list_skills`).
class SkillsView extends StatelessWidget {
  const SkillsView({super.key, required this.session});
  final WorkspaceSession session;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final skills = session.skills;
    return WorkspacePage(
      title: s.skills,
      lead: s.skillsLead,
      children: [
        if (skills == null)
          const Center(child: NasaqMark(size: 36, loading: true))
        else if (skills.isEmpty)
          Text(s.noSkills, style: context.text.bodySmall)
        else
          for (final k in skills)
            Padding(
              padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
              child: Card(
                child: Padding(
                  padding: const EdgeInsets.all(NasaqSpace.s4),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Container(
                        width: 36,
                        height: 36,
                        alignment: Alignment.center,
                        decoration: BoxDecoration(
                          color: t.primarySoft,
                          borderRadius: BorderRadius.circular(NasaqRadius.sm),
                        ),
                        child: NasaqIcon('sparkle', size: 18, color: t.onPrimarySoft),
                      ),
                      const SizedBox(width: NasaqSpace.s3),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(
                              children: [
                                MonoText(k.name, weight: FontWeight.w500),
                                if (k.hirfa.isNotEmpty) ...[
                                  const SizedBox(width: NasaqSpace.s2),
                                  Text(k.hirfa, style: context.text.bodySmall),
                                ],
                              ],
                            ),
                            if (k.description.isNotEmpty)
                              Text(k.description, style: context.text.bodyMedium?.copyWith(color: t.textMuted)),
                            if (k.source.isNotEmpty) MonoText(k.source, color: t.textSubtle, size: 11),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
      ],
    );
  }
}
