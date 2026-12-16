# no-magic-numbers

**Category:** Common
**Default severity:** info (enabled by default; `error` in the `strict` preset, `warning` in `ai-generated`)
**Status:** active

Flags numeric literals (integer, floating-point and hex) that appear inline instead of in a named constant. Unnamed numbers hide intent and are easy to get out of sync.

## Bad

```dart
bool isAdult(int age) => age >= 18;
```

## Good

```dart
const int adultAge = 18;

bool isAdult(int age) => age >= adultAge;
```

## Notes

Options (set on the rule in `falcon.yaml`):

- `allowed`: list of literal texts that are never reported. Default: `0`, `1`, `-1`, `2`, `0.0`, `1.0`. Setting it replaces the default list.
- `context_aware`: boolean, default `true`. When on, the rule also skips integers from a built-in list of well-known values (`8`, `16`, `24`, `32`, `60`, `64`, `100`, `128`, `255`, `256`, `360`, `365`, `512`, `1000`, `1024`, `2048`, `4096`, `1000000`, `10`), HTTP status codes (100 to 599) near `status`, `response` or `http`, and numbers inside `Duration`, `EdgeInsets`, `BorderRadius` or `Radius` expressions.

Literals that are the value of a named declaration are not reported: any literal inside a `const` initializer, a `final` whose whole initializer is the literal, and enum constants.

The catalog lists this rule as `Warning`; the rule's own default is `info`.
