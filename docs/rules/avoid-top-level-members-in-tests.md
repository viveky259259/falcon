# avoid-top-level-members-in-tests

**Category:** Common
**Default severity:** info (enabled by default; `error` in the `strict` preset)
**Status:** active

Flags top-level classes and functions in test files, other than `main`. Test
helpers are better kept in a helper file or scoped inside `main()` or a
`group`.

## Bad

```dart
// widget_test.dart
class TestHelper {
  void help() {}
}

void main() {}
```

## Good

```dart
// widget_test.dart
void main() {
  group('widget', () {
    void help() {}
    // ...
  });
}
```

## Notes

Only files whose path contains `_test.dart` or `/test/` are examined. Top-level
class-like declarations and top-level functions are reported; top-level
variables are not.
