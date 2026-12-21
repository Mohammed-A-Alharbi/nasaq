import 'dart:convert';

import 'package:flutter/material.dart';

import '../../brand/nasaq_theme.dart';
import '../../engine/protocol.dart';
import '../../state/workspace_session.dart';
import '../context.dart';
import '../widgets/mark.dart';
import '../widgets/markdown.dart';
import '../widgets/nasaq_icon.dart';
import 'page.dart';

/// The roles (pipeline.md §15.1): one card per role from `list_roles` with the model it is set to
/// and the one it uses now, the routes from `list_routes`, and a run panel for each role that can
/// run. Changes go to the engine (`set_role`, `set_route`), which checks and writes them; the view
/// then lists roles and routes again.
class RolesView extends StatefulWidget {
  const RolesView({super.key, required this.session});
  final WorkspaceSession session;

  @override
  State<RolesView> createState() => _RolesViewState();
}

/// The scopes a change is saved in.
const scopeProject = 'project', scopeGlobal = 'global';

class _RolesViewState extends State<RolesView> {
  String _scope = scopeGlobal;

  /// The engine's answer to the last change of each role and route, shown under it.
  final _roleErrors = <String, String>{};
  final _routeErrors = <String, String>{};

  WorkspaceSession get session => widget.session;

  Future<void> _setRole(String role, String? binding) async {
    setState(() => _roleErrors.remove(role));
    final err = await session.setRole(role, binding, scope: _scope);
    if (mounted && err != null) setState(() => _roleErrors[role] = err);
  }

  String? _strategyError;

  Future<void> _setStrategy(String strategy) async {
    setState(() => _strategyError = null);
    final err = await session.setRouteStrategy(strategy, scope: _scope);
    if (mounted && err != null) setState(() => _strategyError = err);
  }

  Future<void> _setRoute(String route, String? binding) async {
    setState(() => _routeErrors.remove(route));
    final err = await session.setRoute(route, binding, scope: _scope);
    if (mounted && err != null) setState(() => _routeErrors[route] = err);
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final roles = session.roles;
    final routes = session.routes ?? const <RouteInfo>[];
    return Align(
      alignment: AlignmentDirectional.topStart,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 900),
        child: WorkspacePage(
          title: s.roles,
          lead: s.rolesLead,
          children: [
            Wrap(
              spacing: NasaqSpace.s3,
              runSpacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Text(s.saveChangesFor, style: context.text.labelMedium?.copyWith(color: t.textMuted)),
                SegmentedButton<String>(
                  key: const ValueKey('role-scope'),
                  showSelectedIcon: false,
                  segments: [
                    ButtonSegment(value: scopeGlobal, label: Text(s.scopeGlobal)),
                    ButtonSegment(value: scopeProject, label: Text(s.scopeProject)),
                  ],
                  selected: {_scope},
                  onSelectionChanged: (v) => setState(() => _scope = v.first),
                ),
              ],
            ),
            const SizedBox(height: NasaqSpace.s6),
            if (roles == null)
              const Center(child: NasaqMark(size: 36, loading: true))
            else if (roles.isEmpty)
              Text(s.noRoles, style: context.text.bodySmall)
            else
              for (final r in roles)
                Padding(
                  padding: const EdgeInsets.only(bottom: NasaqSpace.s3),
                  child: _RoleCard(
                    role: r,
                    session: session,
                    error: _roleErrors[r.id],
                    onPick: (b) => _setRole(r.id, b),
                  ),
                ),
            const SizedBox(height: NasaqSpace.s6),
            Text(s.routes, style: context.text.titleMedium),
            const SizedBox(height: NasaqSpace.s1),
            InlineCodeText(s.routesLead, style: context.text.bodySmall),
            const SizedBox(height: NasaqSpace.s1),
            Text(s.routeStrategyLead, style: context.text.bodySmall),
            const SizedBox(height: NasaqSpace.s3),
            Wrap(
              spacing: NasaqSpace.s3,
              runSpacing: NasaqSpace.s2,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Text(s.routeStrategy, style: context.text.labelMedium?.copyWith(color: t.textMuted)),
                SegmentedButton<String>(
                  key: const ValueKey('route-strategy'),
                  showSelectedIcon: false,
                  segments: [
                    for (final v in const ['quality', 'cost', 'local', 'off'])
                      ButtonSegment(value: v, label: Text(s.strategyLabel(v))),
                  ],
                  selected: {routes.firstOrNull?.strategy ?? 'quality'},
                  onSelectionChanged: (v) => _setStrategy(v.first),
                ),
              ],
            ),
            if (_strategyError != null) _Notice(_strategyError!, danger: true, key: const ValueKey('strategy-error')),
            const SizedBox(height: NasaqSpace.s3),
            Card(
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s4, vertical: NasaqSpace.s2),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (final (i, r) in routes.indexed) ...[
                      if (i > 0) Divider(height: 1, color: t.border),
                      _RouteRow(
                        route: r,
                        session: session,
                        error: _routeErrors[r.route],
                        onPick: (b) => _setRoute(r.route, b),
                      ),
                    ],
                  ],
                ),
              ),
            ),
            for (final r in roles ?? const <RoleInfo>[])
              if (r.available)
                Padding(
                  padding: const EdgeInsets.only(top: NasaqSpace.s8),
                  child: _RunPanel(key: ValueKey('run-${r.id}'), role: r, session: session),
                ),
          ],
        ),
      ),
    );
  }
}

