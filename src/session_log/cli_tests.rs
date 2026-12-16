use super::*;
use crate::session_log::{list_session_dirs, Session};
use clap::{Arg, ArgAction, ArgGroup, Command};

fn falcon() -> Command {
    let path = || Arg::new("path").default_value(".");
    Command::new("falcon")
        .subcommand(
            Command::new("screenshot")
                .arg(path())
                .arg(
                    Arg::new("out")
                        .long("out")
                        .default_value("falcon-screenshot.png"),
                )
                .arg(Arg::new("api_token").long("api-token"))
                .arg(Arg::new("pin").long("pin"))
                .arg(
                    Arg::new("define")
                        .long("dart-define")
                        .action(ArgAction::Append),
                )
                .arg(Arg::new("json").long("json").action(ArgAction::SetTrue))
                // As clap's derive adds one per variant: not an argument.
                .group(
                    ArgGroup::new("Screenshot")
                        .args(["out", "json"])
                        .multiple(true),
                ),
        )
        .subcommand(Command::new("check").arg(path()))
        .subcommand(Command::new("graph").arg(path()))
        .subcommand(Command::new("session").subcommand(Command::new("serve").arg(path())))
        .subcommand(Command::new("mcp"))
}

fn run_of(args: &[&str]) -> Option<CliRun> {
    let argv: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let mut command = falcon();
    let matches = command.try_get_matches_from_mut(&argv).unwrap();
    CliRun::new(&argv, &command, &matches)
}

fn flutter_project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("pubspec.yaml"), "name: app\n").unwrap();
    tmp
}

fn env_in(cwd: &Path) -> CliEnv {
    CliEnv {
        enabled: true,
        cwd: Some(cwd.to_path_buf()),
        ..Default::default()
    }
}

/// Record `falcon check <project>` as if it started at `started`.
fn record_check_at(project: &Path, started: SystemTime, env: &CliEnv) -> Option<PathBuf> {
    let mut run = run_of(&["falcon", "check", project.to_str().unwrap()]).unwrap();
    run.started = started;
    record_run(&run, &Outcome::Exit(0), Duration::from_millis(40), env).unwrap()
}

fn sessions(project: &Path) -> Vec<PathBuf> {
    list_session_dirs(&project.join(SESSIONS_DIR))
}

