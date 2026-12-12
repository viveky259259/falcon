# Rule Catalog

Falcon includes 61+ lint rules across 7 categories.

## Common Rules

| Rule | Severity | Description |
|---|---|---|
| [`avoid-dynamic`](rules/avoid-dynamic.md) | Warning | Avoid using `dynamic` type — prefer explicit types |
| [`avoid-empty-catch`](rules/avoid-empty-catch.md) | Warning | Don't leave catch blocks empty — exceptions are silently swallowed |
| [`avoid-global-state`](rules/avoid-global-state.md) | Error | Avoid top-level mutable state |
| [`avoid-hardcoded-credentials`](rules/avoid-hardcoded-credentials.md) | Warning | No API keys, tokens, or passwords in source code |
| [`avoid-late-keyword`](rules/avoid-late-keyword.md) | Warning | Avoid `late` — prefer nullable types or constructor init |
| [`avoid-long-functions`](rules/avoid-long-functions.md) | Warning | Functions over 50 lines should be decomposed |
| [`avoid-long-parameter-list`](rules/avoid-long-parameter-list.md) | Warning | Max 4 parameters per function |
| [`avoid-nested-conditionals`](rules/avoid-nested-conditionals.md) | Warning | Max nesting depth for readability |
| [`avoid-non-ascii-symbols`](rules/avoid-non-ascii-symbols.md) | Warning | Use ASCII identifiers |
| [`avoid-print-in-production`](rules/avoid-print-in-production.md) | Warning | Use logging framework instead of print() |
| [`avoid-throw-in-catch-block`](rules/avoid-throw-in-catch-block.md) | Error | Don't throw in catch blocks |
| [`avoid-unawaited-futures`](rules/avoid-unawaited-futures.md) | Warning | Always await or wrap in unawaited() |
| [`avoid-unnecessary-type-assertions`](rules/avoid-unnecessary-type-assertions.md) | Warning | Remove redundant `is` checks |
| [`avoid-unnecessary-type-casts`](rules/avoid-unnecessary-type-casts.md) | Warning | Remove redundant `as` casts |
| [`avoid-unused-parameters`](rules/avoid-unused-parameters.md) | Warning | Remove or use all parameters |
| [`binary-expression-operand-order`](rules/binary-expression-operand-order.md) | Info | Literal on the right side |
| [`double-literal-format`](rules/double-literal-format.md) | Info | Consistent double formatting |
| [`newline-before-return`](rules/newline-before-return.md) | Info | Blank line before return statement |
| [`no-magic-numbers`](rules/no-magic-numbers.md) | Warning | Extract constants for magic numbers |
| [`prefer-correct-identifier-length`](rules/prefer-correct-identifier-length.md) | Warning | Identifiers min 3 chars |
| [`prefer-first-last`](rules/prefer-first-last.md) | Info | Use .first/.last instead of [0] |
| [`prefer-match-file-name`](rules/prefer-match-file-name.md) | Warning | Class name should match file name |
| [`prefer-named-boolean-parameters`](rules/prefer-named-boolean-parameters.md) | Warning | Named params for boolean arguments |
| [`prefer-specific-catch-type`](rules/prefer-specific-catch-type.md) | Warning | Use `on SpecificException` not `catch (e)` |
| [`prefer-trailing-comma`](rules/prefer-trailing-comma.md) | Warning | Trailing commas in multi-line constructs |
| [`avoid-cascade-after-if-null`](rules/avoid-cascade-after-if-null.md) | Warning | Cascade after ?? is confusing |
| [`avoid-collection-methods-with-unrelated-types`](rules/avoid-collection-methods-with-unrelated-types.md) | Warning | Type-safe collection methods |
| [`avoid-double-negation`](rules/avoid-double-negation.md) | Warning | Simplify `!!` |
| [`avoid-duplicate-exports`](rules/avoid-duplicate-exports.md) | Warning | No duplicate exports |
| [`avoid-missing-enum-constant-in-map`](rules/avoid-missing-enum-constant-in-map.md) | Warning | All enum values in map |
| [`avoid-top-level-members-in-tests`](rules/avoid-top-level-members-in-tests.md) | Warning | Keep test helpers scoped |
| [`prefer-const-constructors`](rules/prefer-const-constructors.md) | Warning | Use const where possible for performance |
| [`prefer-extracting-callbacks`](rules/prefer-extracting-callbacks.md) | Warning | Extract callbacks from build methods |
| [`prefer-equatable`](rules/prefer-equatable.md) | Info | Use Equatable for value object classes |

## Flutter Rules

| Rule | Severity | Description |
|---|---|---|
| [`avoid-returning-widgets`](rules/avoid-returning-widgets.md) | Warning | Return widget class, not method |
| [`avoid-unnecessary-setstate`](rules/avoid-unnecessary-setstate.md) | Error | Don't setState unnecessarily |
| [`avoid-expanded-as-spacer`](rules/avoid-expanded-as-spacer.md) | Info | Use Spacer() instead of Expanded(SizedBox()) |
| [`ensure-dispose-lifecycle`](rules/ensure-dispose-lifecycle.md) | Error | Dispose controllers and FocusNodes |
| [`ensure-stream-subscription-cancel`](rules/ensure-stream-subscription-cancel.md) | Error | Cancel StreamSubscriptions in dispose |
| [`avoid-excessive-widget-nesting`](rules/avoid-excessive-widget-nesting.md) | Warning | Max widget nesting depth |
| [`ensure-semantics-label`](rules/ensure-semantics-label.md) | Warning | Interactive widgets need Semantics |
| [`ensure-image-semantics`](rules/ensure-image-semantics.md) | Warning | Images need semanticLabel |
| [`ensure-touch-target-size`](rules/ensure-touch-target-size.md) | Info | Min 48x48dp touch targets (WCAG 2.5.5) |

