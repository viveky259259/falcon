# prefer-ref-read-for-methods

**Category:** Provider/Riverpod
**Default severity:** info (enabled by default; `info` in the `riverpod` preset)
**Status:** active

Flags `ref.watch(provider).method()` calls. Calling a method does not need a subscription, so `ref.read` avoids needless rebuilds.

## Bad

```dart
ElevatedButton(
  onPressed: () => ref.watch(counterProvider).increment(),
  child: const Text('Add'),
)
```

## Good

```dart
ElevatedButton(
  onPressed: () => ref.read(counterProvider).increment(),
  child: const Text('Add'),
)
```

## Notes

Reported: a method call made directly on the result of `ref.watch(...)`, whether the chain stands alone as a statement or sits inside an argument list. Not reported: property access such as `ref.watch(p).name` or `.state`, and the `AsyncValue` helpers meant for watched values (`when`, `maybeWhen`, `whenOrNull`, `whenData`, `map`, `maybeMap`, `mapOrNull`).
