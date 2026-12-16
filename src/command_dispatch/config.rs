use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::Init(InitArgs { path }) => handle_init(path)?,
        Commands::Baseline(BaselineArgs { action }) => handle_baseline(action)?,
        Commands::Docs(DocsArgs { output }) => handle_docs(output)?,
        Commands::Validate(ValidateArgs { path }) => handle_validate(path)?,
        Commands::Explain(ExplainArgs { rule }) => handle_explain(rule)?,
        Commands::Preset(PresetArgs { action }) => handle_preset(action)?,
        Commands::Update(UpdateArgs { version, list }) => handle_update(version, list)?,
        Commands::StabilityContract => handle_stability_contract()?,
        Commands::DeprecationStatus => handle_deprecation_status()?,
        Commands::Suppress(SuppressArgs { action }) => handle_suppress(action)?,
        Commands::SelfTune(SelfTuneArgs { path }) => handle_self_tune(path)?,
        _ => unreachable!("config command routed to the wrong handler"),
    }

    Ok(())
}
