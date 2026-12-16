# avoid-non-ascii-symbols

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in the `strict` preset)
**Status:** active

Flags non-ASCII characters outside string literals, such as an accented letter
in an identifier. They are hard to type and easy to confuse with look-alike
ASCII characters.

## Bad

```dart
void testFunctiön() {}
```

## Good

```dart
void testFunction() {}
```

## Notes

The check is line-based and reports the first non-ASCII character on each line
that falls outside a quoted string. Lines that start with `//` or `///` are
skipped. A comment that follows code on the same line is not recognised, so a
non-ASCII character there is reported.
