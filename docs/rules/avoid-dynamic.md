# avoid-dynamic

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in `recommended` and `flutter`, `error` in `strict` and `ai-generated`)
**Status:** active

Flags every use of the `dynamic` type. `dynamic` turns off static type
checking, so mistakes show up at runtime instead of in the analyzer.

## Bad

```dart
dynamic parse(dynamic input) {
  return input['id'];
}
```

## Good

```dart
int parse(Map<String, Object?> input) {
  return input['id'] as int;
}
```

## Notes

The rule reports each type identifier spelled `dynamic`. It has no options,
so there is no way to exempt specific uses, such as JSON maps.
