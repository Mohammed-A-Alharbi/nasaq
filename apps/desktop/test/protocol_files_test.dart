import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';

// Lines captured from `nasaq serve --stdio` (paths shortened), for the settings, rules, folder and
// file replies.
const _settingsLine =
    r'{"files":{"default_instructions":"C:/Users/me/AppData/Roaming/nasaq\\NASAQ.md","default_policy":"C:/Users/me/AppData/Roaming/nasaq\\policy.toml","project":"C:\\code\\proj\\.nasaq\\project.toml","project_policy":"C:\\code\\proj\\.nasaq\\policy.toml"},"items":[{"choices":["plan","ask","auto","bypass"],"default":null,"effective":"ask","error":null,"key":"mode","project":null},{"default":true,"effective":true,"key":"inherit_rules","project":true},{"choices":[],"default":null,"effective":null,"key":"provider","project":null},{"default":null,"effective":null,"key":"model","project":null}],"project":true,"req":"1","type":"settings"}';
const _settingsChangedLine =
    r'{"files":{},"items":[{"choices":["plan","ask","auto","bypass"],"default":"plan","effective":"auto","error":null,"key":"mode","project":"auto"},{"default":true,"effective":false,"key":"inherit_rules","project":false},{"choices":["anthropic","local"],"default":"anthropic","effective":"anthropic","key":"provider","project":null},{"default":"claude-sonnet-5-5","effective":"x","key":"model","project":"x"}],"project":true,"req":"9","type":"settings"}';
const _rulesLine =
    r'{"items":[{"exists":false,"kind":"instructions","name":"NASAQ.md","path":"C:/nasaq\\NASAQ.md","scope":"default","starter":true,"truncated":false},{"exists":true,"kind":"policy","name":"policy.toml","path":"C:/nasaq\\policy.toml","scope":"default","starter":true,"truncated":false},{"exists":false,"kind":"instructions","name":"AGENTS.md","path":"C:\\code\\proj\\AGENTS.md","scope":"project","starter":false,"truncated":false},{"exists":true,"inherit":false,"kind":"policy","name":".nasaq/policy.toml","path":"C:\\code\\proj\\.nasaq\\policy.toml","scope":"project","starter":true,"truncated":false}],"req":"2","type":"rules"}';
const _ruleLine =
    r'{"name":"NASAQ.md","path":"C:/nasaq\\NASAQ.md","read_only":false,"req":"4","scope":"default","text":"# My rules for every project\n","type":"rule"}';
const _dirLine =
    r'{"items":[{"ignored":false,"kind":"dir","link":false,"name":".nasaq","path":".nasaq","secret":false,"size":null},{"ignored":true,"kind":"dir","link":false,"name":"target","path":"target","secret":false,"size":null},{"ignored":false,"kind":"file","link":false,"name":".env","path":".env","secret":true,"size":8},{"ignored":false,"kind":"file","link":false,"name":"main.rs","path":"src/main.rs","secret":false,"size":34}],"path":"","req":"3","truncated":false,"type":"dir"}';
const _textLine =
    r'{"kind":"text","language":"rust","lines":3,"name":"main.rs","path":"src/main.rs","req":"5","size":34,"text":"fn main() {\n    println!(\"hi\");\n}\n","truncated":false,"type":"file"}';
const _secretLine = r'{"kind":"secret","name":".env","path":".env","req":"6","size":8,"type":"file"}';
const _pdfLine =
    r'{"data":"JVBERi0xLjQK","kind":"pdf","media_type":"application/pdf","name":"doc.pdf","path":"doc.pdf","req":"7","size":9,"type":"file"}';
const _svgLine =
    r'{"data":"PHN2Zy8+","kind":"image","language":"svg","media_type":"image/svg+xml","name":"a.svg","path":"a.svg","req":"8","size":6,"text":"<svg/>","type":"file"}';
const _tooLargeLine = r'{"kind":"too_large","name":"big.png","path":"big.png","req":"9","size":99000000,"type":"file"}';
const _binaryLine = r'{"kind":"binary","name":"blob.bin","path":"blob.bin","req":"10","size":4,"type":"file"}';
const _okFromLine = r'{"from":null,"req":"10","type":"ok"}';

