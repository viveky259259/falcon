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

Only a bare `catch (e)` clause is reported. `on SomeType catch (e)` and `on SomeType { ... }` are not. In a `try` with several clauses, each bare `catch` is reported on its own line. See `silent-catch` for empty catch bodies.
