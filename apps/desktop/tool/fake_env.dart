// The environment side of the fake engine: detection, environment plans, G3, apply runs with a
// journal, readiness reports, the environment files, isolation and drift in memory, answered like
// `nasaq serve --stdio` answers the environment commands (engine-protocol.md § Environment), over
// the MIMAR+ of tool/fake_assign.dart. Shared by `tool/fake_engine.dart` and the desktop tests
// (`test/fake_env.dart`), so it uses only `dart:` libraries and speaks JSON.
//
// The plan for REQ-0001 has thirteen steps. Applying it: `runtime:node` fails once (with a
// diagnosis) and passes on retry, `runtime:rust` is a guided install that needs you until
// [FakeEnvironment.installed] has `rust`, `connection:supabase` needs its secret, and
// `service:postgres` needs Docker. Without Docker, a container tier or a service blocks G3 and the
// plan offers a guide, the host tier and cancelling.

import 'dart:async';

import 'fake_assign.dart';
import 'fake_planning.dart';

Map<String, dynamic> _error(Object? req, String message, [String code = 'failed']) => {
  'type': 'error',
  'req': req,
  'code': code,
  'message': message,
};

const _rustGuide = {
  'summary': 'Install Rust with rustup (for this user; no admin rights)',
  'windows': 'winget install --id Rustlang.Rustup -e',
  'linux': "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y",
  'docs': 'https://rustup.rs',
  'then': 'retry_env_step',
};

const _dockerGuide = {
  'summary': 'Install Docker Desktop (Windows) or Podman (Linux), start it, then plan again',
  'windows': 'winget install -e --id Docker.DockerDesktop',
  'linux': 'sudo apt install podman',
  'docs': 'https://docs.docker.com/get-started/get-docker/',
};

/// The environment commands of the fake engine: plans over the MIMAR+ of [assigning], G3, apply
/// runs with `stage_*` and `env_step` messages for `init`, and `env.*` events.
class FakeEnvironment {
  FakeEnvironment({required this.emit, required this.record, required this.assigning, bool Function(String)? hasSecret})
    : hasSecret = hasSecret ?? ((_) => false);

  /// Where messages and events go.
  FakeEmit emit;
  FakeRecord record;

  /// MIMAR+ and G2: the plan is made from them.
  final FakeAssigning assigning;

  /// Whether connection [id]'s secret is in the keychain.
  bool Function(String id) hasSecret;

  /// This computer: `windows` or `linux`.
  String family = 'windows';

  /// Whether Docker is installed and its daemon answers.
  bool docker = true;

  /// The project's tier and where it comes from; [planRaises] when MIMAR+ asks for a container
  /// (lowering it then needs `confirm`).
  String tier = 'host';
  String tierSource = 'project';
  bool planRaises = false;

  /// The steps that fail on their first attempt.
  final failOnce = <String>{'runtime:node'};

  /// Guided tools a person has installed (`rust`).
  final installed = <String>{};

  /// The submitter is an agent: deciding G3 gives `not_allowed`.
  bool agentDecider = false;

  /// Whether a model is connected for the `muassis` diagnosis.
  bool diagnoses = true;

  /// The pause between a run's steps (none in tests).
  Duration stepDelay = Duration.zero;

  /// Holds a run after its first step starts, until it completes.
  Completer<void>? runGate;

  /// What was last sent with each environment command.
  final last = <String, Map<String, Object?>>{};

  /// Every plan, oldest first; the journal of each by plan id; G3; every readiness report.
  final plans = <Map<String, dynamic>>[];
  final journals = <int, Map<String, Map<String, dynamic>>>{};
  Map<String, dynamic>? gate;
  final reports = <Map<String, dynamic>>[];
  bool locked = false;

  bool _running = false;

  /// `env_stop` asked the running apply to stop after its current step.
  bool _stop = false;
  int _runs = 0;
  int _clock = DateTime.now().millisecondsSinceEpoch ~/ 1000 - 3600;

  Map<String, dynamic>? get _current => plans.isEmpty ? null : plans.last;

  int _now() => _clock += 7;

  /// The tier in force: the highest of the project's and MIMAR+'s, unless you lowered it.
  (String, String, String) get _isolation {
    if (planRaises && !(tierSource == 'user' && tier == 'host')) {
      return ('container', 'plan', 'MIMAR+ asks for a container: a brick runs a database');
    }
    return (tier, tierSource, tierSource == 'user' ? 'you set it with set_isolation' : "the project's setting");
  }

