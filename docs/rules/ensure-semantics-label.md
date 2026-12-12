# ensure-semantics-label

**Category:** Flutter
**Default severity:** warning (not enabled by default and not part of any built-in preset; add it to `rules` in `falcon.yaml`)
**Status:** active

Flags interactive widgets (`GestureDetector`, `InkWell`, `InkResponse`, `IconButton`) that have no accessible label. Screen-reader users cannot tell what an unlabelled tap target does.

## Bad

```dart
Widget build(BuildContext context) {
  return IconButton(
    onPressed: () {},
    icon: Icon(Icons.add),
  );
}
```

## Good

```dart
Widget build(BuildContext context) {
  return IconButton(
    onPressed: () {},
    tooltip: 'Add item',
    icon: Icon(Icons.add),
  );
}
```

## Notes

The check is line-based: for each line containing `GestureDetector(`, `InkWell(`, `InkResponse(` or `IconButton(` it looks at that line and the next nine for `Semantics(`, `semanticsLabel` or `tooltip:`. If none appears, one finding is reported at column 1 of that line. A `Semantics(` wrapper only counts if it appears after the widget's opening line, inside that window.
