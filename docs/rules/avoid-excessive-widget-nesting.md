# avoid-excessive-widget-nesting

**Category:** Flutter
**Default severity:** warning (enabled by default; `warning` in the `ai-generated` preset)
**Status:** active

Flags `build` methods whose widget tree is nested more than 10 levels deep.
Deep trees are hard to read and are usually a sign that sub-widgets should be
extracted.

## Bad

```dart
class Deep extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: EdgeInsets.zero,
      child: Center(
        child: Column(
          children: [
            Row(
              children: [
                Expanded(
                  child: Container(
                    child: Padding(
                      padding: EdgeInsets.zero,
                      child: Center(
                        child: Opacity(
                          opacity: 1,
                          child: Align(
                            child: Text('deep'),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
```

## Good

```dart
class Shallow extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    return const Padding(
      padding: EdgeInsets.zero,
      child: _Content(),
    );
  }
}
```

## Notes

- The threshold is fixed at 10 and is not configurable. A finding is reported
  when the depth is greater than 10, at the line of the `build` method.
- Depth is measured by counting unmatched `(` characters line by line inside
  `build`, so nested calls and arguments count as well as widgets. A
  `build` method is closed at the first line consisting only of `}` at
  parenthesis depth 0.
- Only classes whose text contains `Widget` or `State<` are examined.
