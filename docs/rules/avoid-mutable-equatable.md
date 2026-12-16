# avoid-mutable-equatable

**Category:** Equatable
**Default severity:** warning (enabled by default; `error` in the `strict` preset)
**Status:** active

Flags classes that use `Equatable` and declare a non-final field. Equality is
derived from `props`, so a field that can change after construction breaks the
equality contract.

## Bad

```dart
class User extends Equatable {
  String name;

  User(this.name);

  @override
  List<Object> get props => [name];
}
```

## Good

```dart
class User extends Equatable {
  final String name;

  const User(this.name);

  @override
  List<Object> get props => [name];
}
```

## Notes

A class is examined when its text contains `Equatable`. A member declaration is
accepted if its text starts with `final`, `static` or `const`, or if it is a
function-like declaration; otherwise it is reported, at most once per member.
The message names the class.
