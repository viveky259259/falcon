# prefer-correct-identifier-length

**Category:** Common
**Default severity:** info (enabled by default; `warning` in the `strict` preset)
**Status:** active

Flags names of functions, variables, parameters, classes, enums and mixins that are too short or too long. Cryptic one-letter names and sprawling names are both hard to read.

## Bad

```dart
int calc(int q) {
  final r = q * 2;
  return r;
}
```

## Good

```dart
int doubleValue(int quantity) {
  final result = quantity * 2;
  return result;
}
```

## Notes

Options (set on the rule in `falcon.yaml`):

- `min-length`: default `3`.
- `max-length`: default `40`.
- `exceptions`: list of names that are never reported. Default: `i`, `j`, `k`, `x`, `y`, `z`, `e`, `v`, `a`, `b`, `id`, `db`, `io`, `ui`, `ok`, `op`, `dx`, `dy`. Setting it replaces the default list.

Names starting with `_` are skipped. The catalog lists this rule as `Warning`; the rule's own default is `info`. Length is measured in bytes of the source text, so non-ASCII names count as longer.