  Map<String, dynamic> _step(
    String id,
    String change,
    String title,
    String detail, {
    bool approval = false,
    String risk = 'low',
    bool auto = true,
    List<String> needs = const [],
    Map<String, dynamic>? guide,
    Map<String, dynamic>? target,
  }) => {
    'id': id,
    'kind': id.contains(':') ? id.substring(0, id.indexOf(':')) : id,
    'change': change,
    'title': title,
    'detail': detail,
    'needs_approval': approval,
    'risk': risk,
    'can_auto': auto,
    'needs': needs,
    'guide': guide,
    'target': target,
  };

  List<Map<String, dynamic>> _steps() {
    final (t, _, _) = _isolation;
    return [
      _step(
        'workspace',
        'check',
        'Check the project folder',
        'The folder exists, is writable and isn\'t your home folder.',
      ),
      _step(
        'git',
        'add',
        'Start a Git repository on main',
        'git init with branch main, a .gitignore with .nasaq/local/ and .gitattributes for line endings. Existing files are only added to.',
      ),
      _step(
        'scaffold',
        'add',
        'Make the .nasaq folders',
        'The plans, env, canvas and local folders of pipeline.md §12.2.',
      ),
      if (t == 'container')
        _step(
          'isolation',
          'add',
          'Write the container definition and its volumes',
          'devcontainer.json in .nasaq/env/container/, volumes nasaq-shop-data and nasaq-shop-cache.',
          approval: true,
          needs: ['docker'],
        )
      else
        _step(
          'isolation',
          'check',
          'Check the OS sandbox (host tier)',
          'Commands run on this computer in the process tree.',
        ),
      _step(
        'runtime:node',
        'add',
        'Install Node 22 (managed, for this user)',
        "Node isn't installed. NASAQ downloads the official build into its runtimes folder and checks its SHA-256; nothing needs admin rights and the system PATH isn't changed.",
        approval: true,
        needs: ['network'],
        target: {'name': 'node', 'want': '22', 'have': null},
      ),
      if (!installed.contains('rust'))
        _step(
          'runtime:rust',
          'add',
          'Install Rust 1.92 with rustup',
          "Rust isn't installed. NASAQ never installs system toolchains: run the command for your system, then retry.",
          auto: false,
          guide: _rustGuide,
          target: {'name': 'rust', 'want': '1.92', 'have': null},
        ),
      _step(
        'hirfa:web-dev',
        'add',
        'Install and pin Hirfa web-dev 1.2.0',
        'Installs it from the library, pins it in .nasaq/hiraf.lock and builds its package environment from the shared cache.',
        approval: true,
        needs: ['network'],
      ),
      _step(
        'connection:supabase',
        'add',
        'Connect Supabase',
        'Tests the Supabase connection with the key in your OS keychain.',
        approval: true,
        needs: ['network', 'secret:supabase'],
      ),
      _step(
        'mcp:supabase',
        'add',
        'Start the Supabase MCP server',
        'Writes it to .nasaq/mcp.toml, starts it once, lists its tools and records its health.',
        approval: true,
        needs: ['network'],
      ),
      _step(
        'service:postgres',
        'add',
        'Start Postgres 17 in a container',
        'From [services.postgres] in env.toml, on port 5432, with a named volume.',
        approval: true,
        risk: 'medium',
        needs: ['docker'],
      ),
      _step('asas', 'add', 'Write NASAQ.md and the Wave 0 placeholders', 'Only the files that are missing.'),
      _step(
        'readiness',
        'check',
        'Check every requirement',
        'Runs each requirement\'s check and writes the readiness report.',
      ),
      _step(
        'lock',
        'add',
        'Write env.lock and a baseline commit',
        'Versions without paths, Hirfa pins, health; then a commit of the files NASAQ wrote.',
      ),
    ];
  }

  List<String> _blocked(Map<String, dynamic> isolation, List steps) => [
    if (isolation['tier'] == 'container' && !docker)
      'The container tier needs Docker or Podman, and neither is running',
    for (final s in steps)
      if ((s as Map)['kind'] == 'service' && !docker)
        'Service ${s['id'].toString().substring(8)} needs Docker or Podman',
  ];

