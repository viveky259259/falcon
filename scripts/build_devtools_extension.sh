#!/usr/bin/env bash
# Build the Falcon DevTools extension (falcon_devtools_extension/) into the
# falcon_cli package, where Flutter DevTools loads it from. Run before
# `dart pub publish` in falcon-dart/, and after changing the extension.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root/falcon_devtools_extension"
flutter pub get
dart run devtools_extensions build_and_copy --source=. --dest=../falcon-dart/extension/devtools
dart run devtools_extensions validate --package=../falcon-dart
