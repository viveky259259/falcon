import 'package:falcon_cli/falcon_cli.dart';
import 'package:test/test.dart';

/// Runs the search over a fake filesystem holding [files].
FalconBinarySearch search(
  Set<String> files, {
  Map<String, String> env = const {
    'HOME': '/home/u',
    'PATH': '/usr/local/bin:/usr/bin'
  },
  bool windows = false,
}) =>
    findFalconBinary(
        environment: env, windows: windows, exists: files.contains);

void main() {
  test('FALCON_BIN wins as given', () {
    final r =
        search({}, env: {'FALCON_BIN': '/opt/f/falcon', 'HOME': '/home/u'});
    expect(r.path, '/opt/f/falcon');
  });

  test('prefers falcon-flutter, the unambiguous name', () {
    final r = search({
      '/home/u/.cargo/bin/falcon',
      '/home/u/.cargo/bin/falcon-flutter',
      '/home/u/.cargo/bin/falcon-mcp',
    });
    expect(r.path, '/home/u/.cargo/bin/falcon-flutter');
  });

  test('accepts falcon with falcon-mcp beside it (Falcon 0.8.0 and older)', () {
    final r =
        search({'/home/u/.local/bin/falcon', '/home/u/.local/bin/falcon-mcp'});
    expect(r.path, '/home/u/.local/bin/falcon');
  });

  test('skips another tool\'s falcon and keeps looking', () {
    // dart_falcon in /usr/local/bin, this Falcon later on PATH.
    final r = search({
      '/usr/local/bin/falcon',
      '/usr/bin/falcon',
      '/usr/bin/falcon-mcp',
    });
    expect(r.path, '/usr/bin/falcon');
    expect(r.otherFalcons, ['/usr/local/bin/falcon']);
  });

  test('reports another tool\'s falcon when it is the only one', () {
    final r = search({'/usr/local/bin/falcon'});
    expect(r.path, isNull);
    expect(r.otherFalcons, ['/usr/local/bin/falcon']);
  });

  test('never runs its own pub-cache shims', () {
    final r = search(
      {
        '/home/u/.pub-cache/bin/falcon-flutter',
        '/home/u/.pub-cache/bin/falcon',
        '/home/u/.pub-cache/bin/falcon-mcp',
      },
      env: {'HOME': '/home/u', 'PATH': '/home/u/.pub-cache/bin'},
    );
    expect(r.path, isNull);
    expect(r.otherFalcons, isEmpty);
  });

  test('Windows: .exe names and ; separated PATH', () {
    final r = search(
      {r'C:\tools\falcon.exe', r'C:\tools\falcon-mcp.exe'},
      env: {'USERPROFILE': r'C:\Users\u', 'PATH': r'C:\Windows;C:\tools'},
      windows: true,
    );
    expect(r.path, r'C:\tools\falcon.exe');
  });
}
