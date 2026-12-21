import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../state/editor_tabs.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/nasaq_icon.dart';
import 'file_explorer.dart' show doubleClickTime;

/// A view tab's icon and title.
typedef ViewLabel = (String icon, String label);

/// The centre of the workspace: a strip of tabs over what the active one shows. Files and views
/// sit side by side; every open tab keeps its state while another shows.
class EditorArea extends StatelessWidget {
  const EditorArea({
    super.key,
    required this.tabs,
    required this.viewLabel,
    required this.buildView,
    required this.buildFile,
    required this.buildRequest,
    required this.buildSource,
    this.onMenu,
  });
  final EditorTabs tabs;
  final ViewLabel Function(WorkspaceView view) viewLabel;
  final Widget Function(WorkspaceView view) buildView;
  final Widget Function(FileTab tab) buildFile;
  final Widget Function(RequestTab tab) buildRequest;
  final Widget Function(SourceTab tab) buildSource;

  /// A right click on a tab, at a global position.
  final void Function(EditorTab tab, Offset at)? onMenu;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return ListenableBuilder(
      listenable: tabs,
      builder: (context, _) {
        final active = tabs.active;
        if (active == null) return _Empty();
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TabStrip(tabs: tabs, viewLabel: viewLabel, onMenu: onMenu),
            Expanded(
              child: ColoredBox(
                color: t.bg,
                child: IndexedStack(
                  index: tabs.tabs.indexOf(active),
                  sizing: StackFit.expand,
                  children: [
                    for (final tab in tabs.tabs)
                      KeyedSubtree(
                        key: ValueKey(tab.id),
                        child: switch (tab) {
                          ViewTab(:final view) => buildView(view),
                          FileTab() => buildFile(tab),
                          RequestTab() => buildRequest(tab),
                          SourceTab() => buildSource(tab),
                        },
                      ),
                  ],
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}

class _Empty extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return ColoredBox(
      color: t.bg,
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const NasaqMark(size: 44),
            const SizedBox(height: NasaqSpace.s4),
            SizedBox(
              width: 360,
              child: Text(
                context.s.noTabs,
                textAlign: TextAlign.center,
                style: context.text.bodyMedium?.copyWith(color: t.textMuted),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// The row of tabs: click shows, double click keeps a preview open, middle click or × closes, a
/// right click opens [onMenu]. Scrolls sideways when the tabs don't fit.
class TabStrip extends StatefulWidget {
  const TabStrip({super.key, required this.tabs, required this.viewLabel, this.onMenu});
  final EditorTabs tabs;
  final ViewLabel Function(WorkspaceView view) viewLabel;
  final void Function(EditorTab tab, Offset at)? onMenu;

  @override
  State<TabStrip> createState() => _TabStripState();
}

class _TabStripState extends State<TabStrip> {
  final _scroll = ScrollController();
  final _keys = <String, GlobalKey>{};
  String? _shown;
  String? _lastId;
  DateTime _lastTap = DateTime(0);

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _tap(EditorTab tab) {
    final now = DateTime.now();
    if (_lastId == tab.id && now.difference(_lastTap) < doubleClickTime) widget.tabs.pin(tab);
    _lastId = tab.id;
    _lastTap = now;
    widget.tabs.activate(tab);
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final tabs = widget.tabs;
    final active = tabs.active;
    _keys.removeWhere((id, _) => !tabs.tabs.any((x) => x.id == id));
    if (active != null && active.id != _shown) {
      _shown = active.id;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        final c = _keys[active.id]?.currentContext;
        if (c == null || !c.mounted) return;
        Scrollable.ensureVisible(c, duration: NasaqMotion.d2, alignmentPolicy: ScrollPositionAlignmentPolicy.explicit);
      });
    }
    return Container(
      height: 40,
      decoration: BoxDecoration(
        color: t.surface,
        border: Border(bottom: BorderSide(color: t.border)),
      ),
      child: Listener(
        // A mouse wheel scrolls the tabs sideways.
        onPointerSignal: (e) {
          if (e is PointerScrollEvent && _scroll.hasClients) {
            final p = _scroll.position;
            final d = e.scrollDelta.dy == 0 ? e.scrollDelta.dx : e.scrollDelta.dy;
            _scroll.jumpTo((p.pixels + d).clamp(p.minScrollExtent, p.maxScrollExtent));
          }
        },
        child: Scrollbar(
          controller: _scroll,
          thickness: 3,
          child: ListView(
            controller: _scroll,
            scrollDirection: Axis.horizontal,
            children: [
              for (final tab in tabs.tabs)
                _TabChip(
                  key: _keys.putIfAbsent(tab.id, GlobalKey.new),
                  tab: tab,
                  active: identical(tab, active),
                  label: switch (tab) {
                    ViewTab(:final view) => widget.viewLabel(view),
                    FileTab(:final name, :final file) => (
                      file != null && file.kind.name == 'secret' ? 'lock' : 'file',
                      name,
                    ),
                    RequestTab(:final request) => ('tasks', request),
                    SourceTab(:final source, :final name) => ('file', name.isEmpty ? source : name),
                  },
                  onTap: () => _tap(tab),
                  onClose: () => tabs.close(tab),
                  onMenu: widget.onMenu == null ? null : (at) => widget.onMenu!(tab, at),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _TabChip extends StatefulWidget {
  const _TabChip({
    super.key,
    required this.tab,
    required this.active,
    required this.label,
    required this.onTap,
    required this.onClose,
    this.onMenu,
  });
  final EditorTab tab;
  final bool active;
  final ViewLabel label;
  final VoidCallback onTap, onClose;
  final ValueChanged<Offset>? onMenu;

  @override
  State<_TabChip> createState() => _TabChipState();
}

class _TabChipState extends State<_TabChip> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = context.s;
    final (icon, label) = widget.label;
    final tab = widget.tab;
    final preview = tab is FileTab && tab.preview;
    // File names and request and source ids stay left to right.
    final file = tab is FileTab || tab is RequestTab || tab is SourceTab;
    final color = widget.active ? t.text : t.textMuted;
    return Listener(
      onPointerDown: (e) {
        if (e.kind == PointerDeviceKind.mouse && e.buttons == kMiddleMouseButton) widget.onClose();
      },
      child: MouseRegion(
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.onTap,
          onSecondaryTapUp: widget.onMenu == null ? null : (d) => widget.onMenu!(d.globalPosition),
          child: Tooltip(
            message: tab is FileTab ? tab.path : '',
            waitDuration: const Duration(milliseconds: 800),
            child: Container(
              key: ValueKey('tab-${tab.id}'),
              constraints: const BoxConstraints(maxWidth: 240),
              padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s3, end: NasaqSpace.s1),
              decoration: BoxDecoration(
                color: widget.active ? t.bg : (_hover ? t.raised : null),
                border: BorderDirectional(
                  end: BorderSide(color: t.border),
                  top: BorderSide(color: widget.active ? t.focus : Colors.transparent, width: 2),
                ),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  NasaqIcon(icon, size: 14, color: widget.active ? t.onPrimarySoft : t.textSubtle),
                  const SizedBox(width: NasaqSpace.s2),
                  Flexible(
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      textDirection: file ? TextDirection.ltr : null,
                      style: context.text.labelMedium?.copyWith(
                        color: color,
                        fontStyle: preview ? FontStyle.italic : null,
                        fontWeight: widget.active ? FontWeight.w500 : FontWeight.w400,
                      ),
                    ),
                  ),
                  const SizedBox(width: 2),
                  SizedBox(
                    width: 26,
                    height: 26,
                    child: (_hover || widget.active)
                        ? IconButton(
                            key: ValueKey('close-${tab.id}'),
                            tooltip: s.closeTab,
                            padding: EdgeInsets.zero,
                            iconSize: 14,
                            onPressed: widget.onClose,
                            icon: NasaqIcon('close', size: 13, color: t.textMuted),
                          )
                        : null,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
