# avoid-ref-read-inside-build

**Category:** Provider/Riverpod
**Default severity:** warning (enabled by default; `error` in the `riverpod` preset)
**Status:** active

Flags `ref.read` inside a `build` method. `ref.read` does not subscribe to the
provider, so the widget does not rebuild when the value changes; use
`ref.watch` in `build`.

## Bad

```dart
Widget build(BuildContext context) {
  final value = ref.read(myProvider);
  return Text(value);
}
```

## Good

```dart
Widget build(BuildContext context) {
  final value = ref.watch(myProvider);
  return Text(value);
}
```

## Notes

Reported: `ref.read` calls made directly in the body of a function or method named `build`. Not reported: `ref.read` inside a closure in `build`, such as an `onPressed: () => ref.read(...)` callback, which runs on an event rather than during the build and is the intended use of `ref.read`.
