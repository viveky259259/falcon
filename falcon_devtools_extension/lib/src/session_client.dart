import 'dart:async';
import 'dart:convert';

import 'package:http/http.dart' as http;

/// Falcon's session server listens on the first free port from 9187
/// (see `src/session_log/server.rs`).
const int defaultPort = 9187;
const int portSpan = 10;
const String serverId = 'falcon-session';

/// The page's origin when it is served from a non-loopback http(s) host,
/// where a proxy may route `/api` and `/sessions` to a session server.
Uri? remoteOrigin(Uri page) {
  if (page.scheme != 'http' && page.scheme != 'https') return null;
  const loopback = {'localhost', '127.0.0.1', '::1', '[::1]'};
  if (page.host.isEmpty || loopback.contains(page.host.toLowerCase())) {
    return null;
  }
  return Uri(scheme: page.scheme, host: page.host, port: page.port);
}

/// One recorded session (from falcon-mcp, or `falcon-cli` for runs of the
/// falcon CLI), as listed by `GET /api/sessions`.
class SessionSummary {
  SessionSummary({
    required this.server,
    required this.id,
    required this.project,
    required this.startedMs,
    required this.endedMs,
    required this.calls,
    required this.failed,
    required this.clientName,
    required this.live,
  });

  factory SessionSummary.fromJson(Uri server, Map<String, Object?> json) {
    final client = json['client'];
    return SessionSummary(
      server: server,
      id: json['id'] as String? ?? '',
      project: json['project'] as String? ?? '',
      startedMs: (json['started_unix_ms'] as num?)?.toInt() ?? 0,
      endedMs: (json['ended_unix_ms'] as num?)?.toInt(),
      calls: (json['calls'] as num?)?.toInt() ?? 0,
      failed: (json['failed'] as num?)?.toInt() ?? 0,
      clientName: client is Map ? client['name'] as String? : null,
      live: json['live'] == true,
    );
  }

  final Uri server;
  final String id;
  final String project;
  final int startedMs;
  final int? endedMs;
  final int calls;
  final int failed;
  final String? clientName;

  /// Being recorded right now by the falcon-mcp that serves it, or a falcon
  /// CLI session used in the last 30 minutes. (A missing end time is not
  /// enough: a killed recorder never writes one, and CLI sessions never do.)
  final bool live;

  String get projectName {
    final parts = project.split(RegExp(r'[/\\]')).where((p) => p.isNotEmpty);
    return parts.isEmpty ? project : parts.last;
  }

  DateTime get started => DateTime.fromMillisecondsSinceEpoch(startedMs);

  /// Stable across refreshes, unique across servers.
  String get key => '$server|$id';

  Uri pageUri({required bool dark}) => server.replace(
    path: '/sessions/$id/',
    queryParameters: {'theme': dark ? 'dark' : 'light', 'embed': '1'},
  );
}

/// Finds Falcon session servers on this machine and lists their sessions.
class SessionClient {
  SessionClient({http.Client? httpClient, Uri? pageOrigin})
    : _http = httpClient ?? http.Client(),
      _pageOrigin = pageOrigin ?? Uri.base;

  final http.Client _http;
  final Uri _pageOrigin;

  /// Session servers answering on 127.0.0.1, in port order. When DevTools is
  /// opened through a proxy on another host (e.g. `tailscale serve`), the
  /// page's own origin comes first: 127.0.0.1 there is the viewer's machine.
  Future<List<Uri>> discover() async {
    final candidates = [
      ?remoteOrigin(_pageOrigin),
      for (var p = defaultPort; p < defaultPort + portSpan; p++)
        Uri(scheme: 'http', host: '127.0.0.1', port: p),
    ];
    final found = await Future.wait(candidates.map(_probe));
    return found.nonNulls.toList();
  }

  Future<Uri?> _probe(Uri server) async {
    try {
      final response = await _http
          .get(server.replace(path: '/api/info'))
          .timeout(const Duration(milliseconds: 800));
      if (response.statusCode != 200) return null;
      final body = jsonDecode(response.body);
      return body is Map && body['server'] == serverId ? server : null;
    } catch (_) {
      return null; // Nothing listening, or not a Falcon server.
    }
  }

  /// Sessions from every server, newest first.
  Future<List<SessionSummary>> sessions(List<Uri> servers) async {
    final lists = await Future.wait(
      servers.map((server) async {
        try {
          final response = await _http
              .get(server.replace(path: '/api/sessions'))
              .timeout(const Duration(seconds: 3));
          if (response.statusCode != 200) return <SessionSummary>[];
          final rows = jsonDecode(response.body) as List<Object?>;
          return [
            for (final row in rows)
              if (row is Map<String, Object?>)
                SessionSummary.fromJson(server, row),
          ];
        } catch (_) {
          return <SessionSummary>[];
        }
      }),
    );
    final all = lists.expand((l) => l).toList()
      ..sort((a, b) => b.startedMs.compareTo(a.startedMs));
    // The same session can be served by two servers; keep one, preferring the
    // server that is recording it (only that one reports it live).
    final byKey = <String, SessionSummary>{};
    for (final s in all) {
      final kept = byKey['${s.project}|${s.id}'];
      if (kept == null || (!kept.live && s.live)) {
        byKey['${s.project}|${s.id}'] = s;
      }
    }
    return [
      for (final s in all)
        if (identical(byKey['${s.project}|${s.id}'], s)) s,
    ];
  }
}

/// The session to show first: the newest one for the connected app's
/// project, else the newest live one, else the newest.
SessionSummary? pickSession(List<SessionSummary> sessions, String? appProject) {
  if (sessions.isEmpty) return null;
  if (appProject != null) {
    final norm = samePathKey(appProject);
    for (final s in sessions) {
      if (samePathKey(s.project) == norm) return s;
    }
  }
  return sessions.firstWhere((s) => s.live, orElse: () => sessions.first);
}

/// `file:///work/app/lib/main.dart` → `/work/app`;
/// `file:///C:/work/app/lib/main.dart` → `C:/work/app`.
String? projectFromRootLib(String? rootLibUri) {
  if (rootLibUri == null || !rootLibUri.startsWith('file://')) return null;
  var path = Uri.decodeFull(Uri.parse(rootLibUri).path);
  if (_slashDrive.hasMatch(path)) path = path.substring(1);
  final lib = path.lastIndexOf('/lib/');
  return lib > 0 ? path.substring(0, lib) : null;
}

final _slashDrive = RegExp(r'^/[A-Za-z]:/');
final _drive = RegExp(r'^[A-Za-z]:/');

/// A key under which two spellings of one folder compare equal: the
/// server reports `C:\work\app` on Windows, the VM service `/C:/work/app`.
/// Windows paths compare case-insensitively; POSIX paths as they are.
String samePathKey(String path) {
  var p = path.replaceAll('\\', '/');
  if (_slashDrive.hasMatch(p)) p = p.substring(1);
  while (p.length > 1 && p.endsWith('/')) {
    p = p.substring(0, p.length - 1);
  }
  return _drive.hasMatch(p) ? p.toLowerCase() : p;
}