/// A small rounded label.
class _Pill extends StatelessWidget {
  const _Pill(this.label, {required this.bg, required this.fg});
  final String label;
  final Color bg, fg;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: NasaqSpace.s2, vertical: 1),
    decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(NasaqRadius.pill)),
    child: Text(label, style: context.text.labelSmall?.copyWith(color: fg)),
  );
}

/// Where a binding is set, as a pill.
class _SourcePill extends StatelessWidget {
  const _SourcePill(this.source);
  final String source;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final set = source == scopeProject || source == scopeGlobal;
    return _Pill(
      context.s.sourceLabel(source),
      bg: set ? t.primarySoft : t.raised,
      fg: set ? t.onPrimarySoft : t.textMuted,
    );
  }
}

/// A line with an icon in a feedback colour: a skipped choice, or an error.
class _Notice extends StatelessWidget {
  const _Notice(this.text, {required this.danger, super.key});
  final String text;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final color = danger ? t.danger : t.warning;
    return Padding(
      padding: const EdgeInsets.only(top: NasaqSpace.s1),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: NasaqIcon(danger ? 'error' : 'warning', size: 14, color: color),
          ),
          const SizedBox(width: NasaqSpace.s2),
          Expanded(
            child: InlineCodeText(text, style: context.text.bodySmall?.copyWith(color: color)),
          ),
        ],
      ),
    );
  }
}

/// A label and its value, in one row.
class _Field extends StatelessWidget {
  const _Field(this.label, this.value);
  final String label;
  final Widget value;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: NasaqSpace.s2),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          width: 96,
          child: Text(label, style: context.text.labelMedium?.copyWith(color: context.tokens.textSubtle)),
        ),
        Expanded(child: value),
      ],
    ),
  );
}

