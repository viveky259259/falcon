# prefer-match-file-name

**Category:** Common
**Default severity:** info (enabled by default; `info` in the `recommended` preset, `warning` in `strict`)
**Status:** active

Flags a file whose single class or enum name does not match the file name converted from `snake_case` to `PascalCase`. Matching names make declarations easy to find.

## Bad

```dart
// lib/user_profile.dart
class Profile {}
```

## Good

```dart
// lib/user_profile.dart
class UserProfile {}
```

## Notes

The rule only runs when the file contains exactly one class or enum declaration (nested ones are counted); files with several declarations are never reported. Mixins are not checked, although the rule description mentions them.

Private names such as `_ProfileState` never match the expected name, so a lone private class in a file is reported. The catalog lists this rule as `Warning`; the rule's own default is `info`.
