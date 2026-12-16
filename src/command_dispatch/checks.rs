use super::*;

/// Project and platform checks read a Flutter project root. Without this guard
/// a mistyped path silently reports "no issues" and exits 0.
fn ensure_project_dir(command: &Commands) -> Result<()> {
    let path = match command {
        Commands::CheckDependencies(CheckDependenciesArgs { path, .. })
        | Commands::CheckAssets(CheckAssetsArgs { path, .. })
        | Commands::CheckA11y(CheckA11yArgs { path, .. })
        | Commands::CheckPods(CheckPodsArgs { path, .. })
        | Commands::CheckPlatformDeps(CheckPlatformDepsArgs { path, .. })
        | Commands::CheckUnusedL10n(CheckUnusedL10nArgs { path, .. })
        | Commands::CheckPromotedDeps(CheckPromotedDepsArgs { path, .. })
        | Commands::CheckPlatform(CheckPlatformArgs { path })
        | Commands::CheckCodegen(CheckCodegenArgs { path }) => path,
        _ => return Ok(()),
    };
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }
    if !path.is_dir() {
        anyhow::bail!(
            "Expected a Flutter project directory, got a file: {}",
            path.display()
        );
    }
    Ok(())
}

pub(super) fn handle_command(command: Commands) -> Result<()> {
    ensure_project_dir(&command)?;
    match command {
        Commands::CheckUnusedCode(CheckUnusedCodeArgs {
            path,
            format,
            output,
        }) => handle_check_unused_code(path, format, output)?,
        Commands::CheckUnusedFiles(CheckUnusedFilesArgs {
            path,
            format,
            output,
        }) => handle_check_unused_files(path, format, output)?,
        Commands::CheckDependencies(CheckDependenciesArgs {
            path,
            format,
            output,
        }) => handle_check_dependencies(path, format, output)?,
        Commands::CheckAssets(CheckAssetsArgs { path, format }) => {
            handle_check_assets_preflight(path, format)?
        }
        Commands::CheckA11y(CheckA11yArgs { path, format }) => handle_check_a11y(path, format)?,
        Commands::CheckPods(CheckPodsArgs {
            path,
            format,
            refresh,
        }) => handle_check_pods(path, format, refresh)?,
        Commands::CheckPlatformDeps(CheckPlatformDepsArgs {
            path,
            format,
            refresh,
            platform,
        }) => handle_check_platform_deps(path, format, refresh, platform)?,
        Commands::CheckCycles(CheckCyclesArgs { path }) => handle_check_cycles(path)?,
        Commands::CheckUnusedParams(CheckUnusedParamsArgs {
            path,
            format,
            output,
        }) => handle_check_unused_params(path, format, output)?,
        Commands::CheckDeadCode(CheckDeadCodeArgs {
            path,
            format,
            output,
        }) => handle_check_dead_code(path, format, output)?,
        Commands::CheckUnusedL10n(CheckUnusedL10nArgs {
            path,
            format,
            output,
        }) => handle_check_unused_l10n(path, format, output)?,
        Commands::CheckPromotedDeps(CheckPromotedDepsArgs {
            path,
            format,
            output,
        }) => handle_check_promoted_deps(path, format, output)?,
        Commands::CheckUnusedConfidence(CheckUnusedConfidenceArgs {
            path,
            min_confidence,
            config,
        }) => handle_check_unused_confidence(path, min_confidence, config)?,
        Commands::CheckLayers(CheckLayersArgs { path }) => handle_check_layers(path)?,
        Commands::CheckImports(CheckImportsArgs { path }) => handle_check_imports(path)?,
        Commands::CheckWidgets(CheckWidgetsArgs { path }) => handle_check_widgets(path)?,
        Commands::CheckAsync(CheckAsyncArgs { path }) => handle_check_async(path)?,
        Commands::CheckPlatform(CheckPlatformArgs { path }) => handle_check_platform(path)?,
        Commands::CheckCodegen(CheckCodegenArgs { path }) => handle_check_codegen(path)?,
        Commands::CheckPerf(CheckPerfArgs { path }) => handle_check_perf(path)?,
        _ => unreachable!("check command routed to the wrong handler"),
    }

    Ok(())
}