## Widget & Performance Rules

| Rule | Severity | Description |
|---|---|---|
| `widget-rebuild` | Warning/Error | Detects MediaQuery.of/Theme.of in build, setState in build |
| `build-method-complexity` | Warning | Build methods over 80 lines should be split |
| `async-void` | Warning | Async functions returning void — exceptions unhandled |
| `unawaited-future` | Warning | Future chain without await — errors silently swallowed |
| `await-in-loop` | Info | Await inside loop — consider Future.wait() |

## BLoC Rules

| Rule | Severity | Description |
|---|---|---|
| [`avoid-bloc-public-methods`](rules/avoid-bloc-public-methods.md) | Warning | BLoC methods should be private |
| [`avoid-emit-outside-bloc`](rules/avoid-emit-outside-bloc.md) | Error | Don't emit outside BLoC class |
| [`avoid-passing-bloc-to-widget`](rules/avoid-passing-bloc-to-widget.md) | Warning | Use BlocProvider, not constructor |
| [`prefer-bloc-extensions`](rules/prefer-bloc-extensions.md) | Info | Use extension methods |
| [`prefer-multi-bloc-provider`](rules/prefer-multi-bloc-provider.md) | Info | Combine nested BlocProviders |

## Provider/Riverpod Rules

| Rule | Severity | Description |
|---|---|---|
| [`avoid-public-notifier-properties`](rules/avoid-public-notifier-properties.md) | Warning | Keep notifier state private |
| [`avoid-ref-read-inside-build`](rules/avoid-ref-read-inside-build.md) | Error | Use ref.watch in build |
| [`avoid-watch-outside-build`](rules/avoid-watch-outside-build.md) | Error | Don't ref.watch outside build |
| [`prefer-async-value-when`](rules/prefer-async-value-when.md) | Info | Use AsyncValue.when pattern |
| [`prefer-ref-read-for-methods`](rules/prefer-ref-read-for-methods.md) | Info | Use ref.read for method calls |

## Equatable Rules

| Rule | Severity | Description |
|---|---|---|
| [`always-override-equals-and-hashcode`](rules/always-override-equals-and-hashcode.md) | Warning | Override both or neither |
| [`avoid-mutable-equatable`](rules/avoid-mutable-equatable.md) | Warning | Equatable props should be final |
| [`prefer-equatable`](rules/prefer-equatable.md) | Info | Use Equatable for value objects |

## Behavioral Rules

Lifecycle and async mistakes that AI tools commonly make. All six are on by
default at Warning, and at Error in the `ai-generated` and `strict` presets.
`dispose-not-called` and `set-state-after-dispose` resolve class hierarchies
across files, so their findings are most complete when Falcon analyzes the
whole project.

| Rule | Severity | Description |
|---|---|---|
| [`dispose-not-called`](rules/dispose-not-called.md) | Warning | A State or other owner creates a controller, subscription, or focus node and never disposes it. See [docs](rules/dispose-not-called.md) |
| [`set-state-after-dispose`](rules/set-state-after-dispose.md) | Warning | `setState` is reachable after the State may have been disposed, for example after an `await`. See [docs](rules/set-state-after-dispose.md) |
| [`unawaited-future-in-build`](rules/unawaited-future-in-build.md) | Warning | Fire-and-forget Future work started inside `build()`. See [docs](rules/unawaited-future-in-build.md) |
| [`fake-mounted-check`](rules/fake-mounted-check.md) | Warning | An `if (mounted)` block awaits and then uses context without re-checking `mounted`. See [docs](rules/fake-mounted-check.md) |
| [`silent-catch`](rules/silent-catch.md) | Warning | Empty or comment-only catch blocks. See [docs](rules/silent-catch.md) |
| [`riverpod-scope-leak`](rules/riverpod-scope-leak.md) | Warning | Providers, subscriptions, or containers escape their `ProviderScope` or lifecycle. See [docs](rules/riverpod-scope-leak.md) |

## Unused Code Detection

| Check | Description |
|---|---|
| `unused-code` | Declarations not referenced anywhere |
| `unused-file` | Files not imported by any other file |
| `unused-params` | Method/function parameters never used |
| `dead-code` | Unreachable code after return/throw |
| `unused-l10n` | Localization keys in ARB files with no usage |
| `unused-confidence` | Confidence scoring for unused code findings |

## Presets

Use `--preset` to apply a curated rule set:

```bash
falcon check --preset ai-generated    # 26 rules for AI-generated code
falcon check --preset strict          # 39 rules at max severity
falcon check --preset recommended     # 14 balanced rules
falcon check --preset flutter         # 9 Flutter-specific rules
falcon check --preset riverpod        # 8 Riverpod rules
falcon check --preset bloc            # 8 BLoC rules
falcon check --preset performance     # 6 performance rules
```
