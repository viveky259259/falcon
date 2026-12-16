import 'dart:convert';

import 'package:falcon_devtools_extension/src/session_client.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

SessionSummary session(String id, String project, int started, {int? ended}) =>
    SessionSummary.fromJson(Uri.parse('http://127.0.0.1:9187'), {
      'id': id,
      'project': project,
      'started_unix_ms': started,
      'ended_unix_ms': ended,
      'calls': 3,
      'failed': 0,
      'client': {'name': 'claude-code'},
      'live': ended == null,
    });

void main() {
  test('root library path gives the project folder', () {
    expect(
      projectFromRootLib('file:///work/my%20app/lib/main.dart'),
      '/work/my app',
    );
    expect(projectFromRootLib('package:app/main.dart'), isNull);
    expect(projectFromRootLib(null), isNull);
  });

  test('picks the connected app session, then the newest live one', () {
    final sessions = [
      session('c', '/other', 30, ended: 31),
      session('b', '/work/app', 20),
      session('a', '/work/app', 10, ended: 11),
    ];
    expect(pickSession(sessions, '/work/app/')?.id, 'b');
    expect(pickSession(sessions, null)?.id, 'b'); // newest live
    expect(pickSession([sessions.first], null)?.id, 'c');
    expect(pickSession([], null), isNull);
  });

  test('matches a Windows app to its session', () {
    final root = projectFromRootLib('file:///C:/Work/My%20App/lib/main.dart');
    expect(root, 'C:/Work/My App');
    final sessions = [
      session('x', r'D:\other', 30),
      session('w', r'c:\work\my app\', 20, ended: 21),
    ];
    expect(pickSession(sessions, root)?.id, 'w');
    expect(samePathKey('/work/App/'), '/work/App'); // POSIX keeps its case
  });

  test('page URL carries theme and embed flags', () {
    final uri = session('1-2', '/p', 1).pageUri(dark: false);
    expect(
      uri.toString(),
      'http://127.0.0.1:9187/sessions/1-2/?theme=light&embed=1',
    );
  });

  test('a proxied page origin is tried first; loopback pages are not', () {
    expect(
      remoteOrigin(Uri.parse('https://mac.tail1.ts.net:9443/t=/devtools/x'))
          .toString(),
      'https://mac.tail1.ts.net:9443',
    );
    expect(remoteOrigin(Uri.parse('http://127.0.0.1:59374/devtools/')), isNull);
    expect(remoteOrigin(Uri.parse('http://localhost:9100/')), isNull);
    expect(remoteOrigin(Uri.parse('file:///tmp/index.html')), isNull);
  });

  test('finds the session server behind the page origin', () async {
    final client = SessionClient(
      pageOrigin: Uri.parse('https://mac.tail1.ts.net:9443/t=/devtools/'),
      httpClient: MockClient((request) async {
        if (request.url.host == 'mac.tail1.ts.net' &&
            request.url.path == '/api/info') {
          return http.Response(jsonEncode({'server': 'falcon-session'}), 200);
        }
        throw http.ClientException('connection refused');
      }),
    );
    final servers = await client.discover();
    expect(servers.map((s) => s.toString()), ['https://mac.tail1.ts.net:9443']);
  });

  test('discovers only Falcon servers and merges their sessions', () async {
    final client = SessionClient(
      pageOrigin: Uri.parse('http://127.0.0.1:59374/devtools/'),
      httpClient: MockClient((request) async {
        final port = request.url.port;
        if (request.url.path == '/api/info') {
          if (port == 9187) {
            return http.Response(jsonEncode({'server': 'falcon-session'}), 200);
          }
          if (port == 9188) {
            return http.Response(jsonEncode({'server': 'something-else'}), 200);
          }
          throw http.ClientException('connection refused');
        }
        if (request.url.path == '/api/sessions' && port == 9187) {
          return http.Response(
            jsonEncode([
              {'id': 'old', 'project': '/p', 'started_unix_ms': 1, 'calls': 1},
              {
                'id': 'new',
                'project': '/p',
                'started_unix_ms': 2,
                'calls': 2,
                'live': true,
              },
            ]),
            200,
          );
        }
        return http.Response('not found', 404);
      }),
    );
    final servers = await client.discover();
    expect(servers.map((s) => s.port), [9187]);
    final sessions = await client.sessions(servers);
    expect(sessions.map((s) => s.id), ['new', 'old']);
    expect(sessions.first.live, isTrue);
    expect(sessions.last.live, isFalse); // no end time, but not live
    expect(sessions.first.projectName, 'p');
  });
}
