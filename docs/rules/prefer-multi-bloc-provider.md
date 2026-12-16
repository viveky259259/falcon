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

A `BlocProvider` is reported when its `child:` argument is another
`BlocProvider`; the outer provider is reported once per nesting level. The
providers listed in a `MultiBlocProvider`'s `providers:` list are siblings, not
nested, and are not reported.
