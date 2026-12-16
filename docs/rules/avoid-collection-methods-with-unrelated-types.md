# avoid-collection-methods-with-unrelated-types

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `strict` preset)
**Status:** active

Intended to flag `contains`, `remove`, `indexOf` and `lookup` calls whose
literal argument cannot match the collection's element type, such as passing an
`int` to a list of `String`. Those calls compile but never find anything.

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

The implementation is a narrow text heuristic, not a type check. It only looks
at the text of the call itself (for example `.contains(1)`), not at the
receiver's declared type. It reports a numeric literal argument only if that
call text contains `String`, a quoted string argument only if it contains
`int`, and a `true`/`false` argument only if it contains `String` or `int`.
Because the receiver is not in that text, the Bad example above is not
guaranteed to be reported, and a string literal that merely contains `int`
(for example `list.contains('point')`) can be.
