# avoid-public-notifier-properties

**Category:** Provider/Riverpod
**Default severity:** warning (enabled by default; `warning` in the `riverpod` preset)
**Status:** active

Flags public mutable fields on Notifier classes. State should change only
through methods on the notifier, so every change goes through one place.

## Bad

```dart
class CounterNotifier extends StateNotifier<int> {
  CounterNotifier() : super(0);

  int lastValue = 0;
}
```

## Good

```dart
class CounterNotifier extends StateNotifier<int> {
  CounterNotifier() : super(0);

  int _lastValue = 0;
  int get lastValue => _lastValue;
}
```

## Notes

A class is examined when its text contains `Notifier` (which also matches
`StateNotifier` and `ChangeNotifier`). Members that start with `_`, `final`,
`static` or `@` are skipped, as are declarations starting with `final` or
`static`.
