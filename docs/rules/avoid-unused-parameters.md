# avoid-unused-parameters

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in the `recommended` and `ai-generated` presets, `error` in `strict`)
**Status:** active

Flags function parameters that are never referenced in the function body. Unused parameters usually mean dead API surface or a forgotten implementation.

## Bad

```dart
void greet(String name, String unusedTitle) {
  print('Hello, $name');
}
```

## Good

```dart
void greet(String name) {
  print('Hello, $name');
}
```

## Notes

A parameter whose name starts with `_` is ignored, so intentional ignores can be marked `_title`.

A parameter counts as used if an identifier with the same name appears anywhere in the body; this is a name match, not a scope-aware analysis. Functions without a body (abstract or external) are skipped.

Known limitation: in testing with the current build, unused parameters of top-level functions were reported but unused parameters of methods declared inside a class were not.
