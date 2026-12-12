
use super::*;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pubspec.yaml"), "name: demo\n").unwrap();
    std::fs::create_dir_all(dir.path().join("lib/src")).unwrap();
    std::fs::write(dir.path().join("lib/src/a.dart"), "").unwrap();
    dir
}

#[test]
fn root_is_the_nearest_pubspec_from_a_file_or_folder() {
    let p = project();
    let root = p.path().canonicalize().unwrap();
    assert_eq!(
        project_root(&p.path().join("lib/src/a.dart")),
        Some(root.clone())
    );
    assert_eq!(project_root(&p.path().join("lib")), Some(root));
    assert_eq!(project_root(Path::new("/")), None);
}

#[test]
fn ensure_writes_readme_and_ignores_volatile_folders_once() {
    let p = project();
    let sessions = ensure(p.path(), "sessions").unwrap();
    assert!(sessions.is_dir());
    let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
    assert!(ignore.contains("cache/") && ignore.contains("runtime/"));
    std::fs::write(p.path().join(".falcon-data/README.md"), "mine").unwrap();
    ensure(p.path(), "cache").unwrap();
    assert_eq!(
        std::fs::read_to_string(p.path().join(".falcon-data/README.md")).unwrap(),
        "mine"
    );
}

#[test]
fn stamps_are_utc_and_sortable() {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_796_550_015_123);
    assert_eq!(stamp(t), "20261206-094015-123");
    assert_eq!(stamp(std::time::UNIX_EPOCH), "19700101-000000-000");
}

#[test]
fn outputs_are_placed_indexed_listed_and_pruned() {
    let p = project();
    let shot = output_path(p.path(), "screenshots", "after tap!", "png").unwrap();
    assert!(shot.starts_with(p.path().join(".falcon-data/outputs/screenshots")));
    assert!(shot
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("-after-tap.png"));
    std::fs::write(&shot, b"png").unwrap();
    record_output(p.path(), "screenshots", &shot, "mcp:screenshot", true).unwrap();
    let listed = list_outputs(p.path(), Some("screenshots"));
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].tool, "mcp:screenshot");
    assert!(listed[0].managed);
    assert!(!listed[0].path.starts_with('/'));
    let mut older = Vec::new();
    for i in 0..3 {
        let f = output_path(p.path(), "screenshots", &format!("n{i}"), "png").unwrap();
        std::fs::write(&f, b"").unwrap();
        record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
        older.push(f);
    }
    // Named by a caller, timestamp-shaped and older than everything:
    // never pruned, and neither is a file nobody recorded.
    let dir = p.path().join(".falcon-data/outputs/screenshots");
    let explicit = dir.join("20000101-000000-000-mine.png");
    std::fs::write(&explicit, b"").unwrap();
    record_output(p.path(), "screenshots", &explicit, "mcp:screenshot", false).unwrap();
    let unknown = dir.join("20000102-000000-000-x.png");
    std::fs::write(&unknown, b"").unwrap();
    let pruned = prune_kind(p.path(), "screenshots", 2);
    assert_eq!(pruned.removed, 2, "{pruned:?}");
    assert!(pruned.failed.is_empty());
    assert!(
        !shot.exists() && !older[0].exists(),
        "the oldest managed go"
    );
    assert!(
        older[1].exists() && older[2].exists(),
        "the newest are kept"
    );
    assert!(explicit.exists(), "explicit outputs are kept");
    assert!(unknown.exists(), "unrecorded files are kept");
    let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
    assert!(ignore.contains("outputs/"));
}

