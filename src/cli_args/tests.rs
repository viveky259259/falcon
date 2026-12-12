use super::*;
use std::path::PathBuf;

#[test]
fn tracking_last_flags_reject_counts_that_show_nothing() {
    assert!(parse(&["falcon", "trends", "--last", "1"]).is_err());
    assert!(parse(&["falcon", "trends", "--last", "2"]).is_ok());
    assert!(parse(&["falcon", "perf-track", "--history", "--last", "0"]).is_err());
    assert!(parse(&["falcon", "score-track", "--history", "--last", "0"]).is_err());
    assert!(parse(&["falcon", "score-track", "--history", "--last", "3"]).is_ok());
}

#[test]
fn tracking_name_flags_reject_empty_values() {
    assert!(parse(&["falcon", "benchmark-db", "--tool", ""]).is_err());
    assert!(parse(&["falcon", "benchmark-db", "--tool", "  "]).is_err());
    assert!(parse(&["falcon", "fix-track", "--rule", "", "--report"]).is_err());
    match parse(&["falcon", "benchmark-db", "--tool", " cursor "])
        .unwrap()
        .command
    {
        Commands::BenchmarkDb(BenchmarkDbArgs { tool, .. }) => {
            assert_eq!(tool.as_deref(), Some("cursor"))
        }
        _ => panic!("expected benchmark-db command"),
    }
}

// The generated Clap command for Falcon's broad CLI exceeds the default
// macOS test-thread stack while parsing. Exercise the parser on a stack
// sized for that command graph.
fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    let args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || Cli::try_parse_from(args))
        .expect("spawn parser test thread")
        .join()
        .expect("parser test thread should not panic")
}

#[test]
fn screenshot_defaults_to_flutter_capture() {
    let cli = parse(&["falcon", "screenshot"]).unwrap();
    match cli.command {
        Commands::Screenshot(ScreenshotArgs {
            path,
            attach,
            out,
            device,
            window,
            source,
            json,
        }) => {
            assert_eq!(path, PathBuf::from("."));
            assert!(attach.is_none());
            assert_eq!(out, PathBuf::from("falcon-screenshot.png"));
            assert!(device.is_none());
            assert!(!window);
            assert_eq!(
                source,
                falcon::runtime::combined_capture::CaptureSource::Flutter
            );
            assert!(!json);
        }
        _ => panic!("expected screenshot command"),
    }
}

#[test]
fn screenshot_source_parses_and_conflicts_with_window() {
    let cli = parse(&[
        "falcon",
        "screenshot",
        "--source",
        "auto",
        "--device",
        "emulator-5554",
    ])
    .unwrap();
    match cli.command {
        Commands::Screenshot(ScreenshotArgs { source, device, .. }) => {
            assert_eq!(
                source,
                falcon::runtime::combined_capture::CaptureSource::Auto
            );
            assert_eq!(device.as_deref(), Some("emulator-5554"));
        }
        _ => panic!("expected screenshot command"),
    }
    assert!(parse(&["falcon", "screenshot", "--source", "both"]).is_err());
    assert!(parse(&["falcon", "screenshot", "--window", "--source", "native"]).is_err());
}

#[test]
fn screenshot_window_mode_rejects_vm_service_options() {
    assert!(parse(&[
        "falcon",
        "screenshot",
        "--window",
        "--attach",
        "ws://127.0.0.1:1234/ws",
    ])
    .is_err());
    assert!(parse(&["falcon", "screenshot", "--window", "--json"]).is_err());
}
