# avoid-unnecessary-type-casts

**Category:** Common
**Default severity:** warning (enabled by default; also `warning` in the `strict` preset)
**Status:** active

Flags `as Object` and `as Object?` casts, which never change how a value can be used. Redundant casts hide the real type and add noise.

## Bad

```dart
final Object value = compute() as Object;
```

## Good

```dart
final Object value = compute();
```

## Notes

Matching is textual: only casts whose target type is exactly `Object` or `Object?` are reported. Casts to other types, including ones that are redundant because the expression already has that type, are not detected, because the rule does not resolve types. See `avoid-unnecessary-type-assertions` for `as dynamic`.

Known limitation: in testing with the current build, simple `as Object` snippets were not reported, so this rule may not fire in practice.
