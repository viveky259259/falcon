import 'dart:io';

import 'package:falcon_cli/falcon_cli.dart';

/// Dart wrapper for the Falcon CLI: finds the Rust-built Falcon binary and
/// runs it with the same arguments, terminal and exit code. Installed as both
/// `falcon` and `falcon-flutter`.
///
/// It does not download Falcon. Install the binary first (see the README).
Future<void> main(List<String> args) async {
  final search = findFalconBinary();
  final binary = search.path;
  if (binary == null) {
    if (search.otherFalcons.isNotEmpty) {
      stderr
        ..writeln('Found a `falcon` that is not this Falcon:')
        ..writeln('  ${search.otherFalcons.join('\n  ')}')
        ..writeln('(it has no falcon-mcp beside it; another Dart linter,')
        ..writeln('dart_falcon, also installs a `falcon` binary).')
        ..writeln('');
    }
    stderr
      ..writeln('Falcon CLI not found. Install it with:')
      ..writeln(
          '  curl -fsSL https://raw.githubusercontent.com/viveky259259/falcon/master/scripts/install.sh | sh')
      ..writeln('or, with Rust installed:')
      ..writeln('  cargo install falcon-flutter')
      ..writeln('')
      ..writeln('Set FALCON_BIN to use a binary somewhere else.');
    exit(1);
  }
  final process =
      await Process.start(binary, args, mode: ProcessStartMode.inheritStdio);
  exit(await process.exitCode);
}
