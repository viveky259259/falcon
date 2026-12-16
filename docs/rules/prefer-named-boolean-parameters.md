# prefer-named-boolean-parameters

**Category:** Common
**Default severity:** info (enabled by default; `warning` in the `ai-generated` preset)
**Status:** active

Flags parameter lists with two or more positional `bool` parameters. Call sites like `update(true, false)` do not say what each flag means.

## Bad

```dart
void update(String id, bool notify, bool force) {}
```

## Good

```dart
void update(String id, {bool notify = true, bool force = false}) {}
```

## Notes

The check is textual: a parameter list that contains no `{` and has two or more comma-separated entries containing `bool ` is reported once, at the list. A single positional `bool` is not reported, and any list that already has a named-parameter block is skipped. The catalog lists this rule as `Warning`; the rule's own default is `info`.
