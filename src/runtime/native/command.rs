//! Running the platform tools (`adb`, `xcrun simctl`) with a deadline, and
//! finding them.
//!
//! Everything that talks to a device goes through [`Runner`], so tests can
//! replay canned output instead of needing an emulator or a simulator.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What a finished command printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CmdOutput {
    /// Exit code, `None` when the process was killed by a signal.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl CmdOutput {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// stderr, else stdout, trimmed: the most useful text for an error.
    pub fn message(&self) -> String {
        let err = self.stderr.trim();
        if err.is_empty() {
            self.stdout_text().trim().to_string()
        } else {
            err.to_string()
        }
    }
}

/// Runs one external program and waits for it, up to `timeout`.
pub trait Runner: Sync {
    /// `Err` when the program could not be started or did not finish in time.
    fn run(&self, program: &Path, args: &[&str], timeout: Duration) -> Result<CmdOutput, String>;
}

/// The real thing: spawns the process and kills it at the deadline.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &Path, args: &[&str], timeout: Duration) -> Result<CmdOutput, String> {
        run_with_timeout(program, args, timeout)
    }
}

fn describe(program: &Path, args: &[&str]) -> String {
    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.display().to_string());
    std::iter::once(name)
        .chain(args.iter().map(|a| a.to_string()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn run_with_timeout(program: &Path, args: &[&str], timeout: Duration) -> Result<CmdOutput, String> {
    let shown = describe(program, args);
    let mut child = Command::new(crate::program::resolve(program))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("`{}` was not found", program.display())
            } else {
                format!("Could not run `{shown}`: {e}")
            }
        })?;
    let mut stdout = child.stdout.take().ok_or("no stdout pipe")?;
    let mut stderr = child.stderr.take().ok_or("no stderr pipe")?;
    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
        buf
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "`{shown}` did not finish within {}s",
                    timeout.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(format!("Waiting for `{shown}` failed: {e}")),
        }
    };
    let stdout = out_reader.join().unwrap_or_default();
    let stderr = err_reader.join().unwrap_or_default();
    Ok(CmdOutput {
        code: status.code(),
        stdout,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

/// Where the platform tools live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub adb: PathBuf,
    pub xcrun: PathBuf,
}

impl Tools {
    /// Look the tools up in this machine's environment.
    pub fn detect() -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        Tools {
            adb: find_adb(
                |k| std::env::var_os(k),
                home.as_deref(),
                cfg!(windows),
                |p| p.is_file(),
            ),
            xcrun: PathBuf::from("xcrun"),
        }
    }
}

/// `adb` from `ANDROID_HOME`, `ANDROID_SDK_ROOT`, the default SDK location
/// (`~/Library/Android/sdk` on macOS, `%LOCALAPPDATA%\Android\Sdk` on
/// Windows, `~/Android/Sdk` on Linux), else plain `adb` from `PATH`.
pub fn find_adb(
    env: impl Fn(&str) -> Option<OsString>,
    home: Option<&Path>,
    windows: bool,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let exe = if windows { "adb.exe" } else { "adb" };
    let mut roots: Vec<PathBuf> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(|k| env(k))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .collect();
    if windows {
        if let Some(local) = env("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            roots.push(PathBuf::from(local).join("Android").join("Sdk"));
        }
    } else if let Some(home) = home {
        roots.push(home.join("Library").join("Android").join("sdk"));
        roots.push(home.join("Android").join("Sdk"));
    }
    roots
        .into_iter()
        .map(|root| root.join("platform-tools").join(exe))
        .find(|p| exists(p))
        .unwrap_or_else(|| PathBuf::from(exe))
}

#[cfg(test)]
pub mod fake {
    //! A [`Runner`] that answers from a script, for tests.
    use super::*;
    use std::sync::Mutex;

    /// Answers each command whose joined `program args` contains `pattern`.
    pub struct FakeRunner {
        pub answers: Vec<(String, Result<CmdOutput, String>)>,
        pub calls: Mutex<Vec<String>>,
    }

