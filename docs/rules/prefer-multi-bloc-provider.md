# prefer-multi-bloc-provider

**Category:** BLoC
**Default severity:** info (enabled by default; `info` in the `bloc` preset)
**Status:** active

Flags nested `BlocProvider` widgets. `MultiBlocProvider` flattens the nesting into a list and is easier to read.

## Bad

```dart
BlocProvider(
  create: (_) => AuthBloc(),
  child: BlocProvider(
    create: (_) => CartBloc(),
    child: const HomePage(),
  ),
)
```

## Good

```dart
MultiBlocProvider(
  providers: [
    BlocProvider(create: (_) => AuthBloc()),
    BlocProvider(create: (_) => CartBloc()),
  ],
  child: const HomePage(),
)
```

## Notes

The check is textual: it reports a `BlocProvider` whose enclosing node contains two or more `BlocProvider(` or `BlocProvider<` occurrences. Known limitation: in testing with the current build, the providers listed inside a `MultiBlocProvider` were also reported, because they share an enclosing list.
