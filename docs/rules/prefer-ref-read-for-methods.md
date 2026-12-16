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

The check is textual and runs on selector nodes whose source contains `ref.watch` followed by `).`. In testing with the current build it reported chains nested inside an argument list (as above) but not the same chain written as a standalone statement. A `.state` or `.notifier` access after the call is not reported.
