# avoid-long-functions

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in `recommended`, `flutter`, `performance` and `ai-generated`, `error` in `strict`)
**Status:** active

Flags functions and methods longer than the maximum line count, measured from
the signature to the end of the body. Long functions are hard to read and test
and are usually doing more than one job.

## Bad

```dart
void big() {
  print(0);
  print(1);
  // ... 50 or more further statements
}
```

## Good

```dart
void big() {
  _stepOne();
  _stepTwo();
  _stepThree();
}
```

## Notes

The `max-lines` option sets the limit (default `50`). A function is reported
when its line count is greater than the limit, with a message such as
`Function 'big' has 57 lines (max: 50)`.
