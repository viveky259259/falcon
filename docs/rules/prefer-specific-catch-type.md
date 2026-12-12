# prefer-specific-catch-type

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in the `ai-generated` preset)
**Status:** active

Flags catch clauses written as a bare `catch (e)`. Catching every exception also swallows programmer errors; naming the exception type keeps handling targeted.

## Bad

```dart
try {
  await save();
} catch (e) {
  log(e);
}
```

## Good

```dart
try {
  await save();
} on FormatException {
  log('bad input');
}
```

## Notes

Known limitation: in testing with the current build, the `on SomeType catch (e)` form was also reported, even though the message recommends it. Only the `on SomeType { ... }` form (no `catch` clause) was clean. See `silent-catch` for empty catch bodies.
