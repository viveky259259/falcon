# prefer-equatable

**Category:** Equatable
**Default severity:** info (enabled by default; `warning` in the `strict` preset)
**Status:** active

Flags classes that hand-write both `operator ==` and `hashCode`. Extending `Equatable` and listing `props` is shorter and keeps the two methods consistent.

## Bad

```dart
class Point {
  final int x;
  final int y;
  const Point(this.x, this.y);

  @override
  bool operator ==(Object other) =>
      other is Point && other.x == x && other.y == y;

  @override
  int get hashCode => Object.hash(x, y);
}
```

## Good

```dart
class Point extends Equatable {
  final int x;
  final int y;
  const Point(this.x, this.y);

  @override
  List<Object?> get props => [x, y];
}
```

## Notes

The check is textual per class: the class text must contain both `operator ==` and `get hashCode` and must not mention `Equatable` anywhere. The catalog lists this rule in both the Common and Equatable tables.