#[test]
fn an_explicit_output_inside_a_managed_one_keeps_its_parent() {
    let p = project();
    let parent = output_path(p.path(), "journeys", "old", "").unwrap();
    std::fs::create_dir_all(&parent).unwrap();
    record_output(p.path(), "journeys", &parent, "mcp:journey", true).unwrap();
    let nested = parent.join("mine");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("shot.png"), b"").unwrap();
    record_output(p.path(), "journeys", &nested, "mcp:journey", false).unwrap();
    for i in 0..3 {
        let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
        std::fs::create_dir_all(&d).unwrap();
        record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
    }
    let pruned = prune_kind(p.path(), "journeys", 1);
    assert_eq!(pruned.removed, 2, "{pruned:?}");
    assert!(
        nested.join("shot.png").exists(),
        "the explicit output survives"
    );
    // Recording a new explicit output nested in a managed folder also
    // protects that folder.
    let newest = output_path(p.path(), "journeys", "new", "").unwrap();
    std::fs::create_dir_all(newest.join("inner")).unwrap();
    record_output(p.path(), "journeys", &newest, "mcp:journey", true).unwrap();
    record_output(
        p.path(),
        "journeys",
        &newest.join("inner"),
        "mcp:journey",
        false,
    )
    .unwrap();
    assert!(newest.join("inner").exists());
}

#[test]
fn an_explicit_report_inside_a_managed_journey_keeps_it() {
    let p = project();
    let journey = output_path(p.path(), "journeys", "old", "").unwrap();
    std::fs::create_dir_all(&journey).unwrap();
    record_output(p.path(), "journeys", &journey, "mcp:journey", true).unwrap();
    // `falcon check -o <journey>/report.html`: another kind, explicit.
    let report = journey.join("report.html");
    std::fs::write(&report, b"").unwrap();
    record_output_at(&report, "reports", "cli:check", false).unwrap();
    let outside = p.path().join("falcon-report.html");
    std::fs::write(&outside, b"").unwrap();
    record_output_at(&outside, "reports", "cli:check", false).unwrap();
    assert_eq!(
        list_outputs(p.path(), Some("reports")).len(),
        1,
        "only paths in .falcon-data are indexed"
    );
    for i in 0..3 {
        let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
        std::fs::create_dir_all(&d).unwrap();
        record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
    }
    prune_kind(p.path(), "journeys", 1);
    assert!(
        report.exists(),
        "the explicit report and its folder survive"
    );
}

#[cfg(unix)]
#[test]
fn a_selected_symlink_keeps_its_journey() {
    let p = project();
    let journey = output_path(p.path(), "journeys", "old", "").unwrap();
    std::fs::create_dir_all(&journey).unwrap();
    record_output(p.path(), "journeys", &journey, "mcp:journey", true).unwrap();
    let target = p.path().join("real-report.html");
    std::fs::write(&target, b"").unwrap();
    let link = journey.join("report.html");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    record_output_at(&link, "reports", "cli:check", false).unwrap();
    for i in 0..3 {
        let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
        std::fs::create_dir_all(&d).unwrap();
        record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
    }
    prune_kind(p.path(), "journeys", 1);
    assert!(
        link.symlink_metadata().is_ok(),
        "the chosen link and its journey survive"
    );
}

#[cfg(unix)]
#[test]
fn nothing_is_pruned_when_the_index_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let p = project();
    let mut dirs = Vec::new();
    for i in 0..3 {
        let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
        std::fs::create_dir_all(&d).unwrap();
        record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
        dirs.push(d);
    }
    let index = p.path().join(".falcon-data/outputs/index.jsonl");
    std::fs::set_permissions(&index, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::OpenOptions::new()
        .append(true)
        .open(&index)
        .is_ok()
    {
        return; // running as root: permissions don't bind
    }
    // A pin that can't be written is an error, and no pruning follows.
    let mine = dirs[0].join("mine.html");
    std::fs::write(&mine, b"").unwrap();
    assert!(record_output_at(&mine, "reports", "cli:check", false).is_err());
    let pruned = prune_kind(p.path(), "journeys", 1);
    assert_eq!(pruned.removed, 0);
    assert_eq!(pruned.failed.len(), 1, "{pruned:?}");
    assert!(dirs.iter().all(|d| d.exists()));
    std::fs::set_permissions(&index, std::fs::Permissions::from_mode(0o644)).unwrap();
    // Writable again, the lost pin is still honoured: the journey holds
    // a report written right after it was recorded (well inside any
    // time window) that its record never saw.
    let pruned = prune_kind(p.path(), "journeys", 1);
    assert!(pruned.failed.is_empty(), "{pruned:?}");
    assert_eq!(pruned.removed, 1, "only the untouched older journey goes");
    assert!(mine.exists(), "the unrecorded report survives");
    assert!(!dirs[1].exists() && dirs[2].exists());
}