class _RoleCard extends StatelessWidget {
  const _RoleCard({required this.role, required this.session, required this.error, required this.onPick});
  final RoleInfo role;
  final WorkspaceSession session;
  final String? error;
  final ValueChanged<String?> onPick;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final r = role.resolved;
    return Card(
      key: ValueKey('role-${role.id}'),
      child: Padding(
        padding: const EdgeInsets.all(NasaqSpace.s4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: NasaqSpace.s2,
                        runSpacing: NasaqSpace.s1,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(role.name(s.isArabic), style: context.text.titleSmall),
                          MonoText(role.id, color: t.textSubtle, size: 12),
                          if (!role.available) _Pill(s.roleNotBuilt, bg: t.infoSoft, fg: t.info),
                        ],
                      ),
                      if (role.purpose.isNotEmpty)
                        Padding(
                          padding: const EdgeInsets.only(top: NasaqSpace.s1),
                          // The engine's text is English for now; it reads in its own direction.
                          child: Text(
                            role.purpose,
                            textDirection: directionOf(role.purpose, Directionality.of(context)),
                            style: context.text.bodyMedium?.copyWith(color: t.textMuted),
                          ),
                        ),
                    ],
                  ),
                ),
                const SizedBox(width: NasaqSpace.s3),
                BindingButton(
                  key: ValueKey('role-menu-${role.id}'),
                  session: session,
                  current: role.source == 'default' ? null : role.binding,
                  includeRoutes: true,
                  resetLabel: s.useDefault(role.defaultBinding),
                  onPick: onPick,
                ),
              ],
            ),
            const SizedBox(height: NasaqSpace.s1),
            _Field(
              s.setTo,
              Wrap(
                spacing: NasaqSpace.s2,
                runSpacing: NasaqSpace.s1,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [MonoText(role.binding), _SourcePill(role.source)],
              ),
            ),
            _Field(
              s.usesNow,
              r.error != null
                  ? _Notice(r.error!, danger: true)
                  : Wrap(
                      spacing: NasaqSpace.s2,
                      runSpacing: NasaqSpace.s1,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        MonoText(r.id, weight: FontWeight.w500),
                        if (r.route != null) Text(s.throughRoute(r.route!), style: context.text.bodySmall),
                        if (r.source == 'fallback') _SourcePill(r.source),
                      ],
                    ),
            ),
            for (final why in r.skipped) _Notice(s.skipped(why), danger: false),
            if (error != null) _Notice(error!, danger: true, key: ValueKey('role-error-${role.id}')),
          ],
        ),
      ),
    );
  }
}

class _RouteRow extends StatelessWidget {
  const _RouteRow({required this.route, required this.session, required this.error, required this.onPick});
  final RouteInfo route;
  final WorkspaceSession session;
  final String? error;
  final ValueChanged<String?> onPick;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    return Padding(
      key: ValueKey('route-${route.route}'),
      padding: const EdgeInsets.symmetric(vertical: NasaqSpace.s2),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              SizedBox(
                width: 120,
                child: Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: MonoText(route.route, weight: FontWeight.w500),
                ),
              ),
              Expanded(
                child: Wrap(
                  spacing: NasaqSpace.s2,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    if (route.model == null)
                      Text(s.routeNoModel, style: context.text.bodyMedium?.copyWith(color: t.textSubtle))
                    else ...[
                      MonoText(route.model!),
                      _SourcePill(route.source),
                    ],
                  ],
                ),
              ),
              BindingButton(
                key: ValueKey('route-menu-${route.route}'),
                session: session,
                current: route.model,
                includeRoutes: false,
                resetLabel: route.source == 'project' || route.source == 'global' ? s.clearRoute : null,
                onPick: onPick,
              ),
            ],
          ),
          if (route.reason != null)
            Padding(
              padding: const EdgeInsetsDirectional.only(start: 120, top: NasaqSpace.s1),
              child: Text(
                route.reason!,
                key: ValueKey('route-reason-${route.route}'),
                style: context.text.bodySmall?.copyWith(color: t.textMuted),
              ),
            ),
          if (error != null) _Notice(error!, danger: true, key: ValueKey('route-error-${route.route}')),
        ],
      ),
    );
  }
}

/// "Change model": a menu of the routes (for roles) and every reachable `provider:model`, plus
/// going back to the default. Picking calls [onPick] with the binding, or null for the default.
/// The Capabilities view uses it for the model of each ability.
class BindingButton extends StatelessWidget {
  const BindingButton({
    super.key,
    required this.session,
    required this.current,
    required this.includeRoutes,
    required this.resetLabel,
    required this.onPick,
    this.enabled = true,
  });
  final WorkspaceSession session;

  /// Whether the menu opens (a project setting outside a project can't change).
  final bool enabled;

  /// The binding set now (null: the default, or not set).
  final String? current;
  final bool includeRoutes;

  /// The item that sends null; none when null.
  final String? resetLabel;
  final ValueChanged<String?> onPick;

