# avoid-missing-enum-constant-in-map

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `strict` preset)
**Status:** active

Flags `switch` statements that have no `default:` clause, as a reminder to
handle every enum value. A newly added enum constant is silently ignored by a
switch that does not cover it.

## Bad

```dart
void show(Status status) {
  switch (status) {
    case Status.ok:
      print('ok');
      break;
    case Status.failed:
      print('failed');
      break;
  }
}
```

## Good

```dart
void show(Status status) {
  switch (status) {
    case Status.ok:
      print('ok');
      break;
    default:
      print('other');
  }
}
```

## Notes

Despite the name, the rule does not look at maps or know the enum's constants.
It reports any `switch` statement whose text does not contain `default:` and
that has between 1 and 10 `case` labels; larger switches are not reported. The
message states the number of cases found.
