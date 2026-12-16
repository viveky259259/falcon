# avoid-watch-outside-build

**Category:** Provider/Riverpod
**Default severity:** warning (enabled by default; `error` in the `riverpod` preset)
**Status:** active

Flags `ref.watch(...)` calls inside any function that is not named `build`. `watch` subscribes to a provider and is only meant for build methods; elsewhere use `ref.read` for one-time reads.

## Bad

```dart
void save(WidgetRef ref) {
  final repo = ref.watch(repositoryProvider);
  repo.save();
}
```

## Good

```dart
void save(WidgetRef ref) {
  final repo = ref.read(repositoryProvider);
  repo.save();
}
```

## Notes

The check only looks at function signatures whose body directly follows them and skips any function named `build`. In testing with the current build, top-level functions were reported but methods declared inside a class were not. The catalog lists this rule as `Error`; the rule's own default is `warning` (the `riverpod` preset raises it to `error`).