  static const _reset = '\u0000reset';

  Future<void> _open(BuildContext context) async {
    final box = context.findRenderObject() as RenderBox;
    final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
    final rect = box.localToGlobal(Offset(0, box.size.height), ancestor: overlay) & box.size;
    if (session.providers.isEmpty || session.modelsByProvider.isEmpty) await session.loadReachableModels();
    if (!context.mounted) return;
    final s = context.s;
    final t = context.tokens;
    PopupMenuEntry<String> header(String label) => PopupMenuItem<String>(
      enabled: false,
      height: 28,
      child: Text(label, style: context.text.labelSmall?.copyWith(color: t.textSubtle)),
    );
    PopupMenuEntry<String> item(String value, {String? detail}) => PopupMenuItem<String>(
      key: ValueKey('pick-$value'),
      value: value,
      height: 36,
      child: Row(
        children: [
          Flexible(child: MonoText(value, maxLines: 1, color: value == current ? t.text : t.textMuted)),
          if (detail != null) ...[
            const SizedBox(width: NasaqSpace.s2),
            Flexible(child: MonoText(detail, maxLines: 1, color: t.textSubtle, size: 12)),
          ],
          if (value == current) ...[
            const SizedBox(width: NasaqSpace.s2),
            NasaqIcon('check', size: 16, color: t.success),
          ],
        ],
      ),
    );
    final models = session.reachableModels;
    final choice = await showMenu<String>(
      context: context,
      position: RelativeRect.fromRect(rect, Offset.zero & overlay.size),
      constraints: const BoxConstraints(maxHeight: 460, minWidth: 280, maxWidth: 440),
      items: [
        if (includeRoutes) ...[
          header(s.menuRoutes),
          for (final r in session.routes ?? const <RouteInfo>[]) item('route:${r.route}', detail: r.model ?? s.notSet),
          const PopupMenuDivider(),
        ],
        header(s.menuModels),
        if (models.values.every((l) => l.isEmpty))
          PopupMenuItem<String>(enabled: false, child: Text(s.noReachableModels, style: context.text.bodySmall)),
        for (final list in models.values)
          for (final m in list) item(m),
        if (resetLabel != null) ...[
          const PopupMenuDivider(),
          PopupMenuItem<String>(
            key: const ValueKey('pick-reset'),
            value: _reset,
            height: 36,
            child: InlineCodeText(resetLabel!, style: context.text.bodyMedium),
          ),
        ],
      ],
    );
    if (choice == null) return;
    onPick(choice == _reset ? null : choice);
  }

  @override
  Widget build(BuildContext context) => Builder(
    builder: (context) => OutlinedButton(
      onPressed: enabled ? () => _open(context) : null,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(context.s.changeModel),
          const SizedBox(width: NasaqSpace.s1),
          const NasaqIcon('chevron-down', size: 14),
        ],
      ),
    ),
  );
}

/// Runs a role that can run on some text (`run_role`) and shows the run live: each attempt, each
/// rejected answer, then the output, the model, attempts and tokens.
class _RunPanel extends StatefulWidget {
  const _RunPanel({super.key, required this.role, required this.session});
  final RoleInfo role;
  final WorkspaceSession session;

  @override
  State<_RunPanel> createState() => _RunPanelState();
}

