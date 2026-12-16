# always-override-equals-and-hashcode

**Category:** Equatable
**Default severity:** warning (enabled by default; `warning` in the `recommended` preset, `error` in `strict`)
**Status:** active

Flags a class that overrides `==` without `hashCode`, or `hashCode` without
`==`. Objects that are equal must have equal hash codes, or they misbehave in
sets and map keys.

## Bad

```dart
class Point {
  final int x;
  Point(this.x);

  @override
  bool operator ==(Object other) => other is Point && other.x == x;
}
```

## Good

```dart
class Point {
  final int x;
  Point(this.x);

  @override
  bool operator ==(Object other) => other is Point && other.x == x;

  @override
  int get hashCode => x.hashCode;
}
```

## Notes

The check is textual: it looks for `operator ==` and `get hashCode` in the
text of each class declaration. The finding is reported on the class, naming it
and saying which of the two is missing.
