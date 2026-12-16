use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::AssetAudit(AssetAuditArgs {
            path,
            output,
            size_threshold_kb,
            no_html,
        }) => handle_asset_audit(path, output, size_threshold_kb, no_html)?,
        Commands::ThemeAudit(ThemeAuditArgs {
            path,
            output,
            no_html,
        }) => handle_theme_audit(path, output, no_html)?,
        Commands::L10nCoverage(L10nCoverageArgs {
            path,
            output,
            no_html,
        }) => handle_l10n_coverage(path, output, no_html)?,
        Commands::DeeplinkValidate(DeeplinkValidateArgs {
            path,
            output,
            no_html,
        }) => handle_deeplink_validate(path, output, no_html)?,
        Commands::AnimationAudit(AnimationAuditArgs {
            path,
            output,
            no_html,
        }) => handle_animation_audit(path, output, no_html)?,
        Commands::GoldenGen(GoldenGenArgs {
            path,
            output_dir,
            dry_run,
            html_output,
            no_html,
        }) => handle_golden_gen(path, output_dir, dry_run, html_output, no_html)?,
        _ => unreachable!("Flutter quality command routed to the wrong handler"),
    }

    Ok(())
}
