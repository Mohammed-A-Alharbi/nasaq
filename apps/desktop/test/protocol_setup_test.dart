import 'dart:async';

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/protocol.dart';
import 'package:nasaq_desktop/state/setup_model.dart';

import 'fake_link.dart';

// Lines shaped as `nasaq serve --stdio` writes them (apps/cli/src/setup.rs, hiraf.rs; keys sorted
// as serde_json does).
const _setupLine =
    '{"done":2,"items":[{"detail":"No model provider yet. Paste any API key (Anthropic, OpenAI…) or use a local '
    'Ollama.","fix":{"command":"nasaq provider add","label":"Paste an API key","view":"settings"},"id":"provider",'
    '"ok":false,"required":true,"title":"Connect a model"},{"detail":"Not prepared yet: documents.","fix":'
    '{"action":{"cmd":"prepare_hirfa_env"},"command":"nasaq hirfa env","label":"Prepare now"},"id":"skills",'
    '"ok":false,"required":false,"title":"Prepare skill packages"},{"detail":"git, Python and Node are installed.",'
    '"fix":null,"id":"tools","ok":true,"required":false,"title":"Tools on this computer"},{"detail":"1 project(s) '
    'registered.","fix":null,"id":"project","ok":true,"required":false,"title":"Open or create a project"}],'
    '"ready":false,"req":"d4","total":4,"type":"setup_status"}';

const _preparedLine =
    '{"items":[{"dir":"/home/me/.local/share/nasaq/envs/py-9f3c","failed":["weasyprint"],"id":"documents",'
    '"kind":"python","ok":true,"secs":71,"tool":"uv"},{"error":"npm not found","id":"web","kind":"node","ok":false}],'
    '"req":"d5","type":"hirfa_env_prepared"}';

const _hirfaEnvLine =
    '{"items":[{"capabilities":[],"connections":[],"description":"","dir":"/l/documents/1.0.0",'
    '"enabled":true,"env":{"failed":["weasyprint"],"packages":["pypdf","weasyprint"],'
    '"python":"/home/me/.local/share/nasaq/envs/py-9f3c/bin/python","state":"ready"},"id":"documents",'
    '"name":"Documents","skills":[],"source":"library","version":"1.0.0"},{"capabilities":[],"connections":[],'
    '"dir":"/l/web/1.0.0","enabled":true,"env":{"packages":[],"state":"none"},"id":"web","name":"Web",'
    '"skills":[],"source":"library","version":"1.0.0"},{"dir":"/l/old","id":"old","name":"Old","source":"library"}],'
    '"req":"d6","type":"hiraf"}';