#[test]
fn a_pinned_overwrite_survives_even_when_it_looks_unchanged() {
    let p = project();
    let shots: Vec<_> = (0..3)
        .map(|i| {
            let f = output_path(p.path(), "screenshots", &format!("s{i}"), "png").unwrap();
            std::fs::write(&f, b"falcon").unwrap();
            record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
            f
        })
        .collect();
    // `-o` onto Falcon's oldest screenshot: pinned first, then a
    // same-size write whose mtime is put back, as on a filesystem with
    // coarse timestamps. Its fingerprint can't tell; the pin can.
    let mtime = std::fs::metadata(&shots[0]).unwrap().modified().unwrap();
    pin_output_at(&shots[0], "reports", "cli:check").unwrap();
    std::fs::write(&shots[0], b"report").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&shots[0])
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    let pruned = prune_kind(p.path(), "screenshots", 1);
    assert_eq!(pruned.removed, 1, "{pruned:?}");
    assert_eq!(std::fs::read(&shots[0]).unwrap(), b"report");
    assert!(!shots[1].exists() && shots[2].exists());
}

#[test]
fn a_partial_index_write_stops_pruning_but_not_pinning() {
    let p = project();
    let shots: Vec<_> = (0..3)
        .map(|i| {
            let f = output_path(p.path(), "screenshots", &format!("s{i}"), "png").unwrap();
            std::fs::write(&f, b"x").unwrap();
            record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
            f
        })
        .collect();
    // A pin whose write was cut short...
    let index = p.path().join(".falcon-data/outputs/index.jsonl");
    // (cut inside a multi-byte character, so the line isn't even UTF-8)
    let mut bytes = std::fs::read(&index).unwrap();
    bytes.extend_from_slice(b"{\"kind\":\"reports\",\"path\":\"caf\xc3");
    std::fs::write(&index, bytes).unwrap();
    // ...then a retry that succeeds, on a line of its own.
    pin_output_at(&shots[0], "reports", "cli:check").unwrap();
    assert!(list_outputs(p.path(), Some("reports"))
        .iter()
        .any(|r| shots[0].ends_with(&r.path)));
    let pruned = prune_kind(p.path(), "screenshots", 1);
    assert_eq!(pruned.removed, 0);
    assert!(
        pruned.failed[0].1.contains("isn't a whole record"),
        "{pruned:?}"
    );
    assert!(pruned.failed[0].1.starts_with("line 4 "), "{pruned:?}");
    assert!(shots.iter().all(|s| s.exists()));
    // With the fragment removed, pruning resumes and honours the pin.
    let bytes = std::fs::read(&index).unwrap();
    let kept: Vec<&[u8]> = bytes
        .split(|b| *b == b'\n')
        .filter(|l| std::str::from_utf8(l).is_ok())
        .collect();
    std::fs::write(&index, kept.join(&b'\n')).unwrap();
    let pruned = prune_kind(p.path(), "screenshots", 1);
    assert_eq!(pruned.removed, 1, "{pruned:?}");
    assert!(shots[0].exists(), "pinned");
    assert!(!shots[1].exists() && shots[2].exists());
}

