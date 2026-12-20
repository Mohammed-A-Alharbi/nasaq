import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../context.dart';

/// A titled page in the workspace's main area.
class WorkspacePage extends StatelessWidget {
  const WorkspacePage({super.key, required this.title, this.lead, this.trailing, required this.children});
  final String title;
  final String? lead;
  final Widget? trailing;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => ListView(
    padding: const EdgeInsets.all(NasaqSpace.s8),
    children: [
      Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(title, style: context.text.displaySmall),
                if (lead != null) ...[
                  const SizedBox(height: NasaqSpace.s1),
                  Text(lead!, style: context.text.bodyMedium?.copyWith(color: context.tokens.textMuted)),
                ],
              ],
            ),
          ),
          ?trailing,
        ],
      ),
      const SizedBox(height: NasaqSpace.s6),
      ...children,
    ],
  );
}
