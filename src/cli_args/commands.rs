//! The top-level `falcon` subcommand enum.

use clap::Subcommand;

use super::*;

#[derive(Subcommand)]
pub enum Commands {
    /// Decode expected QR samples from a video on macOS; fixture evidence only
    QrCheck(QrCheckArgs),
    /// Run app-owned native integration tests; assertions determine evidence scope
    Verify(VerifyArgs),
    /// Run project checks and static analysis
    #[command(name = "check", alias = "analyze", display_order = 1)]
    Analyze(AnalyzeArgs),

    /// Export a deterministic project source graph as JSON
    Graph(GraphArgs),

    /// Categorized smells report: Dead Code, Code Smells, Security Smells.
    #[command(display_order = 1)]
    Smells(SmellsArgs),

    /// Calculate code metrics only
    #[command(display_order = 1)]
    Metrics(MetricsArgs),

    /// Check for unused code declarations
    #[command(name = "check-unused-code", display_order = 2)]
    CheckUnusedCode(CheckUnusedCodeArgs),

    /// Check for unused Dart files
    #[command(name = "check-unused-files", display_order = 2)]
    CheckUnusedFiles(CheckUnusedFilesArgs),

    /// Check for unused dependencies in pubspec.yaml
    #[command(name = "check-dependencies", display_order = 2)]
    CheckDependencies(CheckDependenciesArgs),

    /// Verify declared Flutter assets exist
    #[command(name = "check-assets", display_order = 2)]
    CheckAssets(CheckAssetsArgs),

    /// Verify accessibility preflight requirements
    #[command(name = "check-a11y", display_order = 2)]
    CheckA11y(CheckA11yArgs),

    /// Verify iOS Podfile and podspec deployment targets
    #[command(name = "check-pods", display_order = 2)]
    CheckPods(CheckPodsArgs),

    /// Verify platform dependency declarations
    #[command(name = "check-platform-deps", display_order = 2)]
    CheckPlatformDeps(CheckPlatformDepsArgs),

    /// Generate a default falcon.yaml configuration file
    #[command(display_order = 7)]
    Init(InitArgs),

    /// Watch for file changes and re-analyze continuously
    #[command(display_order = 8)]
    Watch(WatchArgs),

    /// Run a Flutter app and capture any errors to numbered error_N.md files
    #[command(name = "run", display_order = 7)]
    Run(RunArgs),

