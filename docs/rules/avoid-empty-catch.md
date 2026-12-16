# avoid-empty-catch

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `ai-generated` preset)
**Status:** active

Flags catch blocks with an empty body, and catch blocks whose only statement is
a single-line `print(...)`. Both hide the failure instead of handling it.

## Bad

```dart
try {
  doIt();
} catch (e) {}
```

```dart
try {
  doIt();
} catch (e) {
  print(e);
}
```

## Good

```dart
try {
  doIt();
} catch (e, stackTrace) {
  logger.error('doIt failed', e, stackTrace);
}
```

## Notes

The rule's own severity is `error`, but a rule listed by name in the default
config runs at `warning`. Error is only used when a preset or `falcon.yaml`
sets it.

A catch body that contains only a comment is not empty text, so this rule does
not report it; see [silent-catch](silent-catch.md), which does.
