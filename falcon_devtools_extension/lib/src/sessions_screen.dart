import 'dart:async';

import 'package:devtools_extensions/devtools_extensions.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:web/web.dart' as web;

import 'session_client.dart';
import 'session_frame.dart';

/// The Falcon tab: pick a recorded session (falcon-mcp or falcon CLI) and
/// see every step Falcon took, with its data and screenshots.
class SessionsScreen extends StatefulWidget {
  const SessionsScreen({super.key, this.client, this.darkTheme});

  /// Overrides the server client (tests).
  final SessionClient? client;

  /// Overrides DevTools' theme setting (tests, where DevTools' globals are
  /// not registered).
  final ValueListenable<bool>? darkTheme;

  @override
  State<SessionsScreen> createState() => _SessionsScreenState();
}

enum _Status { searching, noServer, noSessions, ready }

class _SessionsScreenState extends State<SessionsScreen> {
  late final SessionClient _client = widget.client ?? SessionClient();
  Timer? _poll;
  _Status _status = _Status.searching;
  List<Uri> _servers = const [];
  List<SessionSummary> _sessions = const [];
  String? _selectedKey;
  bool _userPicked = false;
  String? _appProject;

  @override
  void initState() {
    super.initState();
    unawaited(_refresh());
    // New sessions start whenever an agent launches falcon-mcp or starts
    // using the falcon CLI again; keep looking.
    _poll = Timer.periodic(const Duration(seconds: 4), (_) => _tick());
  }

  @override
  void dispose() {
    _poll?.cancel();
    super.dispose();
  }

  /// Set while a refresh runs: the 4 s timer can fire before a slow scan
  /// (up to 0.8 s per port, 3 s per server) ends, and an older scan
  /// finishing last would overwrite newer results.
  bool _refreshing = false;

  /// Probe all ten ports on every 4th tick (16 s), and re-read the servers
  /// already found on the others: the browser logs every probe of an empty
  /// port as a console error.
  static const int _scanEveryTicks = 4;
  int _ticks = 0;

  void _tick() {
    _ticks += 1;
    unawaited(_refresh(scan: _ticks % _scanEveryTicks == 0));
  }

  Future<void> _refresh({bool scan = true}) async {
    if (_refreshing) return;
    _refreshing = true;
    try {
      await _load(scan: scan);
    } finally {
      _refreshing = false;
    }
  }

  Future<void> _load({required bool scan}) async {
    _appProject ??= await _connectedAppProject();
    final servers = scan ? await _client.discover() : _servers;
    final sessions = await _client.sessions(servers);
    if (!mounted) return;
    setState(() {
      _servers = servers;
      _sessions = sessions;
      _status = servers.isEmpty
          ? _Status.noServer
          : sessions.isEmpty
          ? _Status.noSessions
          : _Status.ready;
      final stillThere = sessions.any((s) => s.key == _selectedKey);
      if (!_userPicked || !stillThere) {
        _selectedKey = pickSession(sessions, _appProject)?.key;
      }
    });
  }

  /// The connected app's project folder, to open its session first.
  Future<String?> _connectedAppProject() async {
    try {
      final service = serviceManager.service;
      final isolate = serviceManager.isolateManager.mainIsolate.value;
      if (service == null || isolate?.id == null) return null;
      final details = await service.getIsolate(isolate!.id!);
      return projectFromRootLib(details.rootLib?.uri);
    } catch (_) {
      return null; // Not connected, or the app has no file-based root library.
    }
  }

