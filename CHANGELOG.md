# Changelog

## Unreleased

### Added

- Linux ARM64 (`aarch64-unknown-linux-gnu`) release builds: `falcon-<version>-linux-arm64.tar.gz` ships with every release, and the install script, npm package and `cargo binstall` pick it up.
- Doc pages for every lint rule in `docs/rules/`.

### Changed

- Source files are kept under the 500-line limit: inline test modules moved to their own files and large modules split by concern. No behaviour change.

## 0.8.1 (2026-12-12)

0.8.0 could not be published to crates.io: the crate left out two files it reads at build time. This release adds them.

### Added

- Falcon also installs as `falcon-flutter`, the same CLI under a name no other tool uses. [Dart Falcon](https://github.com/JacobDevelops/dart_falcon), a different Dart/Flutter linter, also installs a `falcon` binary with `check` and `lsp` commands, so whichever comes first on `PATH` ran. The release archives, install scripts, Homebrew formula and npm package include it; the install scripts and Homebrew skip it for releases that do not have it.

### Fixed

- The crates.io package now includes `src/session_log/report.html` and `src/runtime/interact/helper.dart`, which the build reads; without them `cargo install falcon-flutter` could not build 0.8.0.
- The pre-commit hook template suggested `cargo install falcon`, a different crate; it now says `cargo install falcon-flutter`, and runs `falcon-flutter` when installed.

## 0.8.0 (2026-12-05)

JSON reports now carry a schema version, `falcon.yaml` typos are reported instead of silently ignored, `falcon-mcp` records sessions and tells agents how to use all of its tools, and every command was tested against real projects and fixed. Some changes can alter existing output:

- JSON from `check`, `review` and `score` gains `schema_version`, `kind` and `falcon_version` at the top level; existing keys are unchanged.
- Unknown keys and rule names in `falcon.yaml` print warnings on stderr, and fail only with `FALCON_STRICT_CONFIG=1`.
- A rule listed by name alone in `falcon.yaml` runs at its own default severity, so 18 style rules that default to Info are no longer reported as warnings.
- Many `falcon x` commands given a path that does not exist now fail instead of exiting 0.
- `interact` returns what changed on screen by default instead of the whole screen; pass `screen: full` for the old list.
- `falcon-lsp` advertises `falcon.server.fixAll` and `falcon.server.analyze`; the old ids are still accepted.

### Added

- JSON output from `falcon check --format json`, `falcon review --format json` and `falcon score --json` now starts with `schema_version` (currently `1`), `kind` and `falcon_version`. JSON Schemas for all three formats are published in `docs/schemas/`, and a test checks real output against them.
- `falcon.yaml` is checked for unknown keys and unknown rule names on every load, with a "did you mean" suggestion. They are warnings by default and errors when `FALCON_STRICT_CONFIG=1` is set. Previously a typo such as `metric:` or `avoid-dynamics` silently disabled the setting or rule.
- `falcon-mcp` records each session (tool calls, results and screenshots) to `.falcon-data/sessions/`, and `falcon x session list|report|serve` turns a session into a self-contained HTML report. A Flutter DevTools extension shows the same report inside DevTools.
- `run_app` answers with a `devtools` block: the DevTools link, whether the app shows the Falcon tab (`enabled`, `not_enabled_yet`, `disabled` or `not_installed`, read from `pubspec.yaml` and `devtools_options.yaml`), a link that opens the tab, and a hint for turning it on. Falcon does not edit either file.
- `falcon x l10n-coverage` checks slang (`*.i18n.json`, or the `input_directory` from `build.yaml`/`slang.yaml`) and easy_localization (`assets/translations/*.json`) JSON translations as well as ARB: missing, extra and empty keys and placeholder mismatches against the base locale. Slang YAML/CSV is named as unsupported instead of failing.
- `falcon x migrate-from-dcm` accepts a project directory and reads DCM 1.x's `dcm:` key as well as `dart_code_metrics:`.
- `falcon-mcp` returns `instructions` in its `initialize` result: the intended loop (set up, lint, explain and fix after each edit, review and score, run the app with metrics and journeys, leave integration tests and run `verify`) and what a finished report should contain. In a dogfood run an agent went from calling 8 of the 20 tools to all 20. A test fails if a tool is not mentioned.
- `interact` takes `action: steps` to run a list of steps in one call, waiting for each step's frame and settling once at the end. Its target now reports `match_index` (its place among the matches of `find`), `screen_index` (the index `widget_tree` gives it) and its key.
- `tree_diff`, `app_metrics` and `journey` take `steps` to perform during their window, so a client that makes one call at a time can act while they record.
- `app_metrics` with `kind: memory` and `gc: true` runs a full garbage collection first and marks the report `after_gc`, so a growing heap can be told apart from garbage not yet collected.
- `scripts/mcp_session.py` keeps one `falcon-mcp` alive across shell commands, so the running-app tools can be driven from a shell; `docs/mcp.md` describes it.
- Installation docs for npm and Windows (npm, cargo, the release zip through PowerShell with a checksum check, WSL), and for the VS Code extension from a self-built `.vsix`, including which install methods provide `falcon-lsp` (npm does not).

### Performance

- `falcon graph` and the graph that `falcon check` saves are much faster on large projects: on AppFlowy (1,974 Dart files) `graph` went from 71 s to 0.6 s and `check` from 85 s to 6.5 s, with about half the peak memory. The graph JSON was written one system call per token; it is now buffered, cross-file linking uses indexes instead of scanning every file per reference, and files are parsed in parallel. The graph output is byte-for-byte unchanged.
- `interact` waits for the frame its action caused and then for two screen reads 100 ms apart to agree, instead of two fixed 250 ms sleeps. That removes at least 400 ms of idle waiting from every step; on iOS the rest of a step takes about 70 ms.
- `interact` and `widget_tree` install one Dart helper per isolate as a service extension instead of compiling a new expression in the app for every step.
- `falcon-lsp` waits 150 ms after a change before analyzing, and a newer change replaces the pending one, so a burst of typing runs one analysis instead of one per keystroke. Results for outdated versions are dropped, and closing a document cancels pending results. After 30 fast keystrokes on Flutter SDK files of 1.9k to 7.5k lines (Apple M5 Max), diagnostics settled 0.43 to 0.60 s after typing stopped instead of 2.9 to 10.2 s. Opening and saving still analyze immediately; a single edit now waits the extra 150 ms.

### Fixed

Every command was tested against real projects; most of these problems were found that way.

- **Editor.** `falcon-lsp` advertised `falcon.fixAll` and `falcon.analyze`, which clashed with the VS Code extension's own `falcon.fixAll`, so the extension's language client failed to start and no diagnostics or quick fixes reached the editor. It now advertises `falcon.server.fixAll` and `falcon.server.analyze` and still accepts the old ids from older clients.
- **Running app.**
  - Every runtime command without `--attach` failed, because current Flutter rejects the `--observatory-port=0` flag Falcon passed. If `flutter` exits early, its output is now shown.
  - Commands no longer call service extensions on a paused isolate, which never answer, so `devtools debugger --action resume` and other commands no longer hang.
  - `tree_diff` reports text changes such as `0` to `Error` again. Its inspector flags were sent as JSON booleans, which Flutter does not read as `true`, so text previews were never on.
  - `interact` warns when the app is drawing no frames (hidden, paused, or a window the OS is not showing): taps still change state, but nothing rebuilds, so the result looked like nothing changed.
  - `reload` says so when a restart is done, and adds a hint when a reload picked up 0 libraries. `screenshot` adds a note when the image is the Flutter surface only, and `run_app` lists iOS simulator UDIDs.
  - `generate_tests` golden tests import the package by its `pubspec.yaml` name, build widgets with their required parameters filled in, and list widgets that cannot be built in `skipped` with a reason. `generate_tests` unit explains an empty result.
  - `lint_diff` outside a git work tree returns a one-line error instead of git's usage text.
  - `falcon check --semantic` gives `dart analyze` 30 seconds instead of 10 (still set with `FALCON_ANALYZER_TIMEOUT_MS`), and prints a warning on stderr when it skips the analyzer for taking too long. A cold `dart analyze` on Windows took about 12 seconds, so its results were dropped without a word.
- **Rule severities.** A rule listed by name alone in `falcon.yaml` always ran at Warning, so 18 style rules that default to Info (`prefer-correct-identifier-length`, `no-magic-numbers`, `newline-before-return` and others) were reported as warnings. It now runs at its own default, capped at Warning; an explicit severity always wins. `prefer-trailing-comma` defaults to Info, matching its documentation and the presets.
- **Hangs.** `falcon x screenshot` and `falcon x journey` no longer hang on apps with deep widget trees. The inspector's reply nested deeper than the JSON parser's 128-level limit, the parse error was dropped, and Falcon waited forever for a reply it had already received. Replies up to 1,024 levels deep are now read, and every VM service request has a deadline (30 s, 120 s for hot reload) with an error naming the request.
- **Missing or wrong paths.** Commands across `x history`, `x trends`, `x rule-impact`, `x perf-track`, `x score-track`, `x fix-track`, `x enterprise`, `x cloud`, `x certify`, `x validate`, `x suppress`, `x workspace`, `x watch`, `x manage`, `x codebase-intel`, `x dep-graph`, `x arch-map`, `x vuln-scan`, `x upgrade-check`, `x refactor-sim`, `x discover-rules`, `x provenance`, `x ai-profile`, `x dashboard history` and the Flutter audits used to exit 0 on a path that does not exist, often with a perfect score, and some created the missing directory. They now fail with `path does not exist` and create nothing. A file passed where a project directory is expected gets a clear error instead of `expected struct FalconConfig`.
- **Monorepos.** `falcon review` and `falcon x drift --since` reviewed 0 files when the project was a package inside a larger repository; git paths are now taken relative to the project. `drift` also includes untracked files.
- **Test and generated files.** `integration_test/` and `test_driver/` are treated as test code like `test/` by `vuln-scan`, `upgrade-check`, `test-gen`, `refactor-sim` and `discover-rules`, and a project inside a folder named `test` is no longer skipped entirely. Generated files are recognised by their suffix (`.g`, `.freezed`, `.gen`, `.gr`, `.mocks`, `.mapper`, `.chopper`, protobuf) or the `GENERATED CODE - DO NOT MODIFY` header, not by a `part 'x.g.dart';` line.
- **False positives.**
  - `no-magic-numbers` skips literals that are the value of a `const` or `final` declaration, and `prefer-correct-identifier-length` allows `op`, `dx` and `dy`.
  - `prefer-const-constructors` works on the syntax tree: it flags only constructor calls whose arguments are all compile-time constants, and skips runtime values such as `Text(label)`, type mentions, non-const named constructors and code already inside a const expression.
  - `prefer-trailing-comma` follows `dart format` and leaves an argument list alone when its last argument is a closure or collection hugging the parentheses (`setState(() {...});`). `fix_safe` uses the same check, so it no longer proposes `},);`.
  - `upgrade-check` matches removed APIs only where the Flutter API is really used, so a local `accentColor` variable or a custom theme's `.caption` is no longer reported.
  - `conventions` reads the state-management library from `pubspec.yaml`, so refena is no longer reported as Riverpod; Refena, MobX, Redux, Signals, states_rebuilder and Stacked are recognised.
  - `check-async` no longer flags a sync function containing the word "async", and `check-perf` no longer matches `opacity: 0.5`.
  - `check-layers` no longer puts `lib/data_utils.dart` in the `data` layer, and `check-a11y` no longer counts a sibling `Semantics` as wrapping a widget.
  - `check-dependencies` counts `export` as a use and no longer flags `cupertino_icons`, and `check-promoted-deps` no longer suggests moving a re-exported package to `dev_dependencies`.
  - `check-platform` and `check-codegen` skip build output, Pods and `.dart_tool`, and `l10n-coverage` handles ICU plural/select messages and `pt_BR`-style locales.
- **Missed findings.**
  - `check-unused-code` used the return type as the declared name, so functions returning `String` or `int` were never reported.
  - `check-unused-params` matched any later use of the name in the file, so most unused parameters went unreported.
  - `check-widgets` could never report nesting over 8, and `check-dead-code` never reported code after `throw`.
  - `check-unused-l10n` counted every key as used after `flutter pub get`, and the asset audit ignored assets declared by directory.
  - `check-pods` read `s.platform = :ios, '15.0'` as iOS 9.0.
- **Metrics.** Every top-level function was scored from the first function's body, methods were listed twice, `&&`/`||` and `switch` cases were not counted in cyclomatic complexity, and cognitive complexity was inflated and named every method `anonymous`.
- **Output.**
  - `falcon score --json --badge`, `x live --json` and `x smells --format json` now print valid JSON on stdout.
  - Several commands' `-o` is no longer silently ignored without `--format markdown`, and write errors name the file.
  - Ties in `discover-rules`, `ai-report`, `learn` and `conventions` are ordered the same on every run.
  - `x provenance` counts the same files as `falcon check`.
- **Commands that did nothing or misreported.**
  - `x export --format webhook` now sends the webhook instead of printing it.
  - `x compare` says `n/a` instead of "0 issues" when `dart` is missing.
  - `x compare-reports` rejects run numbers out of range instead of comparing the wrong runs.
  - `pr-comment` appends to `GITHUB_STEP_SUMMARY` instead of overwriting it.
  - `x agents init` no longer writes Falcon's own AGENTS.md into other repositories.
  - The `falcon.yaml` written by `x migrate-from-dcm` passes `x validate`.
  - `x migrate-from-dcm` no longer overwrites `falcon.yaml` with an empty file when `analysis_options.yaml` has no DCM section.
  - `x l10n-coverage` reports "nothing to check" instead of failing on a project without localization.
  - `x runtime-check` resolves CPU samples to function names, and the devtools `logging` and `route-log` commands ignore replayed history.
- **Crashes and robustness.**
  - `x history` no longer panics on branch names with multi-byte characters.
  - Walks skip `.git`, `.hg` and `.svn`, so `falcon review` right after `git commit` no longer fails while `git gc` rewrites `.git`.
  - `falcon score lib/main.dart` uses the nearest `falcon.yaml` above the file instead of parsing the Dart file as YAML, also for a relative path such as `main.dart` run inside `lib/`. This fixes the VS Code score lens and `@falcon /score` for a single file opened without a workspace folder.
  - Declarations are named by their name, not their return type: `Future<void> main()` was reported as `Future` and `Widget build()` as `Widget`, operators are named `operator ==`, named constructors are named in full (`Q.named`, not `Q`), and getters inside a method signature have a name. Rule messages such as `avoid-long-functions`, metrics and unused-code reports use the right names.
  - A screenshot PNG too large to decode is reported as an error instead of being allocated.
- **GitHub App.** It posts its PR comment through `octokit.rest`, so it works with Probot 14, whose octokit no longer has the legacy endpoint methods.
- `falcon x validate` no longer reports the valid `preflight` and `analyze` sections as unknown keys, and now reports unknown nested keys and unknown rule names as errors. It uses the same check as every config load, derived from the config types instead of a hand-written key list.

### Security

- Release archives and `SHA256SUMS` now carry signed SLSA build provenance. Verify a download with `gh attestation verify <file> --repo viveky259259/falcon`.
- `cargo deny` checks every pull request and runs weekly against RustSec advisories, a license allow-list and the allowed registries (`deny.toml`).
- Updated dependencies with security advisories: `rustls` 0.23.48, `rustls-webpki` 0.103.17, `webpki-roots` 1.0.12, `url` 2.5.9, `crossbeam-epoch` 0.9.21, `tokio` 1.54.1, `rustix` 1.1.6, `memmap2` 0.9.12 and `anyhow` 1.0.105, and replaced the yanked `pin-project-lite` 0.2.17 with 0.2.19.
- Every GitHub Action in CI, the release workflow and the composite Action is pinned to a commit SHA. Dependabot proposes weekly updates for Cargo, npm and those actions.
- Git revisions from `--since`, `review --diff`/`--base-ref`, `compare-branches`, the GitHub Action and the MCP `lint_diff` tool are validated (no leading `-`, whitespace or control characters) and passed after `--end-of-options`, so a value like `--output=/path` can no longer be read by git as an option.
- Webhooks are signed when `FALCON_WEBHOOK_SECRET` is set (`X-Falcon-Signature-256: sha256=<HMAC-SHA256 of the body>`). The body goes to curl on stdin instead of its command line, only `http`/`https` URLs are accepted, and HTTP error responses now count as failures instead of success. `falcon run --webhook` and the dashboard export share the same sender.
- `falcon compare-branches` analyzes each branch in a temporary `git worktree` instead of stashing your changes and checking out branches in your working tree, so an interrupted run can no longer leave you on the wrong branch with a dangling stash.
- The `falcon x dashboard serve` page encodes commit hashes, rule names and timestamps from snapshot files before embedding them in HTML and JavaScript, and builds treemap tiles with `textContent` instead of `innerHTML`.
- The GitHub Action passes `version` and `path` to its shell steps through environment variables instead of `${{ }}` interpolation, and its tests fail if an input is interpolated into a `run:` script again.
- `falcon x api` only analyzes directories inside `--root` (default: the directory it starts in). Paths outside it, including through `..` or symlinks, get `403`.

### Added

- `preflight` (MCP) and `falcon preflight`: say in about a second, without a screenshot, whether the SDK, a device and the app are ready, the current route, the last reload's result and errors since, with concrete next steps.
- `run_flow` (MCP) and `falcon flow run <file> --attach <uri>`: run a whole flow (tap, long_press, type, scroll, back, wait_for, assert_visible, assert_not_visible, assert_text, screenshot, reload) in one call from YAML or JSON, with `${VAR}` variables, secrets shown as `***`, near matches and a screenshot on failure, JSON or JUnit output, and exit codes 0/1/2.
- `mock_api` (MCP) and `falcon mock serve`: fake backend responses in a running debug app with no code change, by hooking `dart:io` `HttpClient` over the VM Service and answering from a local server; unmatched requests pass through. Run on macOS desktop, the iOS simulator and an Android emulator. Only `dart:io` traffic is hooked, and it relies on Dart SDK internals.
- `generate_report` (MCP): write the session `falcon-mcp` is recording as the same self-contained page `falcon x session report` makes, and return its path, the live DevTools URL and a summary of calls, failures and tools used. The session recording now keeps secrets out: text typed into password-like fields (`interact` and `run_flow`), secret-looking keys and `--dart-define` values, and token-like strings are written as `[redacted]`.
- `screenshot` `source`: `flutter` (default), `native` (`adb screencap`, `simctl io screenshot`, macOS window) or `auto`, which takes both and returns the native image when a system dialog covers the app.
- `run_app` `permissions`: pre-grant camera, photos, location, microphone, notifications or contacts on an Android device or iOS simulator, reported per permission.
- `widget_tree` `native=true` on Android lists what the OS draws (permission dialogs, sheets) from uiautomator.
- `falcon-mcp` sends `instructions` on `initialize`, telling agents which Falcon tool replaces which raw command; tool descriptions and the `dev_loop` prompt say the same. The MCP surface is now 24 tools.

### Fixed

- `screenshot` on Android no longer crashes the app. The engine capture (`_flutter.screenshot`) made the raster thread crash under Impeller on an API 36 emulator; Falcon now uses the inspector capture, then `adb screencap`, on Android.

### Changed

- Product claims now match the code. The README and docs no longer advertise paid Team ($9/seat) or Enterprise ($29/seat) tiers with SSO, SLAs or a hosted team cloud, none of which exist; everything is free and MIT-licensed, and hosted team features are described as not built yet.
- `falcon x marketplace`, `falcon x plugin search` and `falcon x community contributed` no longer print invented listings (fake download counts, ratings, third-party authors and `github.com/example` links). They now say that no hosted marketplace, plugin registry or published rule packs exist yet and point to the local alternatives.
- `falcon x partners` lists only integrations that ship in this repository (MCP setups for Claude Code, Cursor and Cline, the VS Code extension, the GitHub Action, GitLab and Bitbucket templates, and SonarQube import), each linking to its docs here. The "Certified" status and `falcon.dev` links are gone; there is no partner certification program.
- Docs for `falcon x enterprise check` now show its real interface: it takes only a path, and the documented `--policy`, `--report`, `--fail-on`, `--json` and `--license` flags never existed.
- `interact` results default to `screen: changes`: what appeared, disappeared and changed (keyed widgets whose text changed, such as a display going from `0` to `15`). `screen: full` adds every element as `screen_after`, and `screen: none` returns only the target.
- `score`'s `convention_match` findings list what was scored and the penalty. Trailing commas are marked as reported but not scored, and positional boolean parameters, which were scored silently, are listed.
- Tag releases also publish the `falcon-flutter` crate to crates.io through trusted publishing, and `.falcon-data/` directories are kept out of the packaged crate.
- Dependency updates: `png` 0.18, `base64` 0.23, `jsonschema` 0.49 (tests only), minor and patch updates of `clap`, `serde`, `serde_json`, `walkdir`, `glob`, `regex`, `log`, `env_logger` and `futures-util`, and Probot 14 for the GitHub App.

## 0.7.0 (2026-12-03)

The running-app MCP tools are new in this version. Falcon 0.6.0 does not have them. They have been run end to end on macOS desktop and the iOS simulator only ([docs/loop-evidence](docs/loop-evidence/README.md)); Android, physical iOS devices, Windows, Linux and Flutter web are untested, and `screenshot` does not support Flutter web.

### Removed

- The pub.dev leaderboard: the static generator (`src/leaderboard.rs`), the weekly `leaderboard.yml` workflow, its scraping script, and its docs and opt-out list. Its `falcon x leaderboard` command had already been lost in a merge before v0.5.0, and the weekly job never completed a run.

### Fixed (release blockers)

- `falcon-mcp` no longer answers JSON-RPC notifications such as `notifications/initialized`. JSON-RPC 2.0 forbids replies to messages without an `id`, and strict MCP clients reject them.
- `falcon x enterprise check` exits 1 only when a `Block` policy fails. `Warn` and `Audit` failures are still reported, marked `(warn)` or `(audit)`, but no longer fail CI.
- Tag releases now run `cargo test --locked` before building, and build release binaries with `--locked`.
- GitHub Pages: deploys no longer nest Markdown docs under `docs/docs/`. `scripts/build_site.sh` copies them next to the committed HTML docs and fails if those go missing.
- GitHub App: `npm start` now runs `probot run ./index.js` (it previously exited without starting a server). PRs are fetched from the base repository with the installation token, so private repositories and PRs from deleted forks work, and `falcon review` diffs the whole PR against its base branch instead of failing on a one-commit clone. Commands run asynchronously, `.dart_tool/` is stripped from untrusted checkouts so a PR cannot enable `dart analyze`, and the unused `stripe` dependency is removed.

### Changed

- The six behavioral rules (`dispose-not-called`, `set-state-after-dispose`, `unawaited-future-in-build`, `fake-mounted-check`, `silent-catch`, `riverpod-scope-leak`) are now enabled by default at warning severity, and at error in the `ai-generated` and `strict` presets. Projects without their own `rules:` list may see new warnings; `--fail-on error` pipelines are unaffected.

### Fixed

- `interact`: an exception thrown by the app after a tap, long press or typed text (an `onPressed` that throws, for example) is now in `logs` as Flutter reports it. The events were sent from a closure inside the evaluated expression, and Flutter cannot print an error whose stack has such a frame, so `logs` showed a `stack_frame.dart` assertion and the real exception was lost.
- `logs` with `errors_only` returns the whole `══╡ EXCEPTION CAUGHT … ╞══` block on macOS and iOS. It returned only the header there, because every app line starts with `flutter: `.
- `interact`: `tap` and `long_press` accept `index` without `find`, meaning the element `widget_tree` lists at that index. They failed with "needs `find`".
- `screenshot`: the inspector capture (the path used under Impeller) is cut to the screen. A widget that overflowed made the image continue below the screen. The capture is taken at the screen's own resolution; when the painted area is larger than 4096 pixels it is taken smaller.
- `falcon score` no longer prints "Production Ready — qualifies for Falcon Certified badge" for a project with a hardcoded credential. The label is capped at "Needs Improvement" and the score webhook's `production_ready` is false, whatever the number.
- `avoid-hardcoded-credentials` flags AWS access keys (`AKIA…`, `ASIA…`), Stripe live keys, GitHub tokens, Slack tokens and private key blocks by their format. It only matched variable names such as `apiKey`, so `awsId = 'AKIA…'` passed. Projects with such keys in source will see new findings.
- The MCP `score` tool (`falcon_ai_score`) reports `production_ready: false` for a project with a hardcoded credential, as `falcon score` does, and returns `hardcoded_credentials`. It decided from the number alone.
- Frame statistics (`x devtools trace`, `runtime-check`, MCP `app_metrics`) come from the app's `Flutter.Frame` events. They asked for a `getRenderStats` extension that Flutter does not have, and the frame history replayed on connect is no longer counted.
- Rebuild counts (`x devtools rebuilds`, MCP `app_metrics`) turn on Flutter's rebuild tracking and count `Flutter.RebuiltWidgets` events, named by source location. They were always empty. `x devtools rebuilds` gains `--duration`.
- Hot reload and hot restart go through the services `flutter run` registers, so they behave like pressing `r` and `R`. A restart without `flutter run` says why it cannot work, and MCP `reload` returns an error when the reload fails instead of a success with a message.
- `screenshot` falls back to `ext.flutter.inspector.screenshot` when the engine refuses (it does under Impeller), and `--window` on macOS reads the window bounds correctly.
- `interact` waits for the current frame to finish before acting, and taps a point of the widget that a hit test reaches, so a widget partly covered by another is still tapped and a covered one is refused.
- `interact` with `index` alone refuses an element that has no position, instead of tapping the top-left corner of the screen.
- `x run` writes each "Another exception was thrown" line as its own error.
- `avoid-long-functions` measures a top-level function from its signature to the end of its body. `check-widgets` only looks at `build` methods and ignores `setState` inside closures. `upgrade-check` ignores strings and comments and matches whole identifiers. `explain` covers every registered rule.
- Network requests that end without a status (connection refused) count as failed, and `verify --target app_test.dart` finds the file in `integration_test/`.
- `falcon x api` no longer resets connections it rejects (408, 413, 400) before the client reads the response.
- `falcon devtools inspector`, `falcon devtools tree-diff` and `falcon journey` read the widget tree again. The VM Service wraps extension replies in a `{"type": "_extensionType", "result": …}` envelope, which was taken for the root node, so the tree came back as one node and journeys labelled every screen `_extensionType`.
- Four preset entries named rules that do not exist (`avoid-unnecessary-set-state`, `avoid-throw-in-catch`, `always-override-equals-hashcode`, `avoid-collection-methods-unrelated-types`), so those rules were silently skipped. They now use the real names, and a test checks every preset and default entry against the rule registry.
- A `falcon.yaml` without a `rules:` key (for example, one that only tunes `metrics:`) ran no lint rules at all. A missing key now means the default rule set; an explicit `rules: []` still disables rules. Projects with such a config will start seeing findings.
- The AI Code Quality Score looked up `avoid-throw-in-catch` instead of `avoid-throw-in-catch-block`, so throw-in-catch findings never lowered the Error Handling dimension. Scores for projects with those findings may drop slightly.
- The README no longer suggests `npx falcon-flutter`, which is not published on npm.

### Added

- `falcon-mcp` can run and drive the app, so an agent can check its own change. New tools: `run_app` and `stop_app` keep one `flutter run` alive across calls; `reload` hot reloads through it and reports compile errors; `screenshot` returns the screen as an image; `widget_tree` lists on-screen text, buttons and fields with positions; `interact` taps, long presses, types, scrolls (paging through lazy lists), goes back and waits, refusing ambiguous matches and covered widgets; `logs` returns app output with whole Flutter error blocks; `tree_diff`, `app_metrics` (memory, network, performance, profiler, rebuilds, trace, routes), `journey` and `verify` expose the existing runtime commands. All of them are refused over the HTTP bridge.
- `falcon-mcp` also advertises `score`, `conventions` and `generate_tests` (golden or unit, preview by default); `falcon_ai_score` and `falcon_conventions` are now aliases of the first two. The surface is 20 tools.
- `falcon-mcp` negotiates the MCP protocol version (2025-06-18, 2025-03-26, 2024-11-05), sends progress notifications for long calls, and serves prompts (`dev_loop`, `review_ai_code`) and resources (`falcon://rules`, `falcon://rules/{name}`, `falcon://session`).
- `docs/loop-evidence`: the commands and output of one recorded agent run through `run_app`, `interact`, `logs`, `reload`, `screenshot` and `verify` on macOS desktop and the iOS simulator, with what the run does not show.
- `LICENSE` (MIT) at the repository root and in the published crate, and a `SECURITY.md` describing how to report vulnerabilities privately.

### Security

- `falcon x api` now requires `Authorization: Bearer <token>` on every endpoint except `GET /health`. A random token is generated and printed at startup; set `FALCON_API_TOKEN` (at least 16 characters) to pin one. POST bodies must be `Content-Type: application/json`, and responses no longer send `Access-Control-Allow-Origin: *`, so web pages can no longer drive or read the API from a browser.
- `falcon x api` refuses to bind a non-loopback host unless `--allow-remote` is passed.
- `falcon x update` verifies the downloaded archive against the release's `SHA256SUMS` before installing and refuses releases that publish none. Downloads are HTTPS-only, fail on HTTP errors, and no longer send a GitHub token on the curl command line.

## 0.6.0 (2026-10-10)

### Added

- Project source graphs with stable identities, source hashes, spans and observed/inferred relationship provenance. Directory `falcon check` writes `.falcon-data/project-graph.json`; `falcon graph` exports JSON. Use `--no-graph` to skip generation or `--graph-output` to select a path.
- Additive graph generation APIs for Falcon and the SDK, with explicit unresolved relationships and coverage limits.
- `falcon doctor` — diagnoses Flutter, Dart, CocoaPods, Android SDK and Xcode for the current project, and installs or repairs what it can. Reads the Flutter release manifest to offer the version your project pins alongside the latest on your channel; verifies checksums; prints (never edits) the PATH line.
- `doctor` MCP tool — two-phase: call it with a path to get every check's status and the questions each fix needs, then again with `execute: true` and `decisions` to perform the install. Execution is refused over the HTTP bridge.

### Fixed

- Automatic fixes preserve unrelated strings and comments; editor Fix All applies syntax edits and uses UTF-16 positions.
- Incremental checks include dependent files for relative roots, and source overlays replace disk declarations.
- Explicit configuration paths, missing analysis roots, incomplete source reads and report write failures now produce correct results or errors.
- Preflight findings stay within one structured JSON report.
- HTTP requests use bounded framing, connections and total read deadlines.
- GitHub webhook commands avoid shell interpolation, and the Action accepts an explicit baseline filename.

## 0.5.3 (2026-09-12)

### Fixed

- `cargo install falcon` references (VS Code extension docs, GitLab/Bitbucket CI templates, the `falcon-lint/action` GitHub Action) updated to `falcon-flutter` — these installed an unrelated crate after the package rename in 0.5.2
- npm package renamed from the squatted `falcon` (an unrelated abandoned package) to `falcon-flutter`, so `npx falcon-flutter@latest` actually installs this project
- `scripts/release.sh` now keeps `npm/falcon/package.json`'s version in sync with `Cargo.toml`

### Added

- `scripts/install.sh` — a `curl | sh` installer that downloads, checksum-verifies, and installs the release binaries with no Rust/npm/Homebrew required, with an optional `ff` shortcut alias for `falcon`
- `cargo binstall` support via `[package.metadata.binstall]` in `Cargo.toml`

## 0.5.2 (2026-09-09)

### Added

- `falcon screenshot` for one-command Flutter screenshots
- `--window` for native macOS app-window capture when a VM-service screenshot is unavailable

### Changed

- Moved screenshot capture out of the nested `falcon devtools` command group while preserving VM-service capture options

## 0.5.1 (2026-07-23)

### Changed

- Fresh release after the v0.5.0 tag was created before master finished syncing
- Includes the v0.5.0 navigation graph release plus the latest CLI dispatch and release preflight integrations from origin/master

### Stats

- 61 lint rules
- 2,435 test definitions
- 90+ CLI commands
- 263 source files (78,413 lines of Rust)

## 0.5.0 (2026-07-23)

### Added

- Versioned, JSON-serializable navigation graph API for Flutter applications
- GoRouter and FlutterFlow route, screen, and navigation-edge extraction
- Contract checks for orphan routes, dangling references, and unguarded sensitive screens
- Navigation graph diffs with broken-edge detection
- Scoped Mermaid diagrams and Markdown pull-request summaries
- 28 contract tests covering extraction, checks, diffs, rendering, and schema stability

### Stats

- 61 lint rules
- 2,435 test definitions
- 90+ CLI commands
- 263 source files (78,413 lines of Rust)

## 0.4.0 (2026-05-05)

### Stats
- 55 lint rules
- 460 tests passing
- 93 CLI commands
- 214 source files (45480 lines of Rust)

### Changes
- Began the four-verb CLI cutover: default `falcon --help` now highlights
  `review`, `check`, `fix`, `score`, and `x`, while `falcon --legacy-help`
  preserves the historical command list for one release.
- Added `falcon check` as the stable project-checking verb. `falcon analyze`
  remains available during the migration window.
- Added `docs/cli-migration.md` with the command migration table for v1.0.

### CLI Migration

| Before | Now |
|---|---|
| `falcon analyze .` | `falcon check .` |
| `falcon ai-score .` | `falcon score .` |
| `falcon pr-comment . --base-ref origin/main` | `falcon review . --base-ref origin/main --format gh` |
| `falcon asset-audit .` | `falcon x asset-audit .` |
| `falcon theme-audit .` | `falcon x theme-audit .` |
| `falcon l10n-coverage .` | `falcon x l10n-coverage .` |
| `falcon deeplink-validate .` | `falcon x deeplink-validate .` |
| `falcon animation-audit .` | `falcon x animation-audit .` |
| `falcon golden-gen .` | `falcon x golden-gen .` |
| `falcon dep-graph .` | `falcon x dep-graph .` |
| `falcon workspace .` | `falcon x workspace .` |
| `falcon docs docs/` | `falcon x docs docs/` |
| `falcon vuln-scan .` | `falcon x vuln-scan .` |
| `falcon refactor-sim . --scenario migrate-to-riverpod` | `falcon x refactor-sim . --scenario migrate-to-riverpod` |
| `falcon test-gen .` | `falcon x test-gen .` |

# Changelog

## 0.3.0 (2026-05-05)

### Stats
- 55 lint rules
- 460 tests passing
- 93 CLI commands
- 214 source files (45480 lines of Rust)

### Changes
- 306ae3e chore: gitignore .claude/ (per-user editor config)
- 3f49c02 chore: cargo fmt sweep across rules, analysis, ai_score, tests
- 0bd69dd feat(cli): wire smells, agents, live, flutter, fvm subcommands
- 4900b29 feat(flutter_run): VM service URI capture for flutter run -d chrome
- 99906eb feat(runtime): add live mode and tighten memory leak scoring
- fb1cd62 feat(agents): generate AGENTS.md for Codex/Cursor/Aider parity with Claude
- 0bc752c feat(smells): categorize findings into dead code, code smells, security smells
- 7a8d835 Add DevTools runtime commands
- 7512051 feat: add 7 new Flutter-quality analysis commands
- 7f2258c chore: update gstack solve state for branch comparison feature
- e451e86 feat: organize CLI commands into semantic groups
- 5ebfe75 docs: comprehensive v0.2.0 developer documentation update
- 11684c3 feat: update falcon_cli Dart package to v0.2.0 for pub.dev
- 9ceb967 fix: self-update uses gh CLI auth for private repos

# Changelog

All notable changes to Falcon are documented in this file.

## [0.2.0] - 2026-03-20

### Added

- **Enterprise HTML Reports**: Complete dashboard redesign with sidebar navigation, dark/light theme toggle, SVG charts, and interactive tabs (Overview, Issues, Metrics)
- **Project Properties**: Parses `pubspec.yaml` and displays project name, version, SDK constraints, and dependencies in the report header
- **Level of Concern**: Visual breakdown of issues across 8 categories (Security, Error Handling, Type Safety, Complexity, Performance, Resource Safety, Code Smells, Conventions) with severity gauges
- **Test Coverage Section**: Maps source files to test files and shows coverage percentages with ring gauges and stacked bar visualization
- **Branch Comparison** (`falcon x compare-branches`): Analyzes two git branches side-by-side with auto stash/restore safety, shows delta with color-coded indicators, and generates HTML comparison reports
- **Report History**: Auto-saves analysis snapshots after every `falcon check` run to `.falcon-data/history.json`
- **History Viewer** (`falcon x history`): Lists all stored analysis runs with timestamp, branch, health score, and issue counts
- **Report Comparison** (`falcon x compare-reports`): Compares any two stored runs with `--run1 N --run2 M` flags, supports HTML output
- **Self-Update** (`falcon x update`): Updates Falcon from GitHub releases, supports `--version X.Y.Z` for specific versions and `--list` for available versions
- **Rich Console Icons**: Icons throughout CLI output for branches, files, health, issues, errors, metrics, and more

### Fixed

- **Floating-point delta display**: Fixed `-0` showing as "Declined" when health score is unchanged (e.g., 81.3 → 81.0 now correctly shows "Unchanged")

### Changed

- `AnalysisReport` struct now includes `project_path` field for project-aware reporting
- HTML report title now shows project name instead of generic "Falcon Analysis Report"

## [0.1.0] - 2026-03-18

### Added

- Initial release
- 61+ lint rules for Flutter/Dart (flutter, BLoC, Riverpod, accessibility, equatable)
- Code metrics: cyclomatic complexity, maintainability index, Halstead volume, class metrics (WMC, CBO, DIT, RFC, LCOM, TCC, WOC)
- Unused code detection (files, declarations, parameters, dead code, localization keys)
- AI Code Quality Score (0-100) with 6-dimension breakdown
- Multiple output formats: console, JSON, HTML, SARIF, CodeClimate, Checkstyle, SonarQube
- MCP server for AI tool integration (Cursor, Windsurf)
- LSP server for VS Code
- GitHub PR comments
- Webhook notifications
- Performance benchmark
- Rule presets (recommended, strict, flutter, riverpod, bloc, performance, ai-generated)
- Codebase intelligence (health score, god files, hotspots, tech debt)
- Cognitive complexity analysis
- Widget rebuild detection
- Async anti-pattern detection
- Cyclic dependency detection
- Convention detection and drift analysis
- Vulnerability scanning
- Flutter upgrade compatibility checks
- Clean architecture layer enforcement
- Baseline support for incremental adoption
- Watch mode for continuous analysis
- 470+ tests
