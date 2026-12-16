# avoid-unnecessary-setstate

**Category:** Flutter
**Default severity:** warning (enabled by default; `error` in every built-in preset that includes it: `recommended`, `strict`, `flutter`, `riverpod`, `bloc`, `performance` and `ai-generated`)
**Status:** active

Flags calls to `setState` inside the `initState`, `didChangeDependencies`, `dispose` and `deactivate` lifecycle methods. Calling `setState` there is redundant or illegal and can cause extra rebuilds or framework errors.

## Bad

```dart
class _CounterState extends State<Counter> {
  int count = 0;

  @override
  void initState() {
    super.initState();
    setState(() {
      count = 1;
    });
  }
}
```

## Good

```dart
class _CounterState extends State<Counter> {
  int count = 0;

  @override
  void initState() {
    super.initState();
    count = 1; // state is rebuilt anyway on first build
  }
}
```

## Notes

The check is syntactic: it reports `setState(...)` calls made directly in the body of a method named `initState`, `didChangeDependencies`, `dispose` or `deactivate`. Calls inside a closure defined there, such as a listener registered in `initState` (`controller.addListener(() => setState(...))`) or a future callback, run later and are not reported.

The catalog lists this rule as `Error`; the rule's own default is `warning` (presets raise it to `error`).
