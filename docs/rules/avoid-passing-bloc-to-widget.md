# avoid-passing-bloc-to-widget

**Category:** Bloc
**Default severity:** warning (enabled by default; `warning` in the `bloc` preset)
**Status:** active

Flags widgets that take a BLoC or Cubit as a parameter. Widgets should get it
from the tree with `BlocProvider` and `context.read`, so it can be provided and
replaced in one place.

## Bad

```dart
class CounterView extends StatelessWidget {
  const CounterView({super.key, required CounterBloc bloc});

  @override
  Widget build(BuildContext context) => const SizedBox();
}
```

## Good

```dart
class CounterView extends StatelessWidget {
  const CounterView({super.key});

  @override
  Widget build(BuildContext context) {
    final bloc = context.read<CounterBloc>();
    return const SizedBox();
  }
}
```

## Notes

Only classes whose text contains `StatelessWidget` or `StatefulWidget` are
examined. A parameter is reported when its text contains `Bloc `, `Bloc?`,
`Cubit ` or `Cubit?`, for example `CounterBloc bloc` or `CounterCubit? cubit`.
Any parameter declaration inside the widget class is checked, not only
constructor parameters, and `this.bloc` shorthand has no type text to match.
