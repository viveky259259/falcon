# avoid-emit-outside-bloc

**Category:** Bloc
**Default severity:** warning (enabled by default; `error` in the `bloc` preset)
**Status:** active

Flags `emit(...)` calls that are not inside a BLoC or Cubit class. State should
only be emitted by the BLoC that owns it, so outside code cannot bypass its
events.

## Bad

```dart
void resetCounter(CounterCubit cubit) {
  cubit.emit(0);
}
```

## Good

```dart
class CounterCubit extends Cubit<int> {
  CounterCubit() : super(0);

  void reset() => emit(0);
}
```

## Notes

A class counts as a BLoC or Cubit when its text contains `Bloc<`, `Cubit<`,
`extends Bloc` or `extends Cubit`. Any `emit(` call whose position falls inside
such a class is accepted; every other `emit(` call is reported.
