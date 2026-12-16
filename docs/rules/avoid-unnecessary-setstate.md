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

The check is syntactic: it looks for the identifier `setState` while walking a method whose name is one of the four lifecycle methods above.

Known limitation: in testing with the current build, `setState` inside `initState` and `dispose` was not reported, so this rule may not fire on the example above. The catalog lists this rule as `Error`; the rule's own default is `warning` (presets raise it to `error`).
