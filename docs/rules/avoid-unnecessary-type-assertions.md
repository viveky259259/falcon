# avoid-unnecessary-type-assertions

**Category:** Common
**Default severity:** warning (enabled by default; also `warning` in the `strict` preset)
**Status:** active

Flags type assertions that carry no information: `is Object` / `is dynamic` checks (every non-null value is an `Object`) and `as dynamic` casts. They add noise and often come from generated code.

## Bad

```dart
void handle(Object value) {
  if (value is Object) {
    print('always true');
  }
}
```

## Good

```dart
void handle(Object? value) {
  if (value != null) {
    print('has a value');
  }
}
```

## Notes

Matching is textual: an `is` expression whose source text ends in `Object` or `dynamic`, and an `as` expression whose text ends in `dynamic`. The rule does not resolve declared types, so it cannot detect `x is String` when `x` is already a `String`.

Known limitation: in testing with the current build, simple snippets such as the one above were not reported, so this rule may not fire in practice.