  List<Map<String, dynamic>> _options(Map<String, dynamic> isolation, List<String> blocked) => blocked.isEmpty
      ? const []
      : [
          {'id': 'guide', 'label': 'Install Docker Desktop or Podman, then plan again', 'guide': _dockerGuide},
          if (isolation['tier'] == 'container')
            {
              'id': 'switch_to_host',
              'label': 'Use the host tier for this project',
              'cmd': {'cmd': 'set_isolation', 'tier': 'host', 'confirm': true},
            },
          {
            'id': 'cancel',
            'label': 'Cancel the environment setup',
            'cmd': {'cmd': 'decide_env_gate', 'decision': 'cancel'},
          },
        ];

  Map<String, dynamic> _summary(List steps) {
    int count(bool Function(Map s) f) => steps.where((s) => f(s as Map)).length;
    return {
      'add': count((s) => s['change'] == 'add'),
      'fix': count((s) => s['change'] == 'fix'),
      'check': count((s) => s['change'] == 'check'),
      'needs_approval': count((s) => s['needs_approval'] == true),
      'guided': count((s) => s['can_auto'] == false),
      'secrets': [
        for (final s in steps)
          for (final n in (s as Map)['needs'] as List)
            if ('$n'.startsWith('secret:')) '$n'.substring(7),
      ],
    };
  }

  /// A new plan from [steps] (the computed ones by default), with [cause]; G3 opens on it.
  Map<String, dynamic> _newPlan(Map<String, dynamic> cause, {List<Map<String, dynamic>>? steps}) {
    final (t, src, why) = _isolation;
    final isolation = {'tier': t, 'source': src, 'reason': why};
    final list = steps ?? _steps();
    final blocked = _blocked(isolation, list);
    final g = assigning.gate;
    final id = plans.length + 1;
    final prev = _current;
    final p = {
      'env_plan': 1,
      'id': id,
      'parent': prev?['id'],
      'request': g?['request'],
      'assign_rev': g?['rev'],
      'plan_rev': g?['plan_rev'],
      'isolation': isolation,
      'steps': list,
      'unchanged': ['git 2.47.1 (system)', 'Hirfa core-agents 1.0.0 pinned'],
      'blocked': blocked,
      'options': _options(isolation, blocked),
      'needs_gate': true,
      'summary': _summary(list),
      'cause': cause,
      'warnings': <String>[],
      'created_unix': _now(),
    };
    plans.add(p);
    // Steps done in the last plan stay done: they are idempotent and checked again cheaply.
    final before = prev == null ? null : journals[prev['id']];
    journals[id] = {
      for (final s in list)
        s['id'] as String: before?[s['id']]?['state'] == 'done'
            ? {...before![s['id']]!}
            : {'id': s['id'], 'state': 'pending', 'attempts': 0, 'updated_unix': 0},
    };
    record('env.plan_created', {'plan': id, 'parent': prev?['id'], 'steps': list.length, 'cause': cause});
    gate = {
      'gate': 'G3',
      'request': p['request'] ?? '',
      'plan': id,
      'status': 'awaiting',
      'auto': false,
      'decisions': gate?['decisions'] ?? <Map<String, dynamic>>[],
    };
    record('gate.opened', {'gate': 'G3', 'request': p['request'], 'env_plan': id});
    return p;
  }

  /// The current plan waiting at G3, as if `env_plan` had run (G2 approved first).
  void seed() {
    assigning.gate?['status'] = 'approved';
    _newPlan({'kind': 'plan', 'by': 'user:local', 'summary': '9 to add, 4 to check'});
  }

  /// A plan approved at G3 whose apply stopped during `runtime:node` (the engine closed).
  void seedInterrupted() {
    seed();
    gate!['status'] = 'approved';
    final j = journals[_current!['id']]!;
    for (final id in ['workspace', 'git', 'scaffold', 'isolation']) {
      j[id] = {'id': id, 'state': 'done', 'attempts': 1, 'evidence': _evidence(id), 'updated_unix': _now()};
    }
    j['runtime:node'] = {
      'id': 'runtime:node',
      'state': 'running',
      'attempts': 1,
      'output_tail': 'Downloading node-v22.11.0-win-x64.zip (31.2 MB)… 64%',
      'updated_unix': _now(),
    };
  }

