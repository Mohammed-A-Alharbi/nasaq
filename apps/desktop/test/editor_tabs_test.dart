import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/editor_tabs.dart';
import 'package:nasaq_desktop/state/file_tree.dart';

import 'fake_link.dart';
import 'session_test.dart' show pumpEvents, started;

void main() {
  group('EditorTabs', () {
    late FakeLink link;
    late EditorTabs tabs;
    final switches = <(String?, String?)>[];
    final closed = <String>[];

    setUp(() {
      link = FakeLink();
      switches.clear();
      closed.clear();
      tabs = EditorTabs(
        read: (path, {maxBytes}) async {
          final m = link.readFile(path, maxBytes, null);
          return m is FileMessage ? (m, null) : (null, (m as ErrorMessage).message);
        },
        onSwitch: (from, to) => switches.add((from?.id, to?.id)),
        onClose: (t) => closed.add(t.id),
      );
    });

    test('a single click opens a preview that the next single click replaces', () async {
      tabs.openFile('src/main.rs');
      await pumpEvents();
      expect(tabs.tabs, hasLength(1));
      final first = tabs.active! as FileTab;
      expect(first.preview, isTrue);
      expect(first.file?.language, 'rust');

      tabs.openFile('README.md');
      await pumpEvents();
      expect(tabs.tabs.map((t) => t.id), ['file:README.md'], reason: 'the preview was replaced in place');
      expect(tabs.activePath, 'README.md');
      expect(switches.last, ('file:src/main.rs', 'file:README.md'));
    });

    test('pinning keeps a tab; the next click opens a new preview after the active tab', () async {
      tabs.openView(WorkspaceView.board);
      tabs.openFile('README.md');
      tabs.pin(tabs.active!);
      tabs.activate(tabs.tabs.first);
      tabs.openFile('data.json');
      expect(tabs.tabs.map((t) => t.id), ['view:board', 'file:data.json', 'file:README.md']);
      tabs.openFile('data.json', pin: true);
      expect((tabs.active! as FileTab).preview, isFalse, reason: 'opening again with a double click pins');
      expect(tabs.tabs, hasLength(3));
    });

    test('a view opens once; opening it again shows it', () {
      tabs.openView(WorkspaceView.board);
      tabs.openView(WorkspaceView.rules);
      tabs.openView(WorkspaceView.board);
      expect(tabs.tabs, hasLength(2));
      expect(tabs.activeView, WorkspaceView.board);
      expect(tabs.hasView(WorkspaceView.rules), isTrue);
      expect(tabs.hasView(WorkspaceView.roles), isFalse);
    });

    test('close, close others and cycle', () {
      tabs
        ..openView(WorkspaceView.board)
        ..openView(WorkspaceView.roles)
        ..openView(WorkspaceView.rules);
      tabs.cycle();
      expect(tabs.activeView, WorkspaceView.board, reason: 'wraps around');
      tabs.cycle(-1);
      expect(tabs.activeView, WorkspaceView.rules);
      tabs.closeActive();
      expect(closed, ['view:rules']);
      expect(tabs.activeView, WorkspaceView.roles, reason: 'the neighbour shows');
      tabs.closeOthers(tabs.tabs.first);
      expect(tabs.tabs.map((t) => t.id), ['view:board']);
      expect(tabs.activeView, WorkspaceView.board);
      tabs.closeActive();
      expect(tabs.active, isNull);
      expect(switches.last.$2, isNull);
    });

    test('an engine error shows on the tab', () async {
      tabs.openFile('nope.txt');
      await pumpEvents();
      final t = tabs.active! as FileTab;
      expect(t.file, isNull);
      expect(t.error, contains("doesn't exist"));
      expect(t.loading, isFalse);
    });

    test('Load more asks for four times the limit, up to 4 MB', () async {
      link.tree['big.txt'] = 'x' * (600 * 1024);
      tabs.openFile('big.txt');
      await pumpEvents();
      final t = tabs.active! as FileTab;
      expect(t.file!.truncated, isTrue);
      expect(EditorTabs.canLoadMore(t), isTrue);
      await tabs.loadMore(t);
      expect(t.maxBytes, 2 * 1024 * 1024);
      expect(t.file!.truncated, isFalse);
      expect(t.file!.text!.length, 600 * 1024);
      t.maxBytes = maxTextLimit;
      expect(EditorTabs.canLoadMore(t), isFalse);
    });
  });

  group('FileTree', () {
    test('lists the root, opens folders on demand, collapses and refreshes', () async {
      final (s, link) = await started();
      final tree = FileTree(s.listDir);
      await tree.load('');
      expect(tree.rows.map((r) => r.entry.name).take(2), ['src', 'target'], reason: 'folders first');
      expect(tree.rows.firstWhere((r) => r.entry.name == 'target').entry.ignored, isTrue);
      expect(tree.rows.firstWhere((r) => r.entry.name == '.env').entry.secret, isTrue);
      expect(link.sent.where((c) => c.cmd == 'list_dir'), hasLength(1));

      await tree.toggle('src');
      final rows = tree.rows.map((r) => '${r.depth}:${r.entry.path}').toList();
      expect(rows.take(3), ['0:src', '1:src/lib', '1:src/main.rs']);
      await tree.toggle('src/lib');
      expect(tree.rows.map((r) => r.entry.path), contains('src/lib/util.rs'));

      await tree.toggle('src');
      expect(tree.rows.map((r) => r.entry.path), isNot(contains('src/main.rs')));
      final calls = link.sent.where((c) => c.cmd == 'list_dir').length;
      await tree.toggle('src');
      expect(link.sent.where((c) => c.cmd == 'list_dir').length, calls, reason: 'kept from the first time');

      link.tree.remove('src/lib/util.rs');
      link.tree['src/new.rs'] = '';
      await tree.refresh();
      expect(tree.rows.map((r) => r.entry.path), containsAll(['src/new.rs']));
      expect(tree.rows.map((r) => r.entry.path), isNot(contains('src/lib')), reason: 'gone folders are pruned');

      tree.collapseAll();
      expect(tree.rows.every((r) => r.depth == 0), isTrue);
    });

    test('an error is kept per folder', () async {
      final (s, _) = await started();
      final tree = FileTree(s.listDir);
      await tree.toggle('missing');
      expect(tree.errors['missing'], contains("doesn't exist"));
    });
  });
}
