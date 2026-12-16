# Getting Started with Falcon

Falcon is a Rust-powered static analysis tool for Flutter and Dart. It catches issues common in AI-generated code, computes a health score, and provides enterprise-grade reporting — all at 30,000+ lines/sec.

## Installation

### Install script on macOS/Linux (recommended)

```bash
curl -fsSL https://raw.githubusercontent.com/viveky259259/falcon/master/scripts/install.sh | sh
```

Downloads the release archive for your platform from GitHub Releases, verifies
it against `SHA256SUMS`, and installs `falcon` (also as `falcon-flutter`),
`falcon-lsp`, and `falcon-mcp` to `~/.local/bin` — no Rust toolchain required. It also offers to add a short
`ff` alias for `falcon` (so `falcon run` becomes `ff run`); pass `--no-shortcut`
to skip that, or `--install-dir DIR` to install elsewhere. See
`scripts/install.sh --help` for all options.

To confirm a downloaded release archive was built by Falcon's release workflow,
run `gh attestation verify <archive> --repo viveky259259/falcon`.

### With Rust installed

```bash
cargo binstall falcon-flutter   # fetches the prebuilt binary — seconds
cargo install falcon-flutter    # builds from source — a few minutes
```

Each of these installs these binaries:
- `falcon` — the main CLI
- `falcon-flutter` — the same CLI under a name no other tool uses (see
  [Another tool named `falcon`](#another-tool-named-falcon))
- `falcon-lsp` — Language Server Protocol for VS Code
- `falcon-mcp` — MCP server for AI tool integration

### npm (Windows, macOS, Linux)

Needs Node.js 18 or later; no Rust toolchain required.

```bash
npm install -g falcon-flutter   # installs the `falcon` and `falcon-flutter` commands
npx falcon-flutter@latest score .   # or run it once without installing
```

The package downloads the release archive for your platform (macOS arm64,
macOS x64, Linux x64, Linux arm64 or Windows x64) from GitHub Releases and verifies it
against `SHA256SUMS`. It puts only `falcon` (and `falcon-flutter`) on your PATH; if you need
`falcon-lsp` (for the [VS Code extension](#vs-code-extension)) or `falcon-mcp`
as commands, use one of the other methods.

### Windows

Falcon ships prebuilt binaries for Windows x64; there is no Windows ARM64
build yet. The curl install script is macOS/Linux only, so on Windows pick one
of these:

- **npm** — `npm install -g falcon-flutter` (see [npm](#npm-windows-macos-linux)).
  Gives you `falcon` only.
- **Cargo** — `cargo binstall falcon-flutter` fetches the prebuilt `.exe`
  files; `cargo install falcon-flutter` builds from source and needs the MSVC
  build tools. Both install all the binaries to `%USERPROFILE%\.cargo\bin`,
  which rustup already puts on your PATH.
- **Release zip** — download it yourself. In PowerShell, replacing `0.8.1`
  with the [latest release](https://github.com/viveky259259/falcon/releases/latest):

  ```powershell
  $version = "0.8.1"
  $name = "falcon-$version-windows-x64"
  $dest = "$env:LOCALAPPDATA\Programs\falcon"
  $base = "https://github.com/viveky259259/falcon/releases/download/v$version"
  Invoke-WebRequest "$base/$name.zip" -OutFile "$env:TEMP\$name.zip"
  Invoke-WebRequest "$base/SHA256SUMS" -OutFile "$env:TEMP\SHA256SUMS"

  # Check the zip against SHA256SUMS before using it
  $expected = (Select-String -Path "$env:TEMP\SHA256SUMS" -Pattern "$name.zip").Line.Split(" ")[0]
  if ((Get-FileHash "$env:TEMP\$name.zip" -Algorithm SHA256).Hash -ne $expected) { throw "Checksum mismatch" }

  Expand-Archive "$env:TEMP\$name.zip" -DestinationPath $env:TEMP -Force
  New-Item -ItemType Directory -Force $dest | Out-Null
  Move-Item "$env:TEMP\$name\*.exe" $dest -Force

  # Add the folder to your user PATH (takes effect in new terminals)
  $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
  if ($userPath -notlike "*$dest*") {
    [Environment]::SetEnvironmentVariable("Path", "$userPath;$dest", "User")
  }
  ```

  Open a new terminal and run `falcon --version`.
- **WSL** — inside WSL, use the macOS/Linux install script. That installs the
  Linux binary, so it suits projects you work on inside WSL.

### VS Code extension

The extension shows Falcon diagnostics as you type, offers quick fixes and Fix
All, adds a score lens at the top of each Dart file, and answers `@falcon` in
VS Code Chat. It is not on the VS Code Marketplace or Open VSX yet, so you
install it from a `.vsix` file you build yourself. The same file installs in
Cursor, Windsurf and VSCodium, though `@falcon` chat needs VS Code's Chat view.

**1. Install the language server.** The extension runs `falcon-lsp`, which
the install script, Cargo and the Windows release zip all provide. The npm
package does not put `falcon-lsp` on your PATH, so use one of the others.

**2. Build and install the extension** (needs Node.js 18 or later):

```bash
git clone https://github.com/viveky259259/falcon
cd falcon/editors/vscode
npm install
npx vsce package
code --install-extension falcon-vscode-0.1.0.vsix
```

`vsce package` compiles the extension and writes `falcon-vscode-<version>.vsix`
next to `package.json`. In Cursor, run `cursor --install-extension` instead; in
any editor you can also open the Extensions view, choose **…** → **Install from
VSIX…**, and pick the file.

**3. Check it is running.** Open a Flutter or Dart project, then run
**Falcon: Show Output** from the Command Palette. The output should say
`Falcon LSP server running.`

If the extension cannot find `falcon-lsp` — common when the editor was opened
from the Dock or Start menu and did not pick up your shell's PATH — set
`falcon.executablePath` to its full path, for example
`/Users/you/.local/bin/falcon-lsp` or
`C:\Users\you\.cargo\bin\falcon-lsp.exe`, then run
**Falcon: Restart Language Server**.

### Homebrew

On macOS:

```bash
brew install viveky259259/tap/falcon
```

See [docs/install/homebrew.md](install/homebrew.md) for what it installs.

### Verify installation

```bash
falcon --version
falcon --help
```

### Updating

```bash
falcon x update              # Update to latest release
falcon x update --version X  # Install specific version
```

`falcon x update` works on Windows too. If you installed with npm, update with
`npm update -g falcon-flutter` instead, so the package and binary stay in step.

### macOS: a downloaded archive is blocked

The release binaries are not notarized yet. The install script and `cargo`
are unaffected, but if you download a release archive in a browser, macOS
quarantines it and refuses to run `falcon`. Clear the flag after extracting:

```bash
xattr -d com.apple.quarantine falcon falcon-flutter falcon-lsp falcon-mcp
```

### Another tool named `falcon`

[Dart Falcon](https://github.com/JacobDevelops/dart_falcon), a different Dart
and Flutter linter, also installs a binary called `falcon` with `check` and
`lsp` commands. When both are installed, whichever comes first on your `PATH`
runs, and the two cannot share `~/.cargo/bin`.

Releases after 0.8.0 also install this Falcon as `falcon-flutter`, a name no
other tool uses: run `falcon-flutter check .` (or any other command) to be
sure you get this one. `falcon_cli`'s wrapper looks for `falcon-flutter` first
and accepts a plain `falcon` only when `falcon-mcp` is installed beside it.
`falcon-mcp` and `falcon-lsp` have no clash.

### Uninstalling

```bash
# Installed with the install script (default location; `ff` is the optional shortcut)
rm -f ~/.local/bin/falcon ~/.local/bin/falcon-flutter ~/.local/bin/falcon-lsp ~/.local/bin/falcon-mcp ~/.local/bin/ff

# Installed with cargo
cargo uninstall falcon-flutter

# Installed with npm
npm uninstall -g falcon-flutter

# VS Code extension
code --uninstall-extension falcon-lint.falcon-vscode
```

On Windows, if you installed from the release zip, delete
`%LOCALAPPDATA%\Programs\falcon` and remove it from your user PATH
(Settings → System → About → Advanced system settings → Environment Variables).

Falcon also writes reports and caches to a `.falcon-data/` directory in each
project it analyzes; delete it to remove them.

## Quick Start

### 1. Run full analysis

```bash
cd /path/to/your/flutter/app
falcon check .
```

Runs 61+ lint rules, code metrics, and unused code detection. Results are automatically saved to history.

### 2. Generate HTML report

```bash
falcon check . --format html --output report.html
```

Opens an enterprise-grade dashboard with:
- Project properties from pubspec.yaml
- Health score gauge and KPI cards
- Level of Concern breakdown
- Severity distribution charts
- Test coverage analysis
- Complexity hotspots
- Issues grouped by file with search and filter

### 3. Score your project

```bash
falcon score .
```

Get a 0-100 AI Code Quality Score with a 6-dimension breakdown.

### 4. Initialize config

```bash
falcon x init
```

Creates a `falcon.yaml` config file with default settings.

## Configuration

Falcon uses a `falcon.yaml` file for configuration:

```yaml
metrics:
  cyclomatic_complexity: 20
  lines_of_code: 300
  number_of_parameters: 6
  maximum_nesting_level: 5

rules:
  - avoid-dynamic
  - avoid-empty-catch
  - ensure-dispose-lifecycle
  - prefer-const-constructors

unused:
  enabled: true

exclude:
  - "**/*.g.dart"
  - "**/*.freezed.dart"
```

## Branch Comparison

Compare code quality between two git branches:

```bash
falcon x compare-branches . --base main --branch feature/my-feature
```

This checks out each branch, runs analysis, and shows the delta:

```
  🦅 falcon Branch Comparison
  🌿 main vs feature/my-feature

  📉 ── Overview ──
    💚 Health Score           90 → 89        ▼ -1
    📁 Files                  82 → 268       ▲ +186
    ⚡ Total Issues         1510 → 6681      ▲ +5171

  📋 ── Rule Changes (top 10) ──
    ⬆  +1687 no-magic-numbers
    ⬆  +1127 prefer-trailing-comma
```

Add `--output comparison.html` for an HTML comparison report.

## Analysis History

Every `falcon check` run is automatically saved. View your history:

```bash
falcon x history .
```

Compare any two stored runs:

```bash
falcon x compare-reports . --run1 1 --run2 3 --output delta.html
```

## Codebase Intelligence

Get a bird's-eye view of your project:

```bash
falcon x codebase-intel .
```

Shows health score, god files, complexity hotspots, and tech debt estimate.

## CI/CD Integration

### GitHub Actions

```yaml
name: Falcon Analysis
on: [pull_request]

jobs:
  falcon:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Install Falcon
        run: cargo install falcon-flutter
      - name: Run Analysis
        run: falcon check . --fail-on error
      - name: Generate Report
        run: falcon check . --format html --output falcon-report.html
      - name: Upload Report
        uses: actions/upload-artifact@v4
        with:
          name: falcon-report
          path: falcon-report.html
```

### AI Tool Integration (MCP)

Add to your Cursor/Windsurf MCP config:

```json
{
  "mcpServers": {
    "falcon": {
      "command": "falcon-mcp"
    }
  }
}
```

Agent-specific setup:

- [Homebrew](install/homebrew.md)
- [Cursor](install/cursor.md)
- [Claude Code](install/claude-code.md)
- [Cline](install/cline.md)

## What's Next

- [CLI Reference](cli-reference.md) — all commands and flags
- [Rule Catalog](rule-catalog.md) — all 61+ rules with examples
