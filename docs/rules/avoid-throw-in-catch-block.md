# avoid-throw-in-catch-block

**Category:** Common
**Default severity:** warning (enabled by default; `error` in `recommended`, `strict` and `ai-generated`)
**Status:** active

Flags a `throw` of a new exception inside a catch block. It discards the
original stack trace; `rethrow` keeps it.

## Bad

```dart
void test() {
  try {
    riskyOp();
  } catch (e) {
    throw Exception('oops');
  }
}
```

## Good

```dart
void test() {
  try {
    riskyOp();
  } catch (e) {
    log(e);
    rethrow;
  }
}
```

## Notes

Every `throw` expression found anywhere inside a catch block body is reported,
including inside nested blocks and callbacks.
