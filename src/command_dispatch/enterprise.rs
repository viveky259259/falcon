use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::Cloud(CloudArgs { action }) => handle_cloud(action)?,
        Commands::Enterprise(EnterpriseArgs { action }) => handle_enterprise(action)?,
        Commands::Marketplace(MarketplaceArgs { query }) => handle_marketplace(query)?,
        Commands::Certify(CertifyArgs { path }) => handle_certify(path)?,
        Commands::Partners => handle_partners()?,
        Commands::Drift(DriftArgs { path, since, json }) => handle_drift(path, since, json)?,
        _ => unreachable!("enterprise command routed to the wrong handler"),
    }

    Ok(())
}
