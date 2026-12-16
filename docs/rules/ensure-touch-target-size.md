# ensure-touch-target-size

**Category:** Flutter
**Default severity:** info (not enabled by default and not part of any built-in preset; add it to `rules` in `falcon.yaml`)
**Status:** active

Flags tappable `SizedBox` or `Container` widgets whose literal `width` or `height` is below 48 logical pixels, the minimum touch target size (WCAG 2.5.5). Small targets are hard to hit for many users.

## Bad

```dart
SizedBox(
  width: 24,
  height: 24,
  child: GestureDetector(onTap: () {}, child: icon),
)
```

## Good

```dart
SizedBox(
  width: 48,
  height: 48,
  child: GestureDetector(onTap: () {}, child: icon),
)
```

## Notes

The check is line-based: for each line containing `SizedBox(` or `Container(` it reads that line and the next four. It reports when that window contains `onTap`, `onPressed` or `GestureDetector` and a `width:` or `height:` whose leading numeric literal is below 48. Only the first `width:` and the first `height:` in the window are read, and non-literal values (such as constants) are ignored.
