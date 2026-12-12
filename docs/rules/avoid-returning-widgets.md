# avoid-returning-widgets

**Category:** Flutter
**Default severity:** warning (enabled by default; `warning` in `recommended`, `flutter`, `riverpod`, `bloc` and `ai-generated`, `error` in `strict` and `performance`)
**Status:** active

Flags methods that return a widget. Helper methods rebuild with their parent
and cannot be `const`; a separate widget class gives Flutter a boundary to
skip rebuilds.

## Bad

```dart
class Screen extends StatelessWidget {
  const Screen({super.key});

  Widget _buildHeader() {
    return const Text('Header');
  }

  @override
  Widget build(BuildContext context) => _buildHeader();
}
```

## Good

```dart
class _Header extends StatelessWidget {
  const _Header();

  @override
  Widget build(BuildContext context) => const Text('Header');
}

class Screen extends StatelessWidget {
  const Screen({super.key});

  @override
  Widget build(BuildContext context) => const _Header();
}
```

## Notes

Methods named `build` are skipped. A method is reported when its return type is
one of: `Widget`, `StatelessWidget`, `StatefulWidget`, `Container`, `Row`,
`Column`, `Stack`, `Scaffold`, `Text`, `Icon`, `Image`, `ListView`, `GridView`,
`Card`, `AppBar`, `Padding`, `Center`, `Expanded`, `Flexible`, `SizedBox`,
`Align`. Other widget return types are not recognised.
