# avoid-expanded-as-spacer

**Category:** Flutter
**Default severity:** info (enabled by default; `error` in `strict`, `warning` in `flutter` and `performance`)
**Status:** active

Flags an `Expanded` whose only content is an empty `Container()` or
`SizedBox()`. `Spacer()` expresses the same thing directly.

## Bad

```dart
Row(
  children: [
    Text('a'),
    Expanded(child: SizedBox()),
    Text('b'),
  ],
)
```

## Good

```dart
Row(
  children: [
    Text('a'),
    Spacer(),
    Text('b'),
  ],
)
```

## Notes

An `Expanded` is reported when its only arguments are `child:` (and optionally
`flex:`, which `Spacer` also takes) and the child is `SizedBox()`,
`Container()` or `SizedBox.shrink()` with no arguments, `const` or not. A box
with any argument, such as `SizedBox(height: 4)` or `Container(color: ...)`,
is not empty and is not reported.