void main() {
  test('setup_status: items in order, fixes with a view, an engine command or a terminal command', () {
    final m = EngineMessage.parseLine(_setupLine) as SetupStatusMessage;
    expect((m.req, m.done, m.total, m.ready, m.allDone), ('d4', 2, 4, false, false));
    final [provider, skills, tools, project] = m.items;
    expect((provider.id, provider.ok, provider.required, provider.title), ('provider', false, true, 'Connect a model'));
    expect(provider.detail, startsWith('No model provider yet.'));
    expect(
      (provider.fix!.label, provider.fix!.command, provider.fix!.view, provider.fix!.actionCmd),
      ('Paste an API key', 'nasaq provider add', 'settings', null),
    );
    expect(
      (skills.fix!.actionCmd, skills.fix!.view, skills.fix!.command),
      ('prepare_hirfa_env', null, 'nasaq hirfa env'),
    );
    expect((tools.ok, tools.fix), (true, null));
    expect((project.id, project.ok), ('project', true));
  });

  test('hirfa_env_prepared: each package set done, with failures, or its error', () {
    final m = EngineMessage.parseLine(_preparedLine) as HirfaEnvPreparedMessage;
    expect(m.req, 'd5');
    final [docs, web] = m.items;
    expect((docs.id, docs.kind, docs.ok, docs.tool, docs.secs), ('documents', 'python', true, 'uv', 71));
    expect(docs.dir, '/home/me/.local/share/nasaq/envs/py-9f3c');
    expect(docs.failed, ['weasyprint']);
    expect((web.id, web.kind, web.ok, web.error, web.dir), ('web', 'node', false, 'npm not found', null));
  });

  test('list_hiraf env: ready with failed packages, none, and an older engine without it', () {
    final m = EngineMessage.parseLine(_hirfaEnvLine) as HirafMessage;
    final [docs, web, old] = m.items;
    expect((docs.env.state, docs.env.ready, docs.env.needsPackages), ('ready', true, true));
    expect(docs.env.packages, ['pypdf', 'weasyprint']);
    expect(docs.env.failed, ['weasyprint']);
    expect(docs.env.python, endsWith('bin/python'));
    expect((web.env.state, web.env.needsPackages, web.env.failed.isEmpty), ('none', false, true));
    expect((old.env.state, old.env.needsPackages), ('none', false));
  });

  test('setup_status and prepare_hirfa_env encode as the protocol says', () {
    expect(jsonDecode(EngineCommand.setupStatus().encode(req: 'd1')), {'cmd': 'setup_status', 'req': 'd1'});
    expect(jsonDecode(EngineCommand.prepareHirfaEnv().encode(req: 'd2')), {'cmd': 'prepare_hirfa_env', 'req': 'd2'});
    expect(jsonDecode(EngineCommand.prepareHirfaEnv(id: 'documents').encode()), {
      'cmd': 'prepare_hirfa_env',
      'id': 'documents',
    });
  });

  group('SetupModel', () {
    SetupModel over(FakeLink link) => SetupModel((c, t) => link.request(c, timeout: t));

    test('reads the checklist and shows it while something required is missing', () async {
      final link = FakeLink();
      final m = over(link);
      expect(m.shouldShow(hidden: false), false, reason: 'nothing read yet');
      await m.refresh();
      expect(m.status!.ready, false);
      expect(m.shouldShow(hidden: true), true, reason: 'a required item is missing: hiding does not apply');
      link.setupItems = fakeSetupItems(provider: true);
      await m.refresh();
      expect((m.status!.ready, m.shouldShow(hidden: false), m.shouldShow(hidden: true)), (true, true, false));
      for (final i in link.setupItems) {
        i['ok'] = true;
      }
      await m.refresh();
      expect(m.shouldShow(hidden: false), false, reason: 'everything done');
    });

    test('a fix with an engine command runs until the reply, then reads the checklist again', () async {
      final link = FakeLink()..prepareGate = Completer<void>();
      final m = over(link);
      await m.refresh();
      final skills = m.status!.items.firstWhere((i) => i.id == 'skills');
      final done = m.runFix(skills);
      expect(m.running('skills'), true);
      expect(m.preparing, true);
      link.prepareGate!.complete();
      expect(await done, null);
      expect(m.running('skills'), false);
      expect(link.sent.map((c) => c.cmd), ['setup_status', 'prepare_hirfa_env', 'setup_status']);
      expect(link.sent[1].fields.containsKey('id'), false, reason: 'all enabled Hiraf');
      expect(m.status!.items.firstWhere((i) => i.id == 'skills').ok, true);
      expect(m.prepared['media']!.single.tool, 'uv');
    });

    test('a Hirfa that fails to prepare keeps the error by its key', () async {
      final link = FakeLink()..prepareFailures['media'] = 'pip failed: no network';
      var listed = 0;
      final m = SetupModel((c, t) => link.request(c, timeout: t), onPrepared: () async => listed++);
      final err = await m.prepareHirfa('media');
      expect(err, contains('pip failed'));
      expect(m.errors['env:media'], contains('pip failed'));
      expect(listed, 1, reason: 'the Toolchain lists the Hiraf again');
      expect(link.sent.firstWhere((c) => c.cmd == 'prepare_hirfa_env').fields['id'], 'media');
    });
  });
}
