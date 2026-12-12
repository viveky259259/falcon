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
    Expanded(SizedBox()),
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

The check is textual: the node containing the `Expanded` identifier must
contain `Container()` or `SizedBox()` and must not contain `width:`, `height:`
or `child:`. Because the usual form `Expanded(child: SizedBox())` contains
`child:`, it is excluded; the rule only matches the positional form shown above.
