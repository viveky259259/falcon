# double-literal-format

**Category:** Common
**Default severity:** info (enabled by default; `info` in the `strict` preset)
**Status:** active

Flags double literals written with a leading dot such as `.5`. Writing `0.5` keeps numeric literals consistent and easier to read.

## Bad

```dart
final opacity = .5;
```

## Good

```dart
final opacity = 0.5;
```

## Notes

The rule also reports a literal that ends in a trailing dot and suggests appending `0`. It does not report redundant trailing zeros such as `1.50`.

Autofix: supported. Falcon's syntax-bounded fixes insert the missing `0` (`.5` becomes `0.5`).
