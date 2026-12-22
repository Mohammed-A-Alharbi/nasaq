// Hardening (M11; execution.md §7, §8, ADR 0027, ADR 0028): the tier a brick's attempt runs in
// (its container, or the host and why) with its egress policy, a waves run's cycle across UTC days,
// the notices a run sends when it needs a person, the guard's records, and the run's costs (cost
// per done brick, prompt-cache use). engine-protocol.md, "Hardening" and "Execution". Parsing is
// tolerant like the rest of the protocol: unknown fields are ignored and missing ones fall back to
// empty values.

part of 'protocol.dart';

/// The kinds of `run_notice`, in the order the protocol lists them; also the kinds the `notify`
/// setting can pick.
const noticeKinds = [
  'gate',
  'review',
  'approval',
  'budget',
  'blocked',
  'paused',
  'review_day',
  'delivery',
  'finished',
  'failed',
];

// ---- The container tier ----

/// The network a brick's container gets: what the project asks for ([wanted] `none`, `open` or
/// `allow`), what was [applied], the host names of an allow-list, and why the two differ.
final class IsolationEgress {
  const IsolationEgress({this.wanted = '', this.applied = '', this.allow = const [], this.reason});
  factory IsolationEgress.fromJson(Map<String, dynamic>? j) => j == null
      ? const IsolationEgress()
      : IsolationEgress(
          wanted: _str(j, 'wanted'),
          applied: _str(j, 'applied'),
          allow: _textList(j['allow']),
          reason: _optText(j, 'reason'),
        );
  final String wanted, applied;
  final List<String> allow;
  final String? reason;

  /// The network is off.
  bool get off => applied == 'none';

  /// What was applied is narrower or wider than what was asked for.
  bool get differs => wanted.isNotEmpty && applied.isNotEmpty && wanted != applied;
}

/// Where one attempt of a brick runs: [tier] `container` or `host`, the tier in force for the
/// project ([wanted]), the container [engine] (`docker`, `podman`) and [image], the project path
/// inside it, its egress, the secrets passed in (names only), and why a container attempt runs on
/// the host ([fallback]).
final class BrickIsolation {
  const BrickIsolation({
    this.tier = '',
    this.wanted = '',
    this.engine,
    this.image,
    this.workspace,
    this.egress = const IsolationEgress(),
    this.secrets = const [],
    this.fallback,
    this.attempt = 0,
    this.unix = 0,
  });
  factory BrickIsolation.fromJson(Map<String, dynamic> j) => BrickIsolation(
    tier: _str(j, 'tier'),
    wanted: _str(j, 'wanted'),
    engine: _optText(j, 'engine'),
    image: _optText(j, 'image'),
    workspace: _optText(j, 'workspace'),
    egress: IsolationEgress.fromJson(_objectOrNull(j, 'egress')),
    secrets: _textList(j['secrets']),
    fallback: _optText(j, 'fallback'),
    attempt: _int(j, 'attempt'),
    unix: _int(j, 'unix'),
  );

  /// An isolation from [v], or null when it isn't an object.
  static BrickIsolation? parse(Object? v) => v is Map ? BrickIsolation.fromJson(v.cast<String, dynamic>()) : null;

  final String tier, wanted;
  final String? engine, image, workspace;
  final IsolationEgress egress;
  final List<String> secrets;
  final String? fallback;
  final int attempt, unix;

  /// The attempt runs in the project's container.
  bool get container => tier == 'container';

  /// The project wanted the container tier and the attempt runs on the host.
  bool get fellBack => fallback != null || (tier == 'host' && wanted == 'container');
}

// ---- Runs across days ----

