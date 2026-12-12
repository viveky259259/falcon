# prefer-bloc-extensions

**Category:** BLoC
**Default severity:** info (enabled by default; `info` in the `bloc` preset)
**Status:** active

Flags `BlocProvider.of<T>(context)`. The `context.read<T>()`, `context.watch<T>()` and `context.select` extensions are shorter and make read-versus-watch intent explicit.

## Bad

```dart
final cart = BlocProvider.of<CartBloc>(context);
```

## Good

```dart
final cart = context.read<CartBloc>();
```

## Notes

Every occurrence of `BlocProvider.of` is reported, whatever the surrounding code. The message always suggests `context.read<T>()`; use `context.watch<T>()` instead when the widget should rebuild on state changes.
