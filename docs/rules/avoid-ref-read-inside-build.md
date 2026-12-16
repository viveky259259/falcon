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

Every `ref.read` anywhere in the body of a function named `build` is reported,
including ones inside callbacks such as `onPressed`; the rule does not exempt
them.
