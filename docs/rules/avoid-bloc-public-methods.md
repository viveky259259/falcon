# avoid-bloc-public-methods

**Category:** Bloc
**Default severity:** warning (enabled by default; `warning` in the `bloc` preset)
**Status:** active

Flags public methods on BLoC classes. A BLoC should be driven by events passed
to `add`, not by methods that callers invoke directly.

## Bad

```dart
class CounterBloc extends Bloc<CounterEvent, int> {
  CounterBloc() : super(0);

  void increment() => add(Increment());
}
```

## Good

```dart
class CounterBloc extends Bloc<CounterEvent, int> {
  CounterBloc() : super(0) {
    on<Increment>((event, emit) => emit(state + 1));
  }
}

// Callers use: context.read<CounterBloc>().add(Increment());
```

## Notes

- A class is treated as a BLoC when its text contains `Bloc<` or
  `extends Bloc`. Classes that only extend `Cubit` are not matched by this
  test.
- Skipped methods: names starting with `_`, `build`, `close`, `onEvent`,
  `onTransition`, `onError`, `onChange`, and any method annotated with
  `@override` or `@visibleForTesting`.
