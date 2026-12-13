# avoid-missing-enum-constant-in-map

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `strict` preset)
**Status:** active

Flags a map literal keyed by an enum's constants, and a `switch` statement
over them with no `default`, when some constants are left out. A newly added
enum constant is silently missing from such a map or switch.

## Bad

```dart
enum Status { ok, failed, pending }

const labels = {
  Status.ok: 'OK',
  Status.failed: 'Failed',
};
```

## Good

```dart
enum Status { ok, failed, pending }

const labels = {
  Status.ok: 'OK',
  Status.failed: 'Failed',
  Status.pending: 'Pending',
};
```

## Notes

Only enums declared in the same file are checked, since their constants are
known without type resolution. A map is checked when every key is
`Enum.constant` for one such enum; maps with spreads or collection `if`/`for`
elements are skipped. A `switch` statement is checked when every case is
`Enum.constant` for one such enum; a `default:` or wildcard case means every
value is handled. The message names the missing constants.
