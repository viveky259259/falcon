# prefer-first-last

**Category:** Common
**Default severity:** info (enabled by default; `info` in the `strict` preset)
**Status:** active

Flags `list[0]` and `list[list.length - 1]`. `.first` and `.last` state the intent and avoid off-by-one mistakes.

## Bad

```dart
final first = items[0];
final last = items[items.length - 1];
```

## Good

```dart
final first = items.first;
final last = items.last;
```

## Notes

Autofix: supported. Falcon's syntax-bounded fixes rewrite `[0]` to `.first`, `[x.length - 1]` to `.last` and `.elementAt(0)` to `.first`. An index that is being written to (`list[0] = value`, `+=`, `++`, `--`) is not rewritten.

The check is textual: any index expression ending in `[0]` or containing `.length - 1]` is reported, regardless of whether the receiver is an `Iterable`.
