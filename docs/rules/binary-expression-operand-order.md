# binary-expression-operand-order

**Category:** Common
**Default severity:** info (enabled by default; `info` in the `strict` preset)
**Status:** active

Flags `==` and `!=` comparisons that put a literal on the left and a non-literal on the right (Yoda conditions). The variable-first form reads more naturally.

## Bad

```dart
void check(int x) {
  if (0 == x) {
    print('zero');
  }
}
```

## Good

```dart
void check(int x) {
  if (x == 0) {
    print('zero');
  }
}
```

## Notes

Only `==` and `!=` are checked. The left operand counts as a literal if it is an integer, floating-point, hex or string literal, `null`, `true` or `false`. A comparison where both sides are literals is not reported.
