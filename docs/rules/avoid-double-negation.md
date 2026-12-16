# avoid-double-negation

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in the `recommended` preset, `error` in `strict`)
**Status:** active

Flags `!!expr`, a logical-not applied directly to another logical-not. It adds
noise and obscures the intent of the condition.

## Bad

```dart
if (!!isReady) {
  start();
}
```

## Good

```dart
if (isReady) {
  start();
}
```

## Notes

Only a prefix `!` expression whose operand is itself a prefix `!` expression
is reported.