/// A waves run's cycle across UTC days: [state] `active` or `next_day` (it waits for the next UTC
/// day's review minutes), the UTC [day] it last worked on, the days it worked on, when the next day
/// starts, the bricks waiting for review time, and when the state was entered.
final class RunCycle {
  const RunCycle({
    this.state = 'active',
    this.day = '',
    this.days = 0,
    this.resumeUnix,
    this.held = const [],
    this.sinceUnix,
  });
  factory RunCycle.fromJson(Map<String, dynamic> j) => RunCycle(
    state: _str(j, 'state', 'active'),
    day: _str(j, 'day'),
    days: _int(j, 'days'),
    resumeUnix: _optInt(j, 'resume_unix'),
    held: _textList(j['held']),
    sinceUnix: _optInt(j, 'since_unix'),
  );

  /// A cycle from [v], or null (a single run has none).
  static RunCycle? parse(Object? v) => v is Map ? RunCycle.fromJson(v.cast<String, dynamic>()) : null;

  final String state, day;
  final int days;
  final int? resumeUnix;
  final List<String> held;
  final int? sinceUnix;

  /// The run waits for the next UTC day.
  bool get nextDay => state == 'next_day';
}

// ---- Costs ----

/// Prompt-cache use of the calls whose provider reported it: their input tokens, how many of those
/// were read from or written to the cache, and how many calls.
final class CacheUse {
  const CacheUse({this.inputTokens = 0, this.readTokens = 0, this.writeTokens = 0, this.calls = 0});
  factory CacheUse.fromJson(Map<String, dynamic> j) => CacheUse(
    inputTokens: _int(j, 'input_tokens'),
    readTokens: _int(j, 'read_tokens'),
    writeTokens: _int(j, 'write_tokens'),
    calls: _int(j, 'calls'),
  );

  /// Cache use from [v], or null: no provider reported cache counts (unknown, not zero).
  static CacheUse? parse(Object? v) => v is Map ? CacheUse.fromJson(v.cast<String, dynamic>()) : null;

  final int inputTokens, readTokens, writeTokens, calls;

  /// The share of input read from the cache, 0 to 1; null with no input counted.
  double? get hitRatio => inputTokens <= 0 ? null : (readTokens / inputTokens).clamp(0.0, 1.0);
}

/// What a run's work cost (`costs`, recomputed on every save): bricks done, the run's total, what
/// the done bricks cost themselves, the cost per done brick (failed attempts included), tokens,
/// the builders' prompt-cache use and its hit ratio, and whether a call had no known price.
final class RunCosts {
  const RunCosts({
    this.doneBricks = 0,
    this.totalUsd,
    this.doneUsd,
    this.perDoneBrickUsd,
    this.inputTokens = 0,
    this.outputTokens = 0,
    this.cache,
    this.cacheHitRatio,
    this.unpriced = false,
  });
  factory RunCosts.fromJson(Map<String, dynamic> j) => RunCosts(
    doneBricks: _int(j, 'done_bricks'),
    totalUsd: _optDouble(j, 'total_usd'),
    doneUsd: _optDouble(j, 'done_usd'),
    perDoneBrickUsd: _optDouble(j, 'per_done_brick_usd'),
    inputTokens: _int(j, 'input_tokens'),
    outputTokens: _int(j, 'output_tokens'),
    cache: CacheUse.parse(j['cache']),
    cacheHitRatio: _optDouble(j, 'cache_hit_ratio'),
    unpriced: _bool(j, 'unpriced'),
  );

  /// Costs from [v], or null from an engine before M11.
  static RunCosts? parse(Object? v) => v is Map ? RunCosts.fromJson(v.cast<String, dynamic>()) : null;

  final int doneBricks;
  final double? totalUsd, doneUsd;

  /// Null before the first brick is done.
  final double? perDoneBrickUsd;
  final int inputTokens, outputTokens;
  final CacheUse? cache;
  final double? cacheHitRatio;
  final bool unpriced;

  /// The hit ratio as sent, else worked out from [cache]; null when no provider reported it.
  double? get hitRatio => cacheHitRatio ?? cache?.hitRatio;
}

// ---- The guard ----

