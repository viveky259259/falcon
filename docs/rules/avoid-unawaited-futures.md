# avoid-unawaited-futures

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `ai-generated` preset)
**Status:** active

Flags call statements that look like Future-returning calls but are neither
awaited nor wrapped in `unawaited()`. Fire-and-forget calls turn failures into
silent ones.

## Bad

```dart
void onSave() {
  saveProfile(user);
}
```

## Good

```dart
Future<void> onSave() async {
  await saveProfile(user);
}

void onTap() {
  unawaited(saveProfile(user));
}
```

## Notes

The rule works from the text of each expression statement, without type
resolution. A statement is treated as a Future call when:

- it contains `Future.delayed`, `Future.wait`, `Future.value`, `.then(`,
  `.whenComplete(` or `.catchError(`;
- the called method name (after removing a leading `_`) starts with `fetch`,
  `load`, `save`, `send`, `post`, `get`, `put`, `delete`, `upload`,
  `download`, `submit`, `request`, `init`, `connect`, `disconnect`,
  `authenticate`, `signIn`, `signOut` or `navigate`; or
- it calls a function declared in the same file as returning `Future` or with
  an `async` body.

Statements that start with `await ` or `unawaited(`, `super.` calls, and
assignments are not reported. The rule's own severity is `error`, but a rule
listed by name in the default config runs at `warning`.
