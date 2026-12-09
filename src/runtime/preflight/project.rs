//! The project check: pubspec name, Flutter app or not, and whether
//! `pub get` has run since pubspec.yaml last changed. File system only.

use std::path::Path;

use super::{ProjectInfo, PubGet, Status};

pub fn check_project(path: &Path) -> ProjectInfo {
    let mut info = ProjectInfo {
        status: Status::Ok,
        path: path.display().to_string(),
        name: None,
        flutter_app: None,
        pub_get: None,
        reason: None,
    };
    let pubspec = path.join("pubspec.yaml");
    let text = match std::fs::read_to_string(&pubspec) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            info.status = Status::Missing;
            info.reason = Some("no pubspec.yaml here".into());
            return info;
        }
        Err(e) => {
            info.status = Status::Unknown;
            info.reason = Some(format!("could not read pubspec.yaml: {e}"));
            return info;
        }
    };
    match serde_yaml::from_str::<serde_yaml::Value>(&text) {
        Ok(yaml) => {
            info.name = yaml["name"].as_str().map(str::to_string);
            info.flutter_app =
                Some(yaml["dependencies"]["flutter"]["sdk"].as_str() == Some("flutter"));
        }
        Err(e) => {
            info.status = Status::Unknown;
            info.reason = Some(format!("pubspec.yaml is not valid YAML: {e}"));
        }
    }
    info.pub_get = Some(pub_get_state(path));
    info
}

fn pub_get_state(path: &Path) -> PubGet {
    let config = path.join(".dart_tool").join("package_config.json");
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    match (modified(&config), modified(&path.join("pubspec.yaml"))) {
        (None, _) => PubGet::Missing,
        (Some(fetched), Some(edited)) if edited > fetched => PubGet::Stale,
        _ => PubGet::Done,
    }
}