#[test]
fn an_explicit_pin_takes_no_managed_slot() {
    let p = project();
    let shots: Vec<_> = (0..3)
        .map(|i| {
            let f = output_path(p.path(), "screenshots", &format!("s{i}"), "png").unwrap();
            std::fs::write(&f, b"x").unwrap();
            record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
            f
        })
        .collect();
    // With the limit at 3, pinning an explicit screenshot removes none.
    let mine = p.path().join(".falcon-data/outputs/screenshots/mine.png");
    pin_output_at(&mine, "screenshots", "mcp:screenshot").unwrap();
    let pruned = prune_kind_except(p.path(), "screenshots", 3, Some(&mine), false);
    assert_eq!(pruned.removed, 0);
    assert!(shots.iter().all(|s| s.exists()));
}

#[test]
fn a_path_in_folders_not_yet_created_is_still_pinned() {
    let p = project();
    // Not canonical on purpose (macOS temp dirs sit behind /var -> /private/var).
    let path = p
        .path()
        .join(".falcon-data/outputs/journeys/old/new/shot.png");
    pin_output_at(&path, "journeys", "mcp:journey").unwrap();
    let tail: PathBuf = ["journeys", "old", "new", "shot.png"].iter().collect();
    let index = read_index(&p.path().canonicalize().unwrap());
    assert!(
        index
            .iter()
            .any(|r| !r.managed && Path::new(&r.path).ends_with(&tail)),
        "{index:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_link_inside_a_managed_output_keeps_it() {
    let p = project();
    let outside = tempfile::tempdir().unwrap();
    let journey = output_path(p.path(), "journeys", "old", "").unwrap();
    std::fs::create_dir_all(&journey).unwrap();
    record_output(p.path(), "journeys", &journey, "mcp:journey", true).unwrap();
    // A report written through a linked folder: its pin resolves
    // outside the project, so the link itself must keep the journey.
    let link = journey.join("reports");
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();
    std::fs::write(link.join("report.html"), b"").unwrap();
    record_output_at(&link.join("report.html"), "reports", "cli:check", false).unwrap();
    for i in 0..2 {
        let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
        std::fs::create_dir_all(&d).unwrap();
        record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
    }
    prune_kind(p.path(), "journeys", 1);
    assert!(
        link.symlink_metadata().is_ok(),
        "the journey holding the link is kept"
    );
}

#[test]
fn an_ignore_file_that_is_not_utf8_is_kept() {
    let p = project();
    std::fs::create_dir_all(p.path().join(".falcon-data")).unwrap();
    std::fs::write(p.path().join(".falcon-data/.gitignore"), b"mine\xff/\n").unwrap();
    ensure(p.path(), "x").unwrap();
    let bytes = std::fs::read(p.path().join(".falcon-data/.gitignore")).unwrap();
    assert!(bytes.starts_with(b"mine\xff/\n"));
    assert!(String::from_utf8_lossy(&bytes).contains("outputs/"));
}

#[cfg(unix)]
#[test]
fn an_unconfirmable_new_output_takes_no_slot() {
    let p = project();
    let journeys: Vec<_> = (0..3)
        .map(|i| {
            let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
            std::fs::create_dir_all(&d).unwrap();
            record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
            d
        })
        .collect();
    // A new journey holding a link can never be pruned, so recording it
    // at a limit of 3 must not push one out...
    let odd = output_path(p.path(), "journeys", "odd", "").unwrap();
    std::fs::create_dir_all(&odd).unwrap();
    std::os::unix::fs::symlink(p.path(), odd.join("link")).unwrap();
    record_output_keeping(p.path(), "journeys", &odd, "mcp:journey", true, 3).unwrap();
    assert!(journeys.iter().all(|d| d.exists()) && odd.exists());
    // ...while a confirmable new one does take a slot.
    let new = output_path(p.path(), "journeys", "new", "").unwrap();
    std::fs::create_dir_all(&new).unwrap();
    record_output_keeping(p.path(), "journeys", &new, "mcp:journey", true, 3).unwrap();
    assert!(!journeys[0].exists() && journeys[1].exists() && new.exists());
}

#[test]
fn a_new_output_holding_a_pin_takes_no_slot() {
    let p = project();
    let journeys: Vec<_> = (0..3)
        .map(|i| {
            let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
            std::fs::create_dir_all(&d).unwrap();
            record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
            d
        })
        .collect();
    // A report pinned inside a new journey's folder before the journey
    // is recorded: the journey can never be pruned, so at a limit of 3
    // recording it must not push out an older one.
    let held = output_path(p.path(), "journeys", "held", "").unwrap();
    std::fs::create_dir_all(&held).unwrap();
    pin_output_at(&held.join("report.html"), "reports", "cli:check").unwrap();
    std::fs::write(held.join("report.html"), b"").unwrap();
    record_output_keeping(p.path(), "journeys", &held, "mcp:journey", true, 3).unwrap();
    assert!(journeys.iter().all(|d| d.exists()) && held.exists());
}

#[test]
fn ensure_adds_missing_ignore_entries_and_keeps_the_users() {
    let p = project();
    std::fs::create_dir_all(p.path().join(".falcon-data")).unwrap();
    std::fs::write(p.path().join(".falcon-data/.gitignore"), "mine/\ncache/").unwrap();
    ensure(p.path(), "x").unwrap();
    let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
    assert!(ignore.starts_with("mine/\ncache/\n"), "{ignore}");
    assert_eq!(ignore.matches("cache/").count(), 1);
    assert!(ignore.contains("runtime/"));
}

#[test]
fn clearing_leaves_another_servers_record_alone() {
    let p = project();
    let app = RunningApp {
        project: p.path().display().to_string(),
        device: None,
        vm_service_uri: "ws://b".into(),
        app_id: None,
        server_pid: std::process::id(),
        started_at_unix: 1,
        falcon_version: "t".into(),
    };
    write_running_app(p.path(), &app).unwrap();
    clear_running_app_if(p.path(), std::process::id(), "ws://a");
    assert!(
        read_running_app(p.path()).is_some(),
        "a different app's record is kept"
    );
    clear_running_app_if(p.path(), std::process::id(), "ws://b");
    assert!(read_running_app(p.path()).is_none());
}

#[test]
fn clearing_waits_for_the_lock_and_rereads_the_record() {
    let p = project();
    let app = |uri: &str| RunningApp {
        project: p.path().display().to_string(),
        device: None,
        vm_service_uri: uri.into(),
        app_id: None,
        server_pid: std::process::id(),
        started_at_unix: 1,
        falcon_version: "t".into(),
    };
    write_running_app(p.path(), &app("ws://a")).unwrap();
    // Server B holds the lock while it replaces A's record; A's clear,
    // started meanwhile, must see B's record and leave it.
    let lock = lock_running_app(p.path()).unwrap();
    let root = p.path().to_path_buf();
    let a = std::thread::spawn(move || clear_running_app_if(&root, std::process::id(), "ws://a"));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!a.is_finished(), "clearing waits for the lock");
    let json = serde_json::to_string(&app("ws://b")).unwrap();
    std::fs::write(running_app_file(p.path()), json).unwrap();
    drop(lock);
    a.join().unwrap();
    assert_eq!(
        read_running_app(p.path()).map(|r| r.vm_service_uri),
        Some("ws://b".into())
    );
}

#[test]
fn running_app_round_trips_and_stale_records_are_dropped() {
    let p = project();
    let mut app = RunningApp {
        project: p.path().display().to_string(),
        device: Some("macos".into()),
        vm_service_uri: "ws://127.0.0.1:1/ws".into(),
        app_id: Some("a1".into()),
        server_pid: std::process::id(),
        started_at_unix: 1,
        falcon_version: "test".into(),
    };
    write_running_app(p.path(), &app).unwrap();
    assert_eq!(read_running_app(p.path()), Some(app.clone()));
    clear_running_app(p.path());
    assert_eq!(read_running_app(p.path()), None);

    app.server_pid = u32::MAX - 1; // no such process
    write_running_app(p.path(), &app).unwrap();
    if cfg!(unix) {
        assert_eq!(read_running_app(p.path()), None);
        assert!(!running_app_file(p.path()).exists());
    }
}
