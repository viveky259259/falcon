# avoid-nested-conditionals

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in `recommended`, `flutter` and `ai-generated`, `error` in `strict`)
**Status:** active

Flags functions whose control flow is nested deeper than the maximum depth.
Deeply nested code is hard to follow; early returns or extracted functions
read better.

## Bad

```dart
void run(bool a, bool b, bool c, bool d, bool e, bool f) {
  if (a) {
    if (b) {
      if (c) {
        if (d) {
          if (e) {
            if (f) {
              work();
            }
          }
        }
      }
    }
  }
}
```

## Good

```dart
void run(bool a, bool b) {
  if (!a || !b) return;
  work();
}
```

## Notes

The `max-depth` option sets the limit (default `5`). The depth counts nested
`if`, `for`, `while`, `do`, `switch`, `try`, `catch` and conditional (`?:`)
constructs inside a function body. A function is reported when its deepest
nesting is greater than the limit, with a message such as
`Function 'run' has nesting depth of 6 (max: 5)`.
