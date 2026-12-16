# avoid-duplicate-exports

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `strict` preset)
**Status:** active

Flags an `export` directive whose URI already appears in an earlier `export` in
the same file. The repeat has no effect and is usually a merge or copy-paste
leftover.

## Bad

```dart
export 'package:foo/foo.dart';
export 'package:foo/foo.dart';
```

## Good

```dart
export 'package:foo/foo.dart';
export 'package:foo/bar.dart';
```

## Notes

Only the URI string is compared, and only within a single file. The first
occurrence is kept and each later one is reported as `Duplicate export`.
Imports are not checked.
