# ensure-stream-subscription-cancel

**Category:** Flutter
**Default severity:** error as the rule's own default; runs as `warning` when enabled by name only (as in the default config), and as `error` in the `ai-generated` preset (enabled by default)
**Status:** active

Flags `State` classes that hold a `StreamSubscription` or call `.listen(` but never cancel it in `dispose()`. A subscription left running keeps the widget alive and keeps delivering events after it is gone.

## Bad

```dart
class _FeedState extends State<Feed> {
  late StreamSubscription<int> sub;

  @override
  void initState() {
    super.initState();
    sub = stream.listen((value) {});
  }
}
```

## Good

```dart
class _FeedState extends State<Feed> {
  late StreamSubscription<int> sub;

  @override
  void initState() {
    super.initState();
    sub = stream.listen((value) {});
  }

  @override
  void dispose() {
    sub.cancel();
    super.dispose();
  }
}
```

## Notes

The check is textual and per class: a class containing `State<` is reported when it mentions `StreamSubscription` or `.listen(` and its text lacks either a `.cancel()` call or a `dispose(` method. Only the first matching line in the class is reported. It does not verify that the `.cancel()` call is inside `dispose()` or applies to the right subscription.