    impl Default for FakeRunner {
        fn default() -> Self {
            Self::new()
        }
    }

    impl FakeRunner {
        pub fn new() -> Self {
            FakeRunner {
                answers: Vec::new(),
                calls: Mutex::new(Vec::new()),
            }
        }

        pub fn on(mut self, pattern: &str, code: i32, stdout: &[u8], stderr: &str) -> Self {
            self.answers.push((
                pattern.to_string(),
                Ok(CmdOutput {
                    code: Some(code),
                    stdout: stdout.to_vec(),
                    stderr: stderr.to_string(),
                }),
            ));
            self
        }

        pub fn fail(mut self, pattern: &str, error: &str) -> Self {
            self.answers
                .push((pattern.to_string(), Err(error.to_string())));
            self
        }

        pub fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for FakeRunner {
        fn run(&self, program: &Path, args: &[&str], _: Duration) -> Result<CmdOutput, String> {
            let line = format!("{} {}", program.display(), args.join(" "));
            self.calls.lock().unwrap().push(line.clone());
            self.answers
                .iter()
                .find(|(pattern, _)| line.contains(pattern.as_str()))
                .map(|(_, answer)| answer.clone())
                .unwrap_or_else(|| Err(format!("unexpected command: {line}")))
        }
    }

    pub fn tools() -> Tools {
        Tools {
            adb: PathBuf::from("adb"),
            xcrun: PathBuf::from("xcrun"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adb_comes_from_android_home_first() {
        let adb = find_adb(
            |k| (k == "ANDROID_HOME").then(|| OsString::from("/sdk")),
            Some(Path::new("/home/u")),
            false,
            |p| p == Path::new("/sdk/platform-tools/adb"),
        );
        assert_eq!(adb, PathBuf::from("/sdk/platform-tools/adb"));
    }

    #[test]
    fn adb_falls_back_to_the_default_sdk_then_path() {
        let mac = find_adb(
            |_| None,
            Some(Path::new("/Users/u")),
            false,
            |p| p == Path::new("/Users/u/Library/Android/sdk/platform-tools/adb"),
        );
        assert_eq!(
            mac,
            PathBuf::from("/Users/u/Library/Android/sdk/platform-tools/adb")
        );
        let none = find_adb(|_| None, Some(Path::new("/Users/u")), false, |_| false);
        assert_eq!(none, PathBuf::from("adb"));
    }

    #[test]
    fn adb_on_windows_is_adb_exe_under_local_app_data() {
        let adb = find_adb(
            |k| (k == "LOCALAPPDATA").then(|| OsString::from("C:/Users/u/AppData/Local")),
            None,
            true,
            |p| p.ends_with("Android/Sdk/platform-tools/adb.exe"),
        );
        assert_eq!(
            adb,
            PathBuf::from("C:/Users/u/AppData/Local/Android/Sdk/platform-tools/adb.exe")
        );
        assert_eq!(
            find_adb(|_| None, None, true, |_| false),
            PathBuf::from("adb.exe")
        );
    }

    #[test]
    #[cfg(unix)]
    fn real_runner_reports_output_missing_programs_and_timeouts() {
        let out = SystemRunner
            .run(
                Path::new("sh"),
                &["-c", "printf hi; echo oops >&2; exit 3"],
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(out.code, Some(3));
        assert_eq!(out.stdout_text(), "hi");
        assert_eq!(out.message(), "oops");

        let err = SystemRunner
            .run(
                Path::new("falcon-no-such-tool"),
                &[],
                Duration::from_secs(5),
            )
            .unwrap_err();
        assert!(err.contains("not found"), "{err}");

        let started = Instant::now();
        let err = SystemRunner
            .run(Path::new("sleep"), &["5"], Duration::from_millis(300))
            .unwrap_err();
        assert!(err.contains("did not finish"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
