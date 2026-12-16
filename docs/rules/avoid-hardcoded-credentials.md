# avoid-hardcoded-credentials

**Category:** Common
**Default severity:** warning (enabled by default; `error` in the `ai-generated` preset)
**Status:** active

Flags API keys, tokens, and passwords written into source as string literals.
Secrets committed to the repository leak with it and are hard to rotate.

## Bad

```dart
const apiKey = 'sk_live_abcdef1234567890';
```

## Good

```dart
const apiKey = String.fromEnvironment('API_KEY');
```

## Notes

- A line is reported when it assigns a non-empty string literal (`= '` or
  `= "`) and contains one of these names: `apiKey`, `api_key`, `apikey`,
  `API_KEY`, `secret`, `SECRET`, `secretKey`, `secret_key`, `password`,
  `PASSWORD`, `passwd`, `token`, `TOKEN`, `accessToken`, `access_token`,
  `authToken`, `auth_token`, `privateKey`, `private_key`, `clientSecret`,
  `client_secret`.
- Lines containing `''`, `""`, `TODO`, `FIXME`, `example` or `placeholder`
  are not reported by the name check.
- Regardless of variable name, string literals in these key formats are also
  reported: AWS access keys (`AKIA`/`ASIA`), Stripe live keys
  (`sk_live_`/`rk_live_`), GitHub tokens, Slack tokens, and PEM private key
  headers. Google `AIza...` keys are deliberately not matched.
- Each line is reported at most once. Comment lines are skipped, and so are
  files whose path contains `_test.dart`, `/test/` or `.g.dart`.
- The rule's own severity is `error`, but a rule listed by name in the default
  config runs at `warning`.
