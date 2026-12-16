# prefer-extracting-callbacks

**Category:** Common
**Default severity:** info (enabled by default; `warning` in the `strict` preset, `info` in `flutter`)
**Status:** active

Flags long inline callbacks on common event parameters. Extracting them into named methods keeps `build` methods readable and the logic testable.

## Bad

```dart
ElevatedButton(
  onPressed: () {
    validate();
    save();
    notify();
    close();
  },
  child: const Text('Save'),
)
```

## Good

```dart
ElevatedButton(
  onPressed: _handleSave,
  child: const Text('Save'),
)

void _handleSave() {
  validate();
  save();
  notify();
  close();
}
```

## Notes

Only named arguments whose name starts with one of `onPressed`, `onTap`, `onChanged`, `onSubmitted`, `onSaved`, `onLongPress`, `onDoubleTap`, `onDismissed`, `onRefresh` or `onSelected` are checked. An argument is reported when it spans more than four lines. It is not limited to `build` methods, contrary to the catalog description. The catalog lists this rule as `Warning`; the rule's own default is `info`.
