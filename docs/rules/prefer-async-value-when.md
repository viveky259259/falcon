# prefer-async-value-when

**Category:** Provider/Riverpod
**Default severity:** info (enabled by default; `warning` in the `riverpod` preset)
**Status:** active

Flags `if` statements that hand-check an `AsyncValue`'s loading, error and data states. `.when(data:, error:, loading:)` forces every state to be handled.

## Bad

```dart
Widget build(BuildContext context, WidgetRef ref) {
  final user = ref.watch(userProvider);
  if (user.isLoading) {
    return const CircularProgressIndicator();
  } else if (user.hasError) {
    return const Text('error');
  }
  return Text(user.value!.name);
}
```

## Good

```dart
Widget build(BuildContext context, WidgetRef ref) {
  final user = ref.watch(userProvider);
  return user.when(
    data: (value) => Text(value.name),
    error: (error, stackTrace) => const Text('error'),
    loading: () => const CircularProgressIndicator(),
  );
}
```

## Notes

The check is textual, per `if` statement (including its `else` branches). It reports when the statement mentions two of the three states: `.isLoading` or `is AsyncLoading`, `.hasError` or `is AsyncError`, and `.hasValue` or `is AsyncData`. A check of only one state is not reported.
