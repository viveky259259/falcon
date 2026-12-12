# prefer-const-constructors

**Category:** Common
**Default severity:** info (enabled by default; `info` in `recommended`, `riverpod` and `bloc`, `warning` in `strict`, `flutter` and `ai-generated`, `error` in `performance`)
**Status:** active

Flags constructor calls that could be `const` because every argument is a compile-time constant. Const widgets are created once and let Flutter skip rebuilding them.

## Bad

```dart
Widget build(BuildContext context) {
  return Column(
    children: [
      Text('Hello'),
      SizedBox(height: 8),
    ],
  );
}
```

## Good

```dart
Widget build(BuildContext context) {
  return Column(
    children: [
      const Text('Hello'),
      const SizedBox(height: 8),
    ],
  );
}
```

## Notes

Only a fixed set of types is checked: `Text`, `Icon`, `SizedBox`, `Spacer`, `Divider`, `EdgeInsets`, `BorderRadius`, `Duration`, `Offset`, `Size`, `Radius` and `Color`. Named constructors that are not const (such as `BorderRadius.circular`, `Color.lerp` and `Offset.fromDirection`) are skipped.

A call counts as constant when every argument is a number, bool, `null`, a string without interpolation, an `UpperCase.member` reference such as `Colors.red`, an identifier shaped like `kName`, another eligible constructor call with constant arguments, or a `const` expression. Calls already inside a `const` expression, `const` collection or `const` declaration are skipped, and a nested call is reported once with its outer call.

The catalog lists this rule as `Warning`; the rule's own default is `info`.