  String _evidence(String id) => switch (id) {
    'workspace' => 'C:\\Users\\me\\NasaqProjects\\shop is writable',
    'git' => 'on main at 3f2a9c1',
    'scaffold' => '6 folders',
    'isolation' => _isolation.$1 == 'container' ? 'devcontainer.json written, 2 volumes' : 'process tree guard on',
    'runtime:node' => 'v22.11.0 (managed)',
    'runtime:rust' => 'rustc 1.92.0 (system)',
    'hirfa:web-dev' => 'web-dev 1.2.0 sha256:9c1e…, packages ready',
    'connection:supabase' => 'tested: project shop-db answers',
    'mcp:supabase' => 'supabase-mcp 0.6.1: 14 tools',
    'service:postgres' => 'postgres 17.2 on :5432',
    'asas' => 'NASAQ.md, 3 placeholders',
    'readiness' => 'every requirement met or waived',
    'lock' => 'env.lock written; commit 8d04e7b',
    _ => 'ok',
  };

  Map<String, dynamic> _planMsg(Object? req, Map<String, dynamic>? p, {bool dryRun = false}) => {
    'type': 'env_plan',
    'req': req,
    'plan': p,
    'dry_run': dryRun,
    'gate': dryRun ? 'none' : (gate?['status'] ?? 'none'),
    'steps': p == null || dryRun ? <Map<String, dynamic>>[] : _journalList(p),
  };

  List<Map<String, dynamic>> _journalList(Map<String, dynamic> p) => [
    for (final s in p['steps'] as List)
      {
        for (final e in journals[p['id']]![(s as Map)['id']]!.entries)
          if (e.value != null) e.key: e.value,
      },
  ];

  Map<String, dynamic> _gateMsg(Object? req) {
    final p = _current;
    final g = gate;
    return {
      'type': 'env_gate',
      'req': req,
      'gate': 'G3',
      'request': g?['request'] ?? '',
      'plan': g?['plan'],
      'status': g?['status'] ?? 'none',
      'auto': g?['auto'] ?? false,
      'blocked': p?['blocked'] ?? <String>[],
      'options': p?['options'] ?? <Map<String, dynamic>>[],
      'needs_approval': [
        for (final s in p?['steps'] as List? ?? const [])
          if ((s as Map)['needs_approval'] == true) s['id'],
      ],
      'secrets': (p?['summary'] as Map?)?['secrets'] ?? <String>[],
      'isolation': p?['isolation'],
      'decisions': g?['decisions'] ?? <Map<String, dynamic>>[],
    };
  }

  Map<String, dynamic> get _detection => {
    'detection': 1,
    'os': family == 'windows'
        ? {'family': 'windows', 'version': '10.0.26300', 'arch': 'x86_64'}
        : {'family': 'linux', 'version': 'Ubuntu 24.04', 'arch': 'x86_64'},
    'tools': [
      {'id': 'git', 'found': true, 'version': '2.47.1', 'source': 'system', 'raw': 'git version 2.47.1'},
      {'id': 'uv', 'found': true, 'version': '0.9.2', 'source': 'managed', 'raw': 'uv 0.9.2'},
      {'id': 'python', 'found': true, 'version': '3.12.8', 'source': 'managed', 'raw': 'Python 3.12.8'},
      if (journals[_current?['id']]?['runtime:node']?['state'] == 'done')
        {'id': 'node', 'found': true, 'version': '22.11.0', 'source': 'managed', 'raw': 'v22.11.0'}
      else
        {'id': 'node', 'found': false, 'version': null, 'source': 'missing'},
      {'id': 'npm', 'found': false, 'version': null, 'source': 'missing'},
      if (installed.contains('rust')) ...[
        {'id': 'rustc', 'found': true, 'version': '1.92.0', 'source': 'system', 'raw': 'rustc 1.92.0'},
        {'id': 'cargo', 'found': true, 'version': '1.92.0', 'source': 'system', 'raw': 'cargo 1.92.0'},
      ] else ...[
        {'id': 'rustc', 'found': false, 'version': null, 'source': 'missing'},
        {'id': 'cargo', 'found': false, 'version': null, 'source': 'missing'},
      ],
      {'id': 'flutter', 'found': false, 'version': null, 'source': 'missing'},
      {'id': 'go', 'found': false, 'version': null, 'source': 'missing'},
      {'id': 'docker', 'found': docker, 'version': docker ? '29.1.0' : null, 'source': docker ? 'system' : 'missing'},
      {'id': 'podman', 'found': false, 'version': null, 'source': 'missing'},
    ],
    'containers': {
      'docker': docker
          ? {'found': true, 'version': '29.1.0', 'running': true, 'detail': 'server 29.1.0'}
          : {'found': false, 'version': null, 'running': false, 'detail': 'not installed'},
      'podman': {'found': false, 'version': null, 'running': false, 'detail': 'not installed'},
      'wsl': family == 'windows'
          ? {
              'applicable': true,
              'available': true,
              'version': 2,
              'distros': ['Ubuntu'],
            }
          : {'applicable': false, 'available': false, 'version': null, 'distros': <String>[]},
      'preferred': docker ? 'docker' : null,
    },
    'sandbox': family == 'windows' ? 'not_on_this_os' : 'enforced',
    'detected_unix': _now(),
  };

