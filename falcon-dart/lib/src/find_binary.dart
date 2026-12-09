import 'dart:io';

/// Whether a file exists; replaceable in tests.
typedef FileExists = bool Function(String path);

/// What [findFalconBinary] found.
class FalconBinarySearch {
  FalconBinarySearch(this.path, this.otherFalcons);

  /// The Falcon binary to run, or null when none was found.
  final String? path;

  /// `falcon` binaries that were skipped because they are not this Falcon:
  /// another Dart linter (JacobDevelops/dart_falcon) also installs one.
  final List<String> otherFalcons;
}

/// Finds the Rust-built Falcon binary.
///
/// `$FALCON_BIN` wins as given. Otherwise each folder is tried in order
/// (`$FALCON_INSTALL_DIR`, `~/.local/bin`, `~/.cargo/bin`, then `PATH`):
///
/// - `falcon-flutter`, the name only this Falcon ships (from 0.8.1);
/// - else `falcon`, but only with `falcon-mcp` beside it. Every channel of
///   this Falcon (install script, release archives, Homebrew, cargo, npm)
///   installs the two together; dart_falcon ships `falcon` alone.
///
/// The pub cache is skipped: `dart pub global activate` puts this package's
/// own `falcon` and `falcon-flutter` commands there, and running them would
/// start the wrapper again.
FalconBinarySearch findFalconBinary({
  Map<String, String>? environment,
  bool? windows,
  FileExists? exists,
}) {
  final env = environment ?? Platform.environment;
  final isWindows = windows ?? Platform.isWindows;
  final fileExists = exists ?? (String p) => File(p).existsSync();

  final override = env['FALCON_BIN'];
  if (override != null && override.isNotEmpty) {
    return FalconBinarySearch(override, const []);
  }

  final sep = isWindows ? r'\' : '/';
  final exe = isWindows ? '.exe' : '';
  final home = env['HOME'] ?? env['USERPROFILE'];
  final dirs = <String>{
    if (env['FALCON_INSTALL_DIR'] case final dir? when dir.isNotEmpty) dir,
    if (home != null) '$home$sep.local${sep}bin',
    if (home != null) '$home$sep.cargo${sep}bin',
    for (final dir in (env['PATH'] ?? '').split(isWindows ? ';' : ':'))
      if (dir.isNotEmpty) dir,
  };

  final others = <String>[];
  for (final dir in dirs) {
    final base = dir.endsWith(sep) ? dir : '$dir$sep';
    if (isPubCache(base, env)) continue;
    final flutterNamed = '${base}falcon-flutter$exe';
    if (fileExists(flutterNamed)) {
      return FalconBinarySearch(flutterNamed, others);
    }
    final plain = '${base}falcon$exe';
    if (!fileExists(plain)) continue;
    if (fileExists('${base}falcon-mcp$exe')) {
      return FalconBinarySearch(plain, others);
    }
    others.add(plain);
  }
  return FalconBinarySearch(null, others);
}

/// Whether [path] is inside the pub cache.
bool isPubCache(String path, [Map<String, String>? environment]) {
  final env = environment ?? Platform.environment;
  final normalized = path.replaceAll(r'\', '/');
  final pubCache = env['PUB_CACHE']?.replaceAll(r'\', '/');
  return normalized.contains('/.pub-cache/') ||
      normalized.contains('/Pub/Cache/') ||
      (pubCache != null &&
          pubCache.isNotEmpty &&
          normalized.startsWith(pubCache));
}