void main() {
  group('settings', () {
    test('a fresh project: nothing set, mode built in, inherits rules', () {
      final m = EngineMessage.parseLine(_settingsLine) as SettingsMessage;
      expect(m.req, '1');
      expect(m.isProject, isTrue);
      expect(m.items.map((i) => i.key), ['mode', 'inherit_rules', 'provider', 'model']);
      final mode = m['mode']!;
      expect(mode.defaultValue, isNull);
      expect(mode.effective, 'ask');
      expect(mode.choices, ['plan', 'ask', 'auto', 'bypass']);
      expect(mode.projectSets, isFalse);
      final inherit = m['inherit_rules']!;
      expect(inherit.projectValue, isTrue, reason: 'the engine sends true when inheriting');
      expect(inherit.projectSets, isFalse);
      expect(m['provider']!.choices, isEmpty);
      expect(m.files['default_policy'], r'C:/Users/me/AppData/Roaming/nasaq\policy.toml');
      expect(m.files['project'], r'C:\code\proj\.nasaq\project.toml');
    });

    test('project values override; inherit_rules false is an override', () {
      final m = EngineMessage.parseLine(_settingsChangedLine) as SettingsMessage;
      expect(m['mode']!.projectSets, isTrue);
      expect(m['mode']!.defaultValue, 'plan');
      expect(m['inherit_rules']!.projectSets, isTrue);
      expect(m['provider']!.projectSets, isFalse);
      expect(m['model']!.projectValue, 'x');
      expect(SettingItem.text(m['model']!.effective), 'x');
      expect(m['nope'], isNull);
    });

    test('set_setting replies ok with from', () {
      final m = EngineMessage.parseLine(_okFromLine);
      expect(m, isA<OkMessage>());
      expect((m as OkMessage).from, isNull);
    });

    test('commands', () {
      Map<String, dynamic> j(EngineCommand c) => jsonDecode(c.encode()) as Map<String, dynamic>;
      expect(j(EngineCommand.getSettings()), {'cmd': 'get_settings'});
      expect(j(EngineCommand.setSetting('mode', scope: 'default', value: 'plan')), {
        'cmd': 'set_setting',
        'key': 'mode',
        'scope': 'default',
        'value': 'plan',
      });
      expect(j(EngineCommand.setSetting('model', scope: 'project', value: null)), {
        'cmd': 'set_setting',
        'key': 'model',
        'scope': 'project',
        'value': null,
      }, reason: 'null removes the project value, so it inherits');
      expect(j(EngineCommand.removeProvider('local')), {'cmd': 'remove_provider', 'name': 'local'});
    });
  });

  group('rules in two layers', () {
    test('list_rules: scope, starter and inherit', () {
      final m = EngineMessage.parseLine(_rulesLine) as RulesMessage;
      expect(m.items.map((r) => r.scope), ['default', 'default', 'project', 'project']);
      expect(m.items.first.starter, isTrue);
      expect(m.items[2].starter, isFalse);
      expect(m.items.last.inherit, isFalse);
      expect(m.items.first.inherit, isNull);
      final made = m.items.first.created();
      expect(made.exists, isTrue);
      expect(made.scope, 'default');
    });

    test('read_rule carries the scope', () {
      final m = EngineMessage.parseLine(_ruleLine) as RuleMessage;
      expect(m.scope, 'default');
      expect(m.text, startsWith('# My rules for every project'));
      expect(m.readOnly, isFalse);
    });
  });

  group('files', () {
    test('list_dir: folders first, ignored, secret', () {
      final m = EngineMessage.parseLine(_dirLine) as DirMessage;
      expect(m.path, '');
      expect(m.truncated, isFalse);
      expect(m.items.map((e) => e.name), ['.nasaq', 'target', '.env', 'main.rs']);
      expect(m.items[0].isDir, isTrue);
      expect(m.items[0].size, isNull);
      expect(m.items[1].ignored, isTrue);
      expect(m.items[2].secret, isTrue);
      expect(m.items[3].size, 34);
      expect(m.items[3].path, 'src/main.rs');
    });

    test('read_file: text', () {
      final m = EngineMessage.parseLine(_textLine) as FileMessage;
      expect(m.kind, FileKind.text);
      expect(m.language, 'rust');
      expect(m.lines, 3);
      expect(m.text, contains('println!("hi")'));
      expect(m.bytes, isEmpty);
    });

    test('read_file: secret, pdf, svg, too large and binary', () {
      expect((EngineMessage.parseLine(_secretLine) as FileMessage).kind, FileKind.secret);
      final pdf = EngineMessage.parseLine(_pdfLine) as FileMessage;
      expect(pdf.kind, FileKind.pdf);
      expect(pdf.mediaType, 'application/pdf');
      expect(String.fromCharCodes(pdf.bytes), '%PDF-1.4\n');
      final svg = EngineMessage.parseLine(_svgLine) as FileMessage;
      expect(svg.kind, FileKind.image);
      expect(svg.language, 'svg');
      expect(svg.text, '<svg/>');
      expect((EngineMessage.parseLine(_tooLargeLine) as FileMessage).kind, FileKind.tooLarge);
      expect((EngineMessage.parseLine(_binaryLine) as FileMessage).kind, FileKind.binary);
    });

    test('bad base64 decodes to nothing', () {
      final m = EngineMessage.fromJson({'type': 'file', 'kind': 'image', 'data': '***', 'path': 'a', 'name': 'a'});
      expect((m as FileMessage).bytes, isEmpty);
    });

    test('commands', () {
      Map<String, dynamic> j(EngineCommand c) => jsonDecode(c.encode()) as Map<String, dynamic>;
      expect(j(EngineCommand.listDir('src')), {'cmd': 'list_dir', 'path': 'src'});
      expect(j(EngineCommand.readFile('a.md')), {'cmd': 'read_file', 'path': 'a.md'});
      expect(j(EngineCommand.readFile('a.md', maxBytes: 2097152)), {
        'cmd': 'read_file',
        'path': 'a.md',
        'max_bytes': 2097152,
      });
      expect(j(EngineCommand.openPath('a.pdf')), {'cmd': 'open_path', 'path': 'a.pdf'});
      expect(j(EngineCommand.openPath('src', reveal: true)), {'cmd': 'open_path', 'path': 'src', 'reveal': true});
    });
  });
}