  Map<String, dynamic> _readinessMsg(Object? req, [Map<String, dynamic>? r]) {
    final rep = r ?? (reports.isEmpty ? null : reports.last);
    return {
      'type': 'readiness',
      'req': req,
      'report': rep,
      if (rep != null)
        'markdown': [
          '# Readiness ${rep['n']}',
          for (final i in rep['items'] as List) '- ${(i as Map)['requirement']}: ${i['status']} (${i['evidence']})',
        ].join('\n'),
    };
  }

  void _setState(int plan, String id, Map<String, dynamic> m) {
    journals[plan]![id] = {...journals[plan]![id]!, ...m, 'updated_unix': _now()};
  }

  /// An apply run from the first step that isn't done or skipped.
  Future<void> _apply(Object? req, {required bool diagnose}) async {
    _running = true;
    _stop = false;
    final run = 'run-init-${++_runs}';
    try {
      emit({'type': 'stage_started', 'run': run, 'stage': 'init'});
      final p = _current!;
      final id = p['id'] as int;
      final j = journals[id]!;
      void finish(String outcome, {String? error, List<String> questions = const [], String? applied}) {
        emit({
          'type': 'stage_finished',
          'run': run,
          'stage': 'init',
          'outcome': outcome,
          'artifacts': outcome == 'done'
              ? [
                  '.nasaq/env/env.toml',
                  '.nasaq/env/env.lock',
                  '.nasaq/env/reports/readiness-${reports.length.toString().padLeft(4, '0')}.md',
                ]
              : <String>[],
          'questions': questions,
          'error': ?error,
        });
        emit({
          'type': 'env_applied',
          'req': req,
          'run': run,
          'plan': id,
          'outcome': applied ?? outcome,
          'steps': _journalList(p),
          'ready': outcome == 'done',
        });
      }

      if (gate?['status'] != 'approved') {
        finish('needs_input', questions: ['G3']);
        return;
      }
      final steps = (p['steps'] as List).cast<Map<String, dynamic>>();
      var first = true;
      for (final (i, s) in steps.indexed) {
        final sid = s['id'] as String;
        final st = j[sid]!;
        if (st['state'] == 'done' || st['state'] == 'skipped') continue;
        if (_stop) {
          _stop = false;
          record('env.stopped', {'plan': id, 'before': sid});
          finish(
            'needs_input',
            questions: ['Setup was stopped before `$sid`. Start it again to continue from there.'],
            applied: 'stopped',
          );
          return;
        }
        final attempt = (st['attempts'] as int? ?? 0) + 1;
        emit({
          'type': 'stage_progress',
          'run': run,
          'stage': 'init',
          'step': i + 1,
          'total': steps.length,
          'message': s['title'],
        });
        _setState(id, sid, {'state': 'running', 'attempts': attempt, 'error': null, 'diagnosis': null, 'ask': null});
        emit({
          'type': 'env_step',
          'run': run,
          'plan': id,
          'step': sid,
          'kind': s['kind'],
          'state': 'running',
          'attempt': attempt,
          'message': s['title'],
        });
        record('env.step.started', {'plan': id, 'step': sid, 'kind': s['kind'], 'attempt': attempt});
        if (first && runGate != null) await runGate!.future;
        first = false;
        if (sid == 'runtime:node') {
          const tail = 'Downloading node-v22.11.0-win-x64.zip (31.2 MB)… 64%';
          _setState(id, sid, {'output_tail': tail});
          emit({
            'type': 'env_step',
            'run': run,
            'plan': id,
            'step': sid,
            'kind': s['kind'],
            'state': 'running',
            'attempt': attempt,
            'message': 'Downloading the official build',
            'output_tail': tail,
          });
        }
        if (stepDelay > Duration.zero) await Future<void>.delayed(stepDelay);
        final Map<String, dynamic> end;
        if (failOnce.contains(sid) && attempt == 1) {
          end = {
            'state': 'failed',
            'error': 'SHA-256 mismatch for node-v22.11.0-win-x64.zip: the download was cut short',
            'output_tail': 'Downloading node-v22.11.0-win-x64.zip (31.2 MB)… 100%\nexpected 8e5a…c1d0\nfound    02b7…9f4e\nerror: checksum mismatch',
            if (diagnose && diagnoses)
              'diagnosis': {
                'cause': 'The download stopped early, so its checksum is wrong (a proxy or a dropped connection).',
                'fix': 'Retry the step; if it fails again, check the proxy or install Node 22 yourself.',
                'commands': [
                  {'os': 'windows', 'command': 'winget install -e --id OpenJS.NodeJS.LTS'},
                  {
                    'os': 'linux',
                    'command': 'curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash - && sudo apt install -y nodejs',
                  },
                ],
                'retry': true,
                'confidence': 'medium',
                'model': 'anthropic:claude-sonnet-5-5',
                'cost_usd': 0.004,
              },
          };
        } else if (sid == 'runtime:rust' && !installed.contains('rust')) {
          end = {
            'state': 'needs_input',
            'ask': {'text': 'Install Rust with rustup, then retry this step.', 'guide': _rustGuide},
          };
        } else if (sid.startsWith('connection:') && !hasSecret(sid.substring(11))) {
          end = {
            'state': 'needs_input',
            'ask': {'text': 'Enter the Supabase key in Connections: it goes to the OS keychain.'},
          };
        } else if ((s['needs'] as List).contains('docker') && !docker) {
          end = {'state': 'failed', 'error': 'Docker isn\'t running (docker info: cannot connect to the daemon)'};
        } else {
          end = {'state': 'done', 'evidence': _evidence(sid)};
        }
        _setState(id, sid, end);
        emit({
          'type': 'env_step',
          'run': run,
          'plan': id,
          'step': sid,
          'kind': s['kind'],
          'attempt': attempt,
          'message': '',
          ...end,
        });
        record('env.step.${end['state']}', {
          'plan': id,
          'step': sid,
          'kind': s['kind'],
          'attempt': attempt,
          'evidence': ?end['evidence'],
          'error': ?end['error'],
        });
        if (end['diagnosis'] != null) {
          record('env.diagnosed', {'step': sid, 'model': 'anthropic:claude-sonnet-5-5', 'cost_usd': 0.004});
        }
        if (end['state'] == 'failed') {
          finish('failed', error: '$sid: ${end['error']}');
          return;
        }
        if (end['state'] == 'needs_input') {
          finish('needs_input', questions: ['$sid: ${(end['ask'] as Map)['text']}']);
          return;
        }
      }
      final n = reports.length + 1;
      final report = {
        'readiness': 1,
        'n': n,
        'plan': id,
        'request': p['request'],
        'ready': true,
        'items': [
          for (final s in steps)
            if (const {'runtime', 'tool', 'hirfa', 'connection', 'mcp', 'service', 'isolation'}.contains(s['kind']))
              {
                'requirement': s['id'],
                'want': ?(s['target'] as Map?)?['want'],
                'status': j[s['id']]!['state'] == 'skipped' ? 'waived' : 'ok',
                'evidence': j[s['id']]!['state'] == 'skipped'
                    ? 'skipped: "${j[s['id']]!['reason']}" (user:local)'
                    : j[s['id']]!['evidence'] ?? 'ok',
              },
        ],
        'path': '.nasaq/env/reports/readiness-${n.toString().padLeft(4, '0')}.md',
        'created_unix': _now(),
      };
      reports.add(report);
      locked = true;
      record('env.lock_written', {'plan': id});
      record('env.readiness', {'n': n, 'ready': true});
      finish('done');
      emit(_readinessMsg(req, report));
    } finally {
      _running = false;
    }
  }

