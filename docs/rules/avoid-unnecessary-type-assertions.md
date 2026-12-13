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

The check is syntactic: an `is` test whose type is `Object`, `Object?` or `dynamic`, and an `as dynamic` cast. A cast used straight away for a dynamic call, such as `(widget as dynamic).label`, is deliberate and not reported. The rule does not resolve declared types, so it cannot detect `x is String` when `x` is already a `String`. Note that `x is Object` is not always true when `x` is nullable; it is reported because `x != null` says the same thing more plainly.
