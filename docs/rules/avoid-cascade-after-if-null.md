# avoid-cascade-after-if-null

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `strict` preset)
**Status:** active

Flags a cascade (`..`) that follows an if-null (`??`) operator in the same
expression. The cascade binds to the right operand only, so the result is
usually not what the author meant.

## Bad

```dart
final items = cached ?? <int>[]..add(1);
```

## Good

```dart
final items = cached ?? <int>[];
items.add(1);
```

## Notes

The check is textual: a finding is reported when the enclosing node's text
contains `??` before the cascade section. A cascade on a parenthesized
`(a ?? b)..add(1)` can therefore also be reported.
