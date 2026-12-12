# newline-before-return

**Category:** Common
**Default severity:** info (enabled by default; `info` in the `strict` preset)
**Status:** active

Flags a `return` statement that directly follows another line of code with no blank line between them. A blank line makes the exit point of a block easy to spot.

## Bad

```dart
int doubled(int x) {
  final y = x * 2;
  return y;
}
```

## Good

```dart
int doubled(int x) {
  final y = x * 2;

  return y;
}
```

## Notes

Only `return` statements directly inside a block that contains more than one statement are checked, so a block holding just the `return` is not reported. A `return` whose previous line is blank or is a lone `{` is also fine.

Autofix: supported. Falcon's syntax-bounded fixes insert a blank line before the `return`.