#[test]
fn runs_within_the_idle_window_share_a_session() {
    let project = flutter_project();
    let env = env_in(project.path());
    let t0 = SystemTime::now() - Duration::from_secs(3600);
    let first = record_check_at(project.path(), t0, &env).unwrap();
    let second = record_check_at(project.path(), t0 + Duration::from_secs(29 * 60), &env).unwrap();
    assert_eq!(first, second);
    let session = Session::load(&first).unwrap();
    let seqs: Vec<u32> = session.events.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![1, 2]);
    assert_eq!(session.events[0].tool, "check");
    assert_eq!(session.meta.client.as_ref().unwrap()["name"], CLIENT_NAME);
    assert_eq!(
        session.meta.client.as_ref().unwrap()["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(sessions(project.path()).len(), 1);
}

#[test]
fn a_run_after_the_idle_window_starts_a_new_session() {
    let project = flutter_project();
    let env = env_in(project.path());
    let t0 = SystemTime::now() - Duration::from_secs(7200);
    let first = record_check_at(project.path(), t0, &env).unwrap();
    let later = record_check_at(project.path(), t0 + Duration::from_secs(31 * 60), &env).unwrap();
    assert_ne!(first, later);
    assert_eq!(sessions(project.path()).len(), 2);
    assert_eq!(Session::load(&later).unwrap().events[0].seq, 1);
}

#[test]
fn falcon_session_id_names_the_session() {
    let project = flutter_project();
    let env = CliEnv {
        session_id: Some("agent-run-7".into()),
        ..env_in(project.path())
    };
    let t0 = SystemTime::now() - Duration::from_secs(10 * 3600);
    let first = record_check_at(project.path(), t0, &env).unwrap();
    // Even hours apart, the named session is used.
    let second = record_check_at(project.path(), t0 + Duration::from_secs(5 * 3600), &env);
    assert_eq!(first.file_name().unwrap(), "agent-run-7");
    assert_eq!(second.unwrap(), first);
    assert_eq!(Session::load(&first).unwrap().events.len(), 2);

    // A name that would leave the sessions folder is ignored.
    let escape = CliEnv {
        session_id: Some("../escape".into()),
        ..env_in(project.path())
    };
    let dir = record_check_at(project.path(), SystemTime::now(), &escape).unwrap();
    assert_eq!(dir.parent().unwrap(), first.parent().unwrap());
    assert!(!project.path().join(".falcon-data/escape").exists());
}

#[test]
fn falcon_session_log_off_records_nothing() {
    let project = flutter_project();
    let env = CliEnv {
        enabled: false,
        ..env_in(project.path())
    };
    assert_eq!(
        record_check_at(project.path(), SystemTime::now(), &env),
        None
    );
    assert!(!project.path().join(".falcon-data").exists());
}

#[test]
fn no_flutter_project_records_nothing() {
    let plain = tempfile::tempdir().unwrap();
    let env = env_in(plain.path());
    assert_eq!(record_check_at(plain.path(), SystemTime::now(), &env), None);
    let mut run = run_of(&["falcon", "check"]).unwrap();
    run.started = SystemTime::now();
    let recorded = record_run(&run, &Outcome::Exit(0), Duration::ZERO, &env).unwrap();
    assert_eq!(recorded, None);
    assert!(!plain.path().join(".falcon-data").exists());
}

#[test]
fn falcon_session_dir_and_cwd_project_are_honoured() {
    let project = flutter_project();
    let custom = tempfile::tempdir().unwrap();
    let env = CliEnv {
        sessions_dir: Some(custom.path().to_path_buf()),
        ..env_in(&project.path().join("lib"))
    };
    std::fs::create_dir_all(project.path().join("lib")).unwrap();
    // `falcon check` with the default path: the project is cwd's.
    let run = run_of(&["falcon", "check"]).unwrap();
    let dir = record_run(&run, &Outcome::Error("boom".into()), Duration::ZERO, &env)
        .unwrap()
        .unwrap();
    assert_eq!(dir.parent().unwrap(), custom.path());
    let session = Session::load(&dir).unwrap();
    assert!(!session.events[0].ok);
    assert_eq!(session.events[0].result, json!("boom"));
    assert!(!project.path().join(".falcon-data").exists());
}

#[test]
fn secrets_in_arguments_are_redacted() {
    let project = flutter_project();
    let p = project.path().to_str().unwrap();
    let token = "sk-live-abcdef1234567890XYZ";
    let run = run_of(&[
        "falcon",
        "screenshot",
        p,
        "--api-token",
        token,
        "--pin",
        "4821",
        "--dart-define=API_SECRET=hunter22",
        "--json",
    ])
    .unwrap();
    let failed = Outcome::Error(format!("auth failed for {token}"));
    let dir = record_run(&run, &failed, Duration::ZERO, &env_in(project.path()))
        .unwrap()
        .unwrap();
    let text = std::fs::read_to_string(dir.join(crate::session_log::EVENTS_FILE)).unwrap();
    for secret in [token, "4821", "hunter22"] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    let event = &Session::load(&dir).unwrap().events[0];
    assert_eq!(event.tool, "screenshot");
    assert_eq!(event.args["options"]["json"], "true");
    assert!(event.args["options"].get("Screenshot").is_none());
    assert_eq!(event.args["argv"][0], "screenshot");
    assert!(event
        .result
        .as_str()
        .unwrap()
        .starts_with("auth failed for"));
}

#[test]
fn screenshots_the_command_wrote_are_recorded() {
    let project = flutter_project();
    let p = project.path().to_str().unwrap();
    let run = run_of(&["falcon", "screenshot", p, "--out", "shot.png"]).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    let png = [b"\x89PNG\r\n\x1a\n".as_slice(), b"pixels"].concat();
    std::fs::write(project.path().join("shot.png"), &png).unwrap();
    let dir = record_run(
        &run,
        &Outcome::Exit(0),
        Duration::ZERO,
        &env_in(project.path()),
    )
    .unwrap()
    .unwrap();
    let event = &Session::load(&dir).unwrap().events[0];
    assert_eq!(event.images, vec!["images/0001-0.png"]);
    assert_eq!(std::fs::read(dir.join(&event.images[0])).unwrap(), png);
}

#[test]
fn session_commands_mcp_and_graph_are_not_recorded() {
    assert!(run_of(&["falcon", "session", "serve", "."]).is_none());
    assert!(run_of(&["falcon", "mcp"]).is_none());
    assert!(run_of(&["falcon", "graph", "."]).is_none());
    assert!(run_of(&["falcon"]).is_none());
    assert!(run_of(&["falcon", "check"]).is_some());
}

#[test]
fn cli_sessions_are_live_within_the_idle_window() {
    let project = flutter_project();
    let env = env_in(project.path());
    let now = SystemTime::now();
    let dir = record_check_at(project.path(), now, &env).unwrap();
    let session = Session::load(&dir).unwrap();
    let now_ms = crate::session_log::recorder::unix_ms(now);
    assert!(is_active(&session));
    assert!(is_active_at(&session, now_ms + 29 * 60 * 1000));
    assert!(!is_active_at(&session, now_ms + 31 * 60 * 1000));
    let mut mcp = session.clone();
    mcp.meta.client = Some(json!({"name": "claude-code"}));
    assert!(!is_active_at(&mcp, now_ms));
}
