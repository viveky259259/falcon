# prefer-trailing-comma

**Category:** Common
**Default severity:** info (enabled by default; `info` in `recommended`, `flutter`, `performance` and `ai-generated`, `warning` in `strict`)
**Status:** active

Flags multi-line parameter and argument lists whose last item has no trailing comma. Trailing commas make `dart format` keep one item per line and keep diffs small.

## Bad

```dart
void configure(
  String name,
  int retries
) {}

void run() {
  configure(
    'job',
    3
  );
}
```

## Good

```dart
void configure(
  String name,
  int retries,
) {}

void run() {
  configure(
    'job',
    3,
  );
}
```

## Notes

Only lists that span more than one line are checked. An argument list whose last argument is a closure with a block body or a collection literal that hugs the parentheses (`setState(() {\n...\n});`) is skipped, as `dart format` leaves those without a comma. The catalog lists this rule as `Warning`; the rule's own default and the default config use `info`.

Autofix: supported. Falcon's syntax-bounded fixes insert the missing comma.
