# avoid-long-parameter-list

**Category:** Common
**Default severity:** warning (enabled by default; `warning` in the `recommended` preset, `error` in `strict`)
**Status:** active

Flags functions and methods with more parameters than the maximum. Long
parameter lists are easy to call wrongly; a parameter object is clearer.

## Bad

```dart
void createUser(String a, String b, String c, String d, String e) {}
```

## Good

```dart
class NewUser {
  const NewUser(this.name, this.email);
  final String name;
  final String email;
}

void createUser(NewUser user) {}
```

## Notes

The `max-params` option sets the limit (default `4`). A function is reported
when its parameter count is greater than the limit, with a message such as
`Function 'createUser' has 5 parameters (max: 4)`. Positional, optional and
named parameters are all counted.