/// One entry of the guard's record (ADR 0027): [kind] `denied` (a policy rule), `refused`,
/// `approved` / `declined` (a person was asked), `injection` (the output held instructions to an
/// agent, marked as data) or `redacted` (a secret was hidden from the model); the tool, the call's
/// path or command (redacted), and what happened.
final class GuardRecord {
  const GuardRecord({this.attempt = 0, this.kind = '', this.tool = '', this.subject = '', this.detail = ''});

  /// A guard record names its kind `guard`, in a build step and in the evidence; packs written
  /// before M11 settled it used `kind`, which is read when `guard` is missing.
  factory GuardRecord.fromJson(Map<String, dynamic> j) {
    final guard = _str(j, 'guard');
    final old = _str(j, 'kind');
    return GuardRecord(
      attempt: _int(j, 'attempt'),
      kind: guard.isNotEmpty || old == 'guard' ? guard : old,
      tool: _str(j, 'tool'),
      subject: _str(j, 'subject'),
      detail: _str(j, 'detail'),
    );
  }
  final int attempt;
  final String kind, tool, subject, detail;

  /// A call was stopped: by a rule, the tool layer or a person.
  bool get stopped => kind == 'denied' || kind == 'refused' || kind == 'declined';
}

// ---- Notifications ----

/// A run needs a person: [kind] (see [noticeKinds]), the brick (null for the run), the [source]
/// message type that caused it, an English title and body written for the OS, when, and what
/// became of the OS notification ([os] `shown`, `off` or `unavailable`). [id] is stable.
final class RunNotice {
  const RunNotice({
    this.id = '',
    this.source = '',
    this.run = '',
    this.brick,
    this.kind = '',
    this.title = '',
    this.body = '',
    this.unix = 0,
    this.os = '',
  });
  factory RunNotice.fromJson(Map<String, dynamic> j) => RunNotice(
    id: _str(j, 'id'),
    source: _str(j, 'source'),
    run: _str(j, 'run'),
    brick: _optText(j, 'brick'),
    kind: _str(j, 'kind'),
    title: _str(j, 'title'),
    body: _str(j, 'body'),
    unix: _int(j, 'unix'),
    os: _str(j, 'os'),
  );
  final String id, source, run;
  final String? brick;
  final String kind, title, body;
  final int unix;
  final String os;

  /// A `failed` notice is of the run's delivery (`conflict` or `failed`), not of the run itself.
  bool get ofDelivery => source == 'delivery';

  /// What a replayed live log sends again: the engine's [id], or (without one) the notice itself.
  String get identity => id.isNotEmpty ? id : '$run|${brick ?? ''}|$kind|$unix|$title';
}

// ---- Messages ----

/// An attempt of [brick] is about to start in [isolation]'s tier (waves: in the live log).
final class BrickIsolationMessage extends EngineMessage {
  const BrickIsolationMessage({
    this.run = '',
    required this.brick,
    this.attempt = 0,
    required this.isolation,
    this.liveSeq,
  });
  final String run, brick;
  final int attempt;
  final BrickIsolation isolation;
  final int? liveSeq;
}

/// A run needs a person (waves: in the live log).
final class RunNoticeMessage extends EngineMessage {
  const RunNoticeMessage({required this.notice, this.liveSeq});
  final RunNotice notice;
  final int? liveSeq;
  String get run => notice.run;
}

/// Parses the hardening message [type], or returns null when it isn't one.
EngineMessage? _hardeningMessage(String type, Map<String, dynamic> j) => switch (type) {
  'brick_isolation' => BrickIsolationMessage(
    run: _str(j, 'run'),
    brick: _str(j, 'brick'),
    attempt: _int(j, 'attempt'),
    isolation: j['isolation'] is Map
        ? BrickIsolation.fromJson(_object(j, 'isolation'))
        : BrickIsolation(attempt: _int(j, 'attempt')),
    liveSeq: _liveSeq(j),
  ),
  'run_notice' => RunNoticeMessage(notice: RunNotice.fromJson(j), liveSeq: _liveSeq(j)),
  _ => null,
};
