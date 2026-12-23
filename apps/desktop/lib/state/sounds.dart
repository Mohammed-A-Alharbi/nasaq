import 'dart:async';

import 'package:flutter/foundation.dart';

import '../engine/engine_link.dart';
import '../engine/protocol.dart';

/// The interaction sounds the app asks the engine to play with `{"cmd":"sound"}`. The engine
/// plays them (and honours the `sound` setting); the app only says which and when. Run sounds
/// (gates, budget, a merged brick, a run's end) are played by the run host, never here.
class Sounds {
  Sounds({DateTime Function()? now}) : _now = now ?? DateTime.now;

  /// The ids the engine knows.
  static const ids = {
    'accept',
    'agent_done',
    'agent_start',
    'app_open',
    'approval_needed',
    'checkpoint',
    'click',
    'discard',
    'error',
    'key_connected',
    'rewind',
    'run_complete',
    'send',
    'toggle_off',
    'toggle_on',
    'warning',
  };

  /// The same sound isn't played again within this long.
  static const gap = Duration(milliseconds: 300);

  /// A chat reply plays `agent_done` only when its turn took at least this long.
  static const slowTurn = Duration(seconds: 8);

  final DateTime Function() _now;
  final _last = <String, DateTime>{};
  bool _opened = false;

  /// Asks [link]'s engine to play [name]. Unknown ids, a missing engine and a repeat within [gap]
  /// play nothing; the reply (including an older engine's error) is ignored.
  void play(EngineLink? link, String? name) {
    if (link == null || name == null || !ids.contains(name)) return;
    final now = _now();
    final last = _last[name];
    if (last != null && now.difference(last) < gap) return;
    _last[name] = now;
    unawaited(_send(link, name));
  }

  /// Plays `app_open` the first time any engine of the app is ready.
  void appOpened(EngineLink? link) {
    if (_opened || link == null) return;
    _opened = true;
    play(link, 'app_open');
  }

  Future<void> _send(EngineLink link, String name) async {
    try {
      await link.request(EngineCommand.sound(name), timeout: const Duration(seconds: 5));
    } on Object catch (e) {
      debugPrint('Sound $name not played: $e');
    }
  }
}

/// The sound a person's command plays: `send` for a message or a request, `accept` or `discard`
/// for a permission, a gate or a review decided in the app; null for any other command.
String? soundForCommand(EngineCommand c) {
  final d = c.fields['decision'];
  return switch (c.cmd) {
    'send' || 'submit_task' => 'send',
    'approve' || 'approve_build_step' => d == 'deny' ? 'discard' : 'accept',
    'approve_source_read' || 'accept_plan_proposal' => 'accept',
    'reject_plan_proposal' || 'send_back_brick' => 'discard',
    'decide_plan_gate' ||
    'decide_assign_gate' ||
    'decide_env_gate' ||
    'decide_brick_gate' ||
    'decide_adopt' ||
    'decide_delivery' => switch (d) {
      'approve' || 'approve_with_edits' || 'pr' || 'merge' => 'accept',
      'send_back' || 'cancel' || 'reject' => 'discard',
      _ => null,
    },
    _ => null,
  };
}

/// The sound a finished chat turn plays: `error` when it failed, `agent_done` when it completed
/// after at least [Sounds.slowTurn]; null otherwise (a quick reply, or stopped).
String? soundForFinished(RequestFinished m) => switch (m.outcome) {
  'completed' => m.ms >= Sounds.slowTurn.inMilliseconds ? 'agent_done' : null,
  'stopped' => null,
  _ => 'error',
};
