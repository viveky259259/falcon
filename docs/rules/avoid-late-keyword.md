# avoid-late-keyword

**Category:** Common
**Default severity:** info (enabled by default; `warning` in the `recommended` preset, `error` in `strict`)
**Status:** active

Flags use of `late`. A `late` variable that is read before it is assigned fails
at runtime, so a nullable type or constructor initialization is safer.

## Bad

```dart
class Profile {
  late String name;
}
```

## Good

```dart
class Profile {
  String? name;
}
```

## Notes

Options (set under the rule in `falcon.yaml`):

- `skip_test_files` (default `true`): skip files ending in `_test.dart` or
  under `/test/`.
- `skip_framework_patterns` (default `true`): skip `late final` declarations
  that have an initializer, and declarations that mention
  `AnimationController`, `TabController`, `ScrollController`,
  `TextEditingController`, `FocusNode`, `PageController` or
  `DraggableScrollableController`.
