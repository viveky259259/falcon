# ensure-dispose-lifecycle

**Category:** Flutter
**Default severity:** error as the rule's own default; runs as `warning` when enabled by name only (as in the default config), and as `error` in the `ai-generated` preset (enabled by default)
**Status:** active

Flags `State` classes that create controllers, focus nodes, timers or stream subscriptions but declare no `dispose()` method at all. Undisposed resources leak memory and keep listeners alive after the widget is gone.

## Bad

```dart
class _FormState extends State<Form> {
  final TextEditingController controller = TextEditingController();

  @override
  Widget build(BuildContext context) => Container();
}
```

## Good

```dart
class _FormState extends State<Form> {
  final TextEditingController controller = TextEditingController();

  @override
  void dispose() {
    controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Container();
}
```

## Notes

The rule looks at classes whose text contains `State<`, and at lines in them that mention one of `TextEditingController`, `ScrollController`, `AnimationController`, `TabController`, `FocusNode`, `PageController`, `StreamSubscription` or `Timer` together with `late` or `final` (or that start with the type name). It reports one finding per such line when the class has no `dispose(` method.

It only checks that a `dispose` method exists, not that each resource is actually disposed inside it; see `dispose-not-called` for the resolver-backed check. Classes that do not extend a `State<...>` are not checked.