class _RunPanelState extends State<_RunPanel> {
  final _input = TextEditingController();
  bool _sending = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _input.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _input.dispose();
    super.dispose();
  }

  Future<void> _run() async {
    final text = _input.text.trim();
    if (text.isEmpty || _sending) return;
    setState(() {
      _sending = true;
      _error = null;
    });
    final err = await widget.session.runRole(widget.role.id, text);
    if (!mounted) return;
    setState(() {
      _sending = false;
      _error = err;
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final run = widget.session.roleRuns[widget.role.id];
    final running = run?.status == RoleRunStatus.running;
    final canRun = !_sending && !running && _input.text.trim().isNotEmpty;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(s.tryRole(widget.role.name(s.isArabic)), style: context.text.titleMedium),
        const SizedBox(height: NasaqSpace.s1),
        Text(s.tryRoleLead, style: context.text.bodySmall),
        const SizedBox(height: NasaqSpace.s3),
        TextField(
          key: const ValueKey('role-input'),
          controller: _input,
          minLines: 3,
          maxLines: 8,
          decoration: InputDecoration(hintText: s.roleInputHint),
        ),
        const SizedBox(height: NasaqSpace.s3),
        Row(
          children: [
            FilledButton.icon(
              onPressed: canRun ? _run : null,
              icon: NasaqIcon('play', size: 16, color: canRun ? context.colors.onPrimary : t.textSubtle),
              label: Text(widget.role.id == 'test' ? s.runTestRole : s.runRole(widget.role.name(s.isArabic))),
            ),
            if (_error != null) ...[
              const SizedBox(width: NasaqSpace.s3),
              Expanded(child: _Notice(_error!, danger: true, key: const ValueKey('run-error'))),
            ],
          ],
        ),
        if (run != null) ...[const SizedBox(height: NasaqSpace.s4), _RunResult(run: run)],
      ],
    );
  }
}

class _RunResult extends StatelessWidget {
  const _RunResult({required this.run});
  final RoleRun run;

  @override
  Widget build(BuildContext context) {
    final s = context.s;
    final t = context.tokens;
    final res = run.result;
    final (label, color) = switch (run.status) {
      RoleRunStatus.running => (run.attempt > 0 ? s.attemptOf(run.attempt, run.max) : s.roleStarting, t.text),
      RoleRunStatus.done => (s.roleDone, t.success),
      RoleRunStatus.failed => (s.roleFailed, t.danger),
    };
    final model = res?.provider == null ? null : '${res!.provider}:${res.model ?? ''}';
    return Container(
      padding: const EdgeInsets.all(NasaqSpace.s4),
      decoration: BoxDecoration(
        color: t.surface,
        borderRadius: BorderRadius.circular(NasaqRadius.lg),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              if (run.status == RoleRunStatus.running)
                const LiveDot()
              else
                NasaqIcon(run.status == RoleRunStatus.done ? 'success' : 'error', size: 16, color: color),
              const SizedBox(width: NasaqSpace.s2),
              Text(label, style: context.text.labelLarge?.copyWith(color: color)),
            ],
          ),
          for (final r in run.rejections) ...[
            _Notice(s.rejectedAttempt(r.attempt), danger: false),
            for (final e in r.errors)
              Padding(
                padding: const EdgeInsetsDirectional.only(start: NasaqSpace.s6, top: 2),
                child: MonoText(e, color: t.warning, size: 12),
              ),
          ],
          if (res != null) ...[
            for (final why in res.skipped) _Notice(s.skipped(why), danger: false),
            if (run.status == RoleRunStatus.done && res.output != null) ...[
              const SizedBox(height: NasaqSpace.s3),
              CodeBlock(
                const JsonEncoder.withIndent('  ').convert(res.output),
                lang: 'json',
                key: const ValueKey('role-output'),
              ),
            ],
            const SizedBox(height: NasaqSpace.s3),
            Wrap(
              spacing: NasaqSpace.s4,
              runSpacing: NasaqSpace.s1,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (model != null)
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(s.usedModel, style: context.text.labelMedium?.copyWith(color: t.textSubtle)),
                      const SizedBox(width: NasaqSpace.s2),
                      MonoText(model, size: 12),
                    ],
                  ),
                if (res.attempts > 0) Text(s.attempts(res.attempts), style: context.text.bodySmall),
                MonoText(
                  '↑ ${compactCount(res.inputTokens)} ↓ ${compactCount(res.outputTokens)} · '
                  '${res.costUsd == null ? r'$?' : '\$${res.costUsd!.toStringAsFixed(4)}'}',
                  color: t.textMuted,
                  size: 12,
                ),
              ],
            ),
          ],
          if (run.status == RoleRunStatus.failed && run.error != null)
            _Notice(run.error!, danger: true, key: const ValueKey('role-run-error')),
        ],
      ),
    );
  }
}
