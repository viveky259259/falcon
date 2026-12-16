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

Top-level functions and class methods are both checked; any function or method named `build` is skipped. The catalog lists this rule as `Error`; the rule's own default is `warning` (the `riverpod` preset raises it to `error`).