  /// The engine's answer to environment command [cmd], or null when it isn't one.
  Map<String, dynamic>? answer(String cmd, Map<String, Object?> fields, Object? req) {
    const cmds = {
      'env_detect',
      'env_plan',
      'get_env_plan',
      'get_env_gate',
      'decide_env_gate',
      'env_apply',
      'env_stop',
      'retry_env_step',
      'skip_env_step',
      'get_readiness',
      'get_env',
      'set_isolation',
      'env_drift',
    };
    if (!cmds.contains(cmd)) return null;
    final f = fields;
    last[cmd] = f;
    final cur = _current;
    switch (cmd) {
      case 'env_detect':
        record('env.detected', const {});
        return {'type': 'env_detection', 'req': req, 'detection': _detection};
      case 'env_plan':
        // With no MIMAR+ the plan comes from env.toml; one that G2 hasn't approved blocks it.
        final g2 = assigning.gate;
        if (g2 != null && g2['status'] != 'approved') {
          return _error(req, 'G2 hasn\'t approved MIMAR+ rev ${assigning.currentRev ?? '?'} yet');
        }
        if (f['dry_run'] == true) {
          final (t, src, why) = _isolation;
          final isolation = {'tier': t, 'source': src, 'reason': why};
          final steps = _steps();
          final blocked = _blocked(isolation, steps);
          return _planMsg(req, {
            'env_plan': 1,
            'id': (cur?['id'] as int? ?? 0) + 1,
            'isolation': isolation,
            'steps': steps,
            'blocked': blocked,
            'options': _options(isolation, blocked),
            'summary': _summary(steps),
          }, dryRun: true);
        }
        final steps = _steps();
        final (t, _, _) = _isolation;
        final same =
            cur != null &&
            (cur['isolation'] as Map)['tier'] == t &&
            (cur['steps'] as List).map((s) => (s as Map)['id']).join(',') == steps.map((s) => s['id']).join(',') &&
            (cur['blocked'] as List).length == _blocked(cur['isolation'] as Map<String, dynamic>, steps).length &&
            gate?['status'] != 'cancelled';
        final p = same ? cur : _newPlan({'kind': 'plan', 'by': 'user:local', 'summary': 'planned from MIMAR+'});
        Future(() => emit(_gateMsg(req)));
        return _planMsg(req, p);
      case 'get_env_plan':
        final id = f['id'] as int?;
        final p = id == null ? cur : plans.where((x) => x['id'] == id).firstOrNull;
        if (id != null && p == null) return _error(req, 'no environment plan $id');
        return _planMsg(req, p);
      case 'get_env_gate':
        return _gateMsg(req);
      case 'decide_env_gate':
        final request = '${gate?['request'] ?? ''}';
        if (agentDecider) {
          return _error(req, 'agent:ci-bot submitted $request, so it cannot decide G3 on it', 'not_allowed');
        }
        final g = gate;
        if (g == null || cur == null || g['status'] != 'awaiting') return _error(req, 'G3 is not waiting');
        if (f['plan'] != null && f['plan'] != cur['id']) {
          return _error(req, 'environment plan ${f['plan']} is no longer current (now ${cur['id']})', 'conflict');
        }
        final decision = '${f['decision']}';
        if (decision == 'send_back' && '${f['comment'] ?? ''}'.isEmpty) {
          return _error(req, '`send_back` needs a comment');
        }
        var p = cur;
        if (decision == 'approve_with_edits') {
          final remove = {...((f['edits'] as Map?)?['remove'] as List? ?? const []).map((e) => '$e')};
          if (remove.isEmpty) return _error(req, '`approve_with_edits` needs edits.remove');
          if (remove.contains('readiness') || remove.contains('lock')) {
            return _error(req, 'readiness and lock can\'t be left out', 'not_allowed');
          }
          final kept = [
            for (final s in (cur['steps'] as List).cast<Map<String, dynamic>>())
              if (!remove.contains(s['id'])) s,
          ];
          p = _newPlan({
            'kind': 'gate_edit',
            'by': 'user:local',
            'summary': 'left out ${remove.join(', ')}',
          }, steps: kept);
        }
        if ((decision == 'approve' || decision == 'approve_with_edits') && (p['blocked'] as List).isNotEmpty) {
          return _error(req, 'G3 can\'t be approved: ${(p['blocked'] as List).join('; ')}', 'not_allowed');
        }
        final gg = gate!;
        gg['status'] = switch (decision) {
          'approve' || 'approve_with_edits' => 'approved',
          'send_back' => 'sent_back',
          _ => 'cancelled',
        };
        (gg['decisions'] as List).add({
          'decision': decision,
          'rev': p['id'],
          'by': 'user:local',
          'comment': f['comment'] ?? '',
          'unix': _now(),
        });
        record('gate.decided', {
          'gate': 'G3',
          'request': request,
          'env_plan': p['id'],
          'decision': decision,
          'by': 'user:local',
          'comment': f['comment'] ?? '',
        });
        return _gateMsg(req);
      case 'env_apply' || 'retry_env_step':
        if (cur == null) return _error(req, 'there is no environment plan yet: plan it first');
        if (_running) return _error(req, 'the environment is already being set up', 'busy');
        if (cmd == 'retry_env_step') {
          final sid = '${f['step']}';
          final st = journals[cur['id']]![sid];
          if (st == null) return _error(req, 'no step `$sid` in plan ${cur['id']}');
          if (!const {'failed', 'needs_input', 'skipped', 'running'}.contains(st['state'])) {
            return _error(req, '`$sid` is ${st['state']}: only a failed, waiting or skipped step is retried');
          }
          _setState(cur['id'] as int, sid, {'state': 'pending', 'reason': null});
        }
        _running = true;
        Future(() => _apply(req, diagnose: f['diagnose'] != false));
        return {'type': 'ok', 'req': req, 'run': 'run-init-${_runs + 1}'};
      case 'env_stop':
        _stop = true;
        return {'type': 'ok', 'req': req, 'stopping': _running};
      case 'skip_env_step':
        if (cur == null) return _error(req, 'there is no environment plan yet');
        final sid = '${f['step']}';
        final reason = '${f['reason'] ?? ''}'.trim();
        final st = journals[cur['id']]![sid];
        if (st == null) return _error(req, 'no step `$sid` in plan ${cur['id']}');
        if (reason.isEmpty) return _error(req, '`skip_env_step` needs a reason');
        if (const {'workspace', 'readiness', 'lock'}.contains(sid)) {
          return _error(req, '`$sid` can\'t be skipped', 'not_allowed');
        }
        if (st['state'] == 'done') return _error(req, '`$sid` is done: a done step can\'t be skipped', 'not_allowed');
        _setState(cur['id'] as int, sid, {'state': 'skipped', 'reason': reason, 'error': null, 'ask': null});
        record('env.step.skipped', {'plan': cur['id'], 'step': sid, 'reason': reason});
        return _planMsg(req, cur);
      case 'get_readiness':
        final n = f['n'] as int?;
        final r = n == null ? null : reports.where((x) => x['n'] == n).firstOrNull;
        if (n != null && r == null) return _error(req, 'no readiness report $n');
        return _readinessMsg(req, r);
      case 'get_env':
        final (t, _, _) = _isolation;
        final toml = [
          '[isolation]',
          'tier = "$t"',
          '',
          '[runtimes]',
          'node = "22"',
          'rust = "1.92"',
          '',
          '[hiraf]',
          'web-dev = "1.2"',
          '',
          '[connections]',
          'supabase = {}',
          '',
          '[services.postgres]',
          'image = "postgres:17"',
          'ports = [5432]',
        ].join('\n');
        final lock = locked
            ? '[runtimes.node]\nversion = "22.11.0"\nsource = "managed"\n\n[hiraf.web-dev]\nversion = "1.2.0"\nsha256 = "9c1e…"\n\n[readiness]\nready = true\n'
            : '';
        return {
          'type': 'env_files',
          'req': req,
          'env_toml': {'path': '.nasaq/env/env.toml', 'text': toml, 'exists': true},
          'env_lock': {'path': '.nasaq/env/env.lock', 'text': lock, 'exists': locked},
          'desired': {
            'isolation': {'tier': t},
            'runtimes': {'node': '22', 'rust': '1.92'},
          },
          'lock': locked
              ? {
                  'runtimes': {
                    'node': {'version': '22.11.0', 'source': 'managed'},
                  },
                }
              : null,
          'container': {
            'path': '.nasaq/env/container/devcontainer.json',
            'text': t == 'container'
                ? '{\n  "name": "shop",\n  "image": "mcr.microsoft.com/devcontainers/base"\n}'
                : '',
            'exists': t == 'container',
          },
        };
      case 'set_isolation':
        final to = '${f['tier']}';
        if (to != 'host' && to != 'container') return _error(req, '`$to`: use host or container');
        final (from, _, _) = _isolation;
        if (to == 'host' && from == 'container' && planRaises && f['confirm'] != true) {
          return _error(
            req,
            'MIMAR+ asks for a container; lowering isolation to the host tier needs confirm: true',
            'not_allowed',
          );
        }
        tier = to;
        tierSource = 'user';
        record('env.isolation_changed', {'from': from, 'to': to, 'by': 'user:local'});
        return {'type': 'ok', 'req': req, 'from': from};
      case 'env_drift':
        return {'type': 'env_drift', 'req': req, 'ok': true, 'locked': locked, 'items': <Map<String, dynamic>>[]};
    }
    return null;
  }
}