  SessionSummary? get _selected {
    for (final s in _sessions) {
      if (s.key == _selectedKey) return s;
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<bool>(
      valueListenable: widget.darkTheme ?? extensionManager.darkThemeEnabled,
      builder: (context, dark, _) {
        final selected = _selected;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            _Toolbar(
              sessions: _sessions,
              selected: selected,
              dark: dark,
              onSelect: (s) => setState(() {
                _selectedKey = s.key;
                _userPicked = true;
              }),
              onRefresh: _refresh,
            ),
            const Divider(height: 1),
            Expanded(
              child: switch (_status) {
                _Status.searching => const Center(
                  child: CircularProgressIndicator(),
                ),
                _Status.noServer => const _Help(
                  title: 'No Falcon session server found',
                  lines: [
                    'falcon-mcp serves its session here while an agent is using it, so this tab updates live.',
                    'Runs of the falcon CLI are recorded too, but a CLI command starts no server: serve them (and earlier sessions) with the command below.',
                    'Sessions need Falcon 0.8.0 or later; check with: falcon --version',
                    'Run in your project (as falcon-flutter if another tool named falcon comes first on your PATH):',
                  ],
                  command: 'falcon x session serve .',
                ),
                _Status.noSessions => _Help(
                  title: 'No sessions recorded yet',
                  lines: [
                    'Found ${_servers.length} Falcon server${_servers.length == 1 ? '' : 's'}, but no sessions.',
                    'Sessions are recorded when an agent calls Falcon tools through falcon-mcp or runs falcon CLI commands in a Flutter project.',
                    'To see CLI runs, run in your project:',
                  ],
                  command: 'falcon x session serve .',
                ),
                _Status.ready when selected != null => SessionFrame(
                  uri: selected.pageUri(dark: dark),
                ),
                _Status.ready => const SizedBox.shrink(),
              },
            ),
          ],
        );
      },
    );
  }
}

class _Toolbar extends StatelessWidget {
  const _Toolbar({
    required this.sessions,
    required this.selected,
    required this.dark,
    required this.onSelect,
    required this.onRefresh,
  });

  final List<SessionSummary> sessions;
  final SessionSummary? selected;
  final bool dark;
  final ValueChanged<SessionSummary> onSelect;
  final VoidCallback onRefresh;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
      child: Row(
        children: [
          Text('Session', style: theme.textTheme.labelLarge),
          const SizedBox(width: 12),
          if (sessions.isNotEmpty)
            DropdownButton<String>(
              value: selected?.key,
              isDense: true,
              underline: const SizedBox.shrink(),
              items: [
                for (final s in sessions)
                  DropdownMenuItem(
                    value: s.key,
                    child: _SessionLabel(session: s),
                  ),
              ],
              onChanged: (key) {
                final pick = sessions.where((s) => s.key == key).firstOrNull;
                if (pick != null) onSelect(pick);
              },
            )
          else
            Text('none', style: theme.textTheme.bodySmall),
          const Spacer(),
          IconButton(
            tooltip: 'Look for sessions now',
            icon: const Icon(Icons.refresh, size: 18),
            onPressed: onRefresh,
          ),
          IconButton(
            tooltip: 'Open in browser',
            icon: const Icon(Icons.open_in_new, size: 18),
            onPressed: selected == null
                ? null
                : () => web.window.open(
                    selected!.server
                        .replace(path: '/sessions/${selected!.id}/')
                        .toString(),
                    '_blank',
                  ),
          ),
        ],
      ),
    );
  }
}

class _SessionLabel extends StatelessWidget {
  const _SessionLabel({required this.session});

  final SessionSummary session;

  @override
  Widget build(BuildContext context) {
    final t = session.started;
    final time =
        '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';
    final date =
        '${t.year}-${t.month.toString().padLeft(2, '0')}-${t.day.toString().padLeft(2, '0')}';
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (session.live) ...[
          const Icon(Icons.circle, size: 8, color: Colors.green),
          const SizedBox(width: 6),
        ],
        Text(
          '${session.projectName} · $date $time · ${session.calls} calls'
          '${session.failed > 0 ? ' (${session.failed} failed)' : ''}'
          '${session.clientName != null ? ' · ${session.clientName}' : ''}',
        ),
      ],
    );
  }
}

class _Help extends StatelessWidget {
  const _Help({required this.title, required this.lines, this.command});

  final String title;
  final List<String> lines;
  final String? command;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: theme.textTheme.titleMedium),
            const SizedBox(height: 8),
            for (final line in lines)
              Padding(
                padding: const EdgeInsets.only(bottom: 4),
                child: Text(line, style: theme.textTheme.bodyMedium),
              ),
            if (command != null) ...[
              const SizedBox(height: 8),
              SelectableText(
                command!,
                style: theme.textTheme.bodyMedium?.copyWith(
                  fontFamily: 'monospace',
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
