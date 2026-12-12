use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::Doctor(DoctorArgs {
            path,
            fix,
            yes,
            dry_run,
            only,
            skip,
            channel,
            flutter_version,
            dir,
            format,
            offline,
        }) => {
            let opts = falcon::doctor::DoctorOptions {
                root: path,
                fix,
                yes,
                dry_run,
                only,
                skip,
                channel: channel.map(|c| c.as_str().to_string()),
                flutter_version,
                dir,
                json: matches!(format, DoctorFormat::Json),
                // The CLI always has a terminal to print to.
                silent: false,
                offline,
            };
            let code = falcon::doctor::run(&opts)?;
            std::process::exit(code);
        }
        Commands::Preflight(PreflightArgs {
            path,
            attach,
            no_devices,
            format,
        }) => {
            // A CLI process never owns a run_app session; only `attach`
            // reaches a running app.
            let report =
                falcon::runtime::preflight::run(falcon::runtime::preflight::PreflightOptions {
                    path,
                    attach,
                    list_devices: !no_devices,
                    session: None,
                });
            match format {
                DoctorFormat::Json => println!("{}", serde_json::to_string_pretty(&report)?),
                DoctorFormat::Text => {
                    println!("{}", falcon::runtime::preflight::render_text(&report))
                }
            }
            Ok(())
        }
        _ => unreachable!("environment group received a non-environment command"),
    }
}
