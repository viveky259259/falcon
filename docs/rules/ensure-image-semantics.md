# ensure-image-semantics

**Category:** Flutter
**Default severity:** warning (not enabled by default and not part of any built-in preset; add it to `rules` in `falcon.yaml`)
**Status:** active

Flags `Image.asset`, `Image.network`, `Image.file` and `Image.memory` calls that have no `semanticLabel`. Screen readers cannot describe an unlabelled image.

## Bad

```dart
Widget build(BuildContext context) {
  return Image.asset('assets/logo.png');
}
```

## Good

```dart
Widget build(BuildContext context) {
  return Image.asset(
    'assets/logo.png',
    semanticLabel: 'Company logo',
  );
}
```

## Notes

The check is line-based: for each line containing one of the four constructors it looks at that line and the next seven for `semanticLabel` or `Semantics(`; if neither appears, the image is reported (one finding per line, column 1). Wrapping the image in a `Semantics(` widget placed within that window also satisfies it.
