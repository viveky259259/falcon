# avoid-print-in-production

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `ai-generated` preset)
**Status:** active

Flags `print(...)` and `debugPrint(...)` statements. Console output in
production code is unstructured, cannot be filtered by level, and may leak
data.

## Bad

```dart
void load() {
  print('loading');
}
```

## Good

```dart
void load() {
  logger.info('loading');
}
```

## Notes

Only statements that start with `print(` or `debugPrint(` are reported. Files
whose path contains `_test.dart` or `/test/` are skipped.