    /// Proxy to the Flutter SDK — exposes every `flutter` subcommand (run, build, test, pub, doctor, …)
    #[command(
        name = "flutter",
        display_order = 7,
        trailing_var_arg = true,
        allow_hyphen_values = true,
        disable_help_flag = true,
        disable_help_subcommand = true
    )]
    Flutter(FlutterArgs),

    /// Generate AGENTS.md files (root + per-feature) so Codex/Cursor/Aider follow the same rules
    #[command(display_order = 7)]
    Agents(AgentsArgs),

    /// Proxy to FVM — manage Flutter SDK versions (`falcon fvm install 3.24.0`, `falcon fvm use stable`, …)
    #[command(
        name = "fvm",
        display_order = 7,
        trailing_var_arg = true,
        allow_hyphen_values = true,
        disable_help_flag = true,
        disable_help_subcommand = true
    )]
    Fvm(FvmArgs),

    /// Run runtime diagnostics on a Flutter app (memory, rendering, network, CPU)
    #[command(name = "runtime-check", display_order = 8)]
    RuntimeCheck(RuntimeCheckArgs),

    /// Watch a running Flutter app and surface runtime issues in realtime
    #[command(name = "live", display_order = 8)]
    Live(LiveArgs),

    /// Query DevTools-backed runtime APIs directly
    #[command(name = "devtools", display_order = 8)]
    Devtools(DevtoolsArgs),

    /// Capture a PNG of the running Flutter app
    #[command(name = "screenshot", display_order = 8)]
    Screenshot(ScreenshotArgs),

    /// Trace an interaction window — correlate frame jank with hot-rebuilding widgets
    #[command(name = "trace", display_order = 8)]
    Trace(TraceArgs),

    /// Record a user journey through a running app (screenshots + screens + metrics)
    #[command(name = "journey", display_order = 8)]
    Journey(JourneyArgs),

    /// Run a multi-step flow (taps, typing, waits, assertions) against a running app
    #[command(name = "flow", display_order = 8)]
    Flow(FlowArgs),

    /// Audit Flutter project assets — find unused, oversized, and WebP-convertible files
    #[command(name = "asset-audit", display_order = 9)]
    AssetAudit(AssetAuditArgs),

    /// Audit Flutter theme consistency — hardcoded colors, fonts, missing dark mode
    #[command(name = "theme-audit", display_order = 9)]
    ThemeAudit(ThemeAuditArgs),

    /// Analyze localization coverage across ARB, slang or easy_localization JSON locales
    #[command(name = "l10n-coverage", display_order = 9)]
    L10nCoverage(L10nCoverageArgs),

    /// Validate deep link configuration across Android, iOS, and Flutter routes
    #[command(name = "deeplink-validate", display_order = 9)]
    DeeplinkValidate(DeeplinkValidateArgs),

    /// Audit Flutter animations for anti-patterns, missing disposal, and jank risks
    #[command(name = "animation-audit", display_order = 9)]
    AnimationAudit(AnimationAuditArgs),

    /// Generate golden (snapshot) test stubs for all discoverable widgets
    #[command(name = "golden-gen", display_order = 9)]
    GoldenGen(GoldenGenArgs),

    /// Manage analysis baselines
    #[command(display_order = 7)]
    Baseline(BaselineArgs),

    /// Map the codebase architecture — modules, layers, and dependencies (Mermaid + HTML)
    #[command(name = "arch-map", display_order = 1)]
    ArchMap(ArchMapArgs),

    /// Show file dependency graph
    #[command(name = "dep-graph", display_order = 12)]
    DepGraph(DepGraphArgs),

    /// Analyze all packages in a monorepo workspace
    #[command(name = "workspace", display_order = 8)]
    Workspace(WorkspaceArgs),

    /// Generate rule documentation
    #[command(display_order = 12)]
    Docs(DocsArgs),

    /// Validate falcon.yaml configuration
    #[command(display_order = 7)]
    Validate(ValidateArgs),

    /// Detect cyclic import dependencies
    #[command(name = "check-cycles", display_order = 2)]
    CheckCycles(CheckCyclesArgs),

    /// Detect unused method/function parameters
    #[command(name = "check-unused-params", display_order = 2)]
    CheckUnusedParams(CheckUnusedParamsArgs),

    /// Detect dead code paths (unreachable code after return/throw)
    #[command(name = "check-dead-code", display_order = 2)]
    CheckDeadCode(CheckDeadCodeArgs),

    /// Detect unused localization keys in ARB files
    #[command(name = "check-unused-l10n", display_order = 2)]
    CheckUnusedL10n(CheckUnusedL10nArgs),

    /// Detect over-promoted and under-promoted dependencies
    #[command(name = "check-promoted-deps", display_order = 2)]
    CheckPromotedDeps(CheckPromotedDepsArgs),

    /// Explain a rule with examples and context
    #[command(display_order = 7)]
    Explain(ExplainArgs),

    /// AI configuration and tools
    #[command(name = "ai", display_order = 4)]
    Ai(AiArgs),

    /// Auto-fix lint issues
    #[command(display_order = 5)]
    Fix(FixArgs),

    /// Score unused code issues with confidence levels
    #[command(name = "check-unused-confidence", display_order = 2)]
    CheckUnusedConfidence(CheckUnusedConfidenceArgs),

    /// Enforce clean architecture layer dependencies
    #[command(name = "check-layers", display_order = 2)]
    CheckLayers(CheckLayersArgs),

    /// Check package boundaries: files outside lib/src/ importing package:<self>/src/
    #[command(name = "check-imports", display_order = 2)]
    CheckImports(CheckImportsArgs),

    /// Calculate cognitive complexity for all functions
    #[command(name = "cognitive-complexity", display_order = 1)]
    CognitiveComplexity(CognitiveComplexityArgs),

    /// Detect widget rebuild issues and build method complexity
    #[command(name = "check-widgets", display_order = 2)]
    CheckWidgets(CheckWidgetsArgs),

    /// Detect async/await anti-patterns
    #[command(name = "check-async", display_order = 2)]
    CheckAsync(CheckAsyncArgs),

    /// Review code changes (pattern consistency, naming, error handling)
    #[command(display_order = 8)]
    Review(ReviewArgs),

    /// Analyze codebase health, god files, tech debt, and hotspots
    #[command(name = "codebase-intel", display_order = 1)]
    CodebaseIntel(CodebaseIntelArgs),

    /// Plugin management
    #[command(display_order = 12)]
    Plugin(PluginArgs),

    /// Rule presets (recommended, strict, flutter, riverpod, bloc, performance)
    #[command(display_order = 7)]
    Preset(PresetArgs),

    /// Dashboard and analytics
    #[command(display_order = 6)]
    Dashboard(DashboardArgs),

    /// Show quality trends from analysis history
    #[command(display_order = 6)]
    Trends(TrendsArgs),

    /// Analyze rule impact and get auto-tune recommendations
    #[command(name = "rule-impact", display_order = 7)]
    RuleImpact(RuleImpactArgs),

    /// Export metrics (prometheus, json, webhook)
    #[command(display_order = 5)]
    Export(ExportArgs),

    /// Migrate from DCM (Dart Code Metrics) to Falcon
    #[command(name = "migrate-from-dcm", display_order = 11)]
    MigrateFromDcm(MigrateFromDcmArgs),

    /// Show DCM to Falcon feature gap report
    #[command(name = "feature-gap", display_order = 11)]
    FeatureGap,

    /// Run performance benchmark on a project
    #[command(display_order = 6)]
    Benchmark(BenchmarkArgs),

    /// Generate rule documentation
    #[command(name = "rule-docs", display_order = 12)]
    RuleDocs(RuleDocsArgs),

    /// Compare Falcon analysis with dart analyze
    #[command(display_order = 3)]
    Compare(CompareArgs),

    /// Compare two stored analysis runs
    #[command(display_order = 3)]
    CompareReports(CompareReportsArgs),

    /// Compare analysis results between two git branches
    #[command(display_order = 3)]
    CompareBranches(CompareBranchesArgs),

    /// Show analysis run history
    #[command(display_order = 3)]
    History(HistoryArgs),

    /// Update Falcon to the latest or a specific version
    #[command(display_order = 11)]
    Update(UpdateArgs),

    /// Analyze projects for a showcase report
    #[command(display_order = 12)]
    Showcase(ShowcaseArgs),

    /// Show Falcon's stability contract and guarantees
    #[command(name = "stability-contract", display_order = 11)]
    StabilityContract,

    /// Show rule deprecation status
    #[command(name = "deprecation-status", display_order = 11)]
    DeprecationStatus,

    /// Track performance over time
    #[command(name = "perf-track", display_order = 6)]
    PerfTrack(PerfTrackArgs),

    /// Track issue suppressions and false positives (history for self-tune;
    /// does not hide findings, use `// ignore: <rule>` or a baseline for that)
    #[command(display_order = 7)]
    Suppress(SuppressArgs),

    /// Local rule requests and voting (no community rule packs are published yet)
    #[command(display_order = 10)]
    Community(CommunityArgs),

    /// Calculate AI Code Quality Score (0-100) with 6-dimension breakdown
    #[command(name = "score", alias = "ai-score", display_order = 1)]
    AiScore(AiScoreArgs),

    /// Generate a State of AI-Generated Flutter Code report
    #[command(name = "ai-report", display_order = 4)]
    AiReport(AiReportArgs),

    /// Analyze code provenance — detect AI-generated vs human-written code
    #[command(display_order = 4)]
    Provenance(ProvenanceArgs),

    /// Manage Flutter app — health, deps, architecture, maintenance, build
    #[command(display_order = 8)]
    Manage(ManageArgs),

    /// Start Falcon MCP server (stdio) for AI tool integration
    #[command(name = "mcp", display_order = 9)]
    Mcp,

    /// Review what an agent did through falcon-mcp or the falcon CLI: every tool call and command with its data and screenshots
    #[command(name = "session", display_order = 9)]
    Session(SessionArgs),

    /// List or prune the screenshots, journeys, verify evidence and reports Falcon kept for a project
    #[command(name = "outputs", display_order = 9)]
    Outputs(OutputsArgs),

    /// Post analysis results as a GitHub PR comment
    #[command(name = "pr-comment", display_order = 5)]
    PrComment(PrCommentArgs),

    /// Send webhook notification with analysis results
    #[command(display_order = 5)]
    Webhook(WebhookArgs),

    /// Record and view AI tool benchmark comparisons
    #[command(name = "benchmark-db", display_order = 6)]
    BenchmarkDb(BenchmarkDbArgs),

    /// Simulate a refactoring and analyze impact
    #[command(name = "refactor-sim", display_order = 4)]
    RefactorSim(RefactorSimArgs),

    /// Generate test stubs from code analysis
    #[command(name = "test-gen", display_order = 4)]
    TestGen(TestGenArgs),

    /// Scan for security vulnerabilities and anti-patterns
    #[command(name = "vuln-scan", display_order = 4)]
    VulnScan(VulnScanArgs),

    /// Profile AI tools based on benchmark data
    #[command(name = "ai-profile", display_order = 4)]
    AiProfile(AiProfileArgs),

    /// Discover patterns that could become new rules
    #[command(name = "discover-rules", display_order = 4)]
    DiscoverRules(DiscoverRulesArgs),

    /// Track fix acceptance/rejection effectiveness
    #[command(name = "fix-track", display_order = 6)]
    FixTrack(FixTrackArgs),

    /// Record a project into the cross-project learning database
    #[command(display_order = 12)]
    Learn(LearnArgs),

    /// Predict production risks based on code patterns
    #[command(name = "predict", display_order = 4)]
    Predict(PredictArgs),

    /// Check Flutter upgrade compatibility (deprecated APIs)
    #[command(name = "upgrade-check")]
    UpgradeCheck(UpgradeCheckArgs),

    /// Local multi-project score table (no hosted service)
    #[command(display_order = 10)]
    Cloud(CloudArgs),

    /// Local policy checks, audit log and compliance report
    #[command(display_order = 10)]
    Enterprise(EnterpriseArgs),

    /// Marketplace (no hosted marketplace exists yet)
    #[command(display_order = 10)]
    Marketplace(MarketplaceArgs),

    /// Evaluate project for Falcon certification
    #[command(display_order = 10)]
    Certify(CertifyArgs),

    /// List the integrations that ship with Falcon
    #[command(display_order = 10)]
    Partners,

    /// Analyze platform channel code (Kotlin/Swift)
    #[command(name = "check-platform", display_order = 2)]
    CheckPlatform(CheckPlatformArgs),

    /// Analyze code generation quality (.g.dart, .freezed.dart, etc.)
    #[command(name = "check-codegen", display_order = 2)]
    CheckCodegen(CheckCodegenArgs),

    /// Run DevTools-style performance analysis
    #[command(name = "check-perf", display_order = 2)]
    CheckPerf(CheckPerfArgs),

    /// Start the Falcon HTTP API server
    #[command(name = "api", display_order = 9)]
    Api(ApiArgs),

    /// Serve fake backend responses, optionally to a running debug app
    #[command(name = "mock", display_order = 9)]
    Mock(MockArgs),

    /// Detect convention drift in new or changed code
    #[command(name = "drift", display_order = 4)]
    Drift(DriftArgs),

    /// Self-tune rules based on usage patterns and suppression history
    #[command(name = "self-tune", display_order = 7)]
    SelfTune(SelfTuneArgs),

    /// Track AI Code Quality Score over time
    #[command(name = "score-track", display_order = 6)]
    ScoreTrack(ScoreTrackArgs),

    /// Auto-detect team conventions (naming, architecture, state management)
    #[command(display_order = 4)]
    Conventions(ConventionsArgs),

    /// Diagnose the project's toolchain and install or repair what's missing
    Doctor(DoctorArgs),

    /// Quick readiness check before running or screenshotting the app:
    /// Flutter SDK, devices, project pub get state, VM Service (with
    /// --attach) and next steps. Takes a few seconds; no screenshot.
    Preflight(PreflightArgs),

    /// Experimental / extended commands (see council roadmap)
    #[command(
        name = "x",
        about = "Experimental / extended commands (see council roadmap)",
        display_order = 99
    )]
    X(XArgs),
}
