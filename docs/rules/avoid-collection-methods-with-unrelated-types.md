# avoid-collection-methods-with-unrelated-types

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `strict` preset)
**Status:** active

Flags `contains`, `remove`, `indexOf` and `lookup` calls whose literal
argument cannot match the collection's element type, such as passing an `int`
to a list of `String`. Those calls compile but never find anything.

## Bad

```dart
final names = <String>['ana', 'bo'];
final found = names.contains(1);
```

## Good

```dart
final names = <String>['ana', 'bo'];
final found = names.contains('ana');
```

## Notes

The receiver must be a variable, field or parameter declared in the same file
with an explicit type (`List<String> names`, `Set<int> ids`,
`Map<String, int> m`) or a typed literal initializer (`<String>[...]`). A name
declared more than once with different types is skipped. The argument must be
an `int`, `double`, `String` or `bool` literal, and the element type `int`,
`double`, `num`, `String` or `bool` (nullable or not); other element types are
given the benefit of the doubt. `List`, `Iterable` and `Queue` are checked for
`contains`, `remove` and `indexOf`, `Set` for `contains`, `remove` and
`lookup`, and `Map` for `remove` against its key type.
