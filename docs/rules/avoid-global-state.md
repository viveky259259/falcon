# avoid-global-state

**Category:** Common
**Default severity:** warning (enabled by default; `error` in `strict` and `ai-generated`)
**Status:** active

Flags top-level variables declared with `var`. Mutable global state makes code
harder to test and reason about, and any file can change it.

## Bad

```dart
var globalCounter = 0;
```

## Good

```dart
final safeGlobal = 'ok';
const alsoSafe = 42;
```

## Notes

Only top-level declarations that start with `var` are reported. A top-level
variable declared with an explicit type but no `final` or `const`, such as
`int counter = 0;`, is not matched by this check.
