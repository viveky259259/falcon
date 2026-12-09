use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

struct Session {
    child: Child,
    stdin: ChildStdin,
    messages: Receiver<Value>,
    capabilities: Value,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Session {
    fn new() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_falcon-lsp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, messages) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(value) = line.strip_prefix("Content-Length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                if reader.read_exact(&mut body).is_err() {
                    return;
                }
                if sender.send(serde_json::from_slice(&body).unwrap()).is_err() {
                    return;
                }
            }
        });
        let mut session = Self {
            child,
            stdin,
            messages,
            capabilities: Value::Null,
        };
        session.send(
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}),
        );
        let init = session.until(|message| message["id"] == 1);
        session.capabilities = init["result"]["capabilities"].clone();
        session.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
        session
    }
    fn send(&mut self, message: Value) {
        let body = serde_json::to_vec(&message).unwrap();
        write!(self.stdin, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
        self.stdin.write_all(&body).unwrap();
        self.stdin.flush().unwrap();
    }
    fn until(&self, predicate: impl Fn(&Value) -> bool) -> Value {
        loop {
            let message = self.messages.recv_timeout(Duration::from_secs(5)).unwrap();
            if predicate(&message) {
                return message;
            }
        }
    }
    /// Collect every message that arrives within `window`.
    fn collect_for(&self, window: Duration) -> Vec<Value> {
        let deadline = std::time::Instant::now() + window;
        let mut out = Vec::new();
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.messages.recv_timeout(left) {
                Ok(message) => out.push(message),
                Err(_) => break,
            }
        }
        out
    }
    fn change(&mut self, version: i32, text: &str) {
        self.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///review.dart","version":version},"contentChanges":[{"text":text}]}}));
    }
    fn open(&mut self, source: &str) -> Value {
        self.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///review.dart","languageId":"dart","version":1,"text":source}}}));
        self.until(|message| message["method"] == "textDocument/publishDiagnostics")
    }
}
#[test]
fn unicode_positions_and_fix_ranges_use_utf16() {
    let mut session = Session::new();
    let source =
        "void main() { final label = '😀'; dynamic value = 1; final xs = [1]; final x = xs[0]; }\n";
    let diagnostics = session.open(source);
    let dynamic = diagnostics["params"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|diag| diag["code"] == "avoid-dynamic")
        .unwrap();
    let expected = source[..source.find("dynamic").unwrap()]
        .encode_utf16()
        .count();
    assert_eq!(dynamic["range"]["start"]["character"], expected);
    session.send(json!({"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{"textDocument":{"uri":"file:///review.dart"},"range":{"start":{"line":0,"character":0},"end":{"line":1,"character":0}},"context":{"diagnostics":diagnostics["params"]["diagnostics"]}}}));
    let actions = session.until(|message| message["id"] == 2);
    let fix = actions["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["isPreferred"] == true)
        .unwrap();
    let edit = &fix["edit"]["changes"]["file:///review.dart"][0];
    let start = source.find("[0]").unwrap();
    assert_eq!(
        edit["range"]["start"]["character"],
        source[..start].encode_utf16().count()
    );
    assert_eq!(edit["newText"], ".first");
}
fn assert_fix_all_edits(command: &str) {
    let mut session = Session::new();
    session.open(
        "void main() { final xs = [1]; final a = xs[0]; final b = xs[0]; final label = '[0]'; }\n",
    );
    session.send(json!({"jsonrpc":"2.0","id":2,"method":"workspace/executeCommand","params":{"command":command}}));
    let edit_request =
        session.until(|message| message["method"] == "workspace/applyEdit" || message["id"] == 2);
    assert_eq!(
        edit_request["method"], "workspace/applyEdit",
        "Fix All returned without edits: {edit_request}"
    );
    let edits = edit_request["params"]["edit"]["changes"]["file:///review.dart"]
        .as_array()
        .unwrap();
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|edit| edit["newText"] == ".first"));
    session.send(json!({"jsonrpc":"2.0","id":edit_request["id"],"result":{"applied":true}}));
    let result = session.until(|message| message["id"] == 2);
    assert!(result.get("error").is_none());
}
#[test]
fn fix_all_requests_non_overlapping_edits_for_open_documents() {
    assert_fix_all_edits("falcon.server.fixAll");
}
#[test]
fn legacy_fix_all_command_id_still_works() {
    assert_fix_all_edits("falcon.fixAll");
}
/// vscode-languageclient registers an editor command for every id in
/// `executeCommandProvider.commands`; if one matches a command the VS Code
/// extension registers itself, client start-up fails with "command already
/// exists" and no diagnostics ever reach the editor.
#[test]
fn advertised_commands_do_not_clash_with_vscode_extension_commands() {
    let session = Session::new();
    let advertised: Vec<String> = session.capabilities["executeCommandProvider"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_string())
        .collect();
    assert!(!advertised.is_empty());

    let root = env!("CARGO_MANIFEST_DIR");
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{root}/editors/vscode/package.json")).unwrap(),
    )
    .unwrap();
    let mut extension_commands: Vec<String> = manifest["contributes"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["command"].as_str().unwrap().to_string())
        .collect();
    let mut src = String::new();
    for entry in std::fs::read_dir(format!("{root}/editors/vscode/src")).unwrap() {
        src.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    for chunk in src.split("registerCommand(").skip(1) {
        let quoted = chunk.trim_start();
        if let Some(rest) = quoted.strip_prefix('"') {
            extension_commands.push(rest[..rest.find('"').unwrap()].to_string());
        }
    }
    assert!(extension_commands
        .iter()
        .any(|c| c == "falcon.fixAllIssues"));

    // falcon-lsp 0.7.0 advertised the legacy ids, and the extension must
    // start against that server too.
    let legacy = ["falcon.fixAll".to_string(), "falcon.analyze".to_string()];
    for command in advertised.iter().chain(&legacy) {
        assert!(
            !extension_commands.contains(command),
            "server advertises `{command}`, which the VS Code extension also registers"
        );
    }
}

const PRINT_RULE: &str = "avoid-print-in-production";
const WITH_PRINT: &str = "void main() {\n  print('debug');\n}\n";

fn publishes(messages: &[Value]) -> Vec<&Value> {
    messages
        .iter()
        .filter(|m| m["method"] == "textDocument/publishDiagnostics")
        .collect()
}
fn has_rule(publish: &Value, rule: &str) -> bool {
    publish["params"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == rule)
}

#[test]
fn typing_burst_ends_with_diagnostics_for_the_latest_text() {
    let mut session = Session::new();
    let opened = session.open("void main() {}\n");
    assert!(!has_rule(&opened, PRINT_RULE));
    for version in 2..22 {
        session.change(
            version,
            &format!("void main() {{\n  // typing {version}\n}}\n"),
        );
    }
    session.change(22, WITH_PRINT);

    // The debounce adapts to analysis cost, so a cheap file may publish
    // more than once during a burst; what must hold is that the final
    // diagnostics describe the latest text, not a superseded one.
    let published = session.collect_for(Duration::from_millis(1500));
    let last = publishes(&published)
        .pop()
        .expect("the burst publishes diagnostics");
    assert!(
        has_rule(last, PRINT_RULE),
        "the last publish must reflect the latest text"
    );
}

#[test]
fn close_during_debounce_does_not_resurrect_diagnostics() {
    let mut session = Session::new();
    session.open(WITH_PRINT);
    session.change(2, WITH_PRINT);
    session.send(json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///review.dart"}}}));

    let published = session.collect_for(Duration::from_millis(1000));
    let last = publishes(&published)
        .pop()
        .expect("close publishes an empty set");
    assert!(
        last["params"]["diagnostics"].as_array().unwrap().is_empty(),
        "a pending analysis re-published diagnostics after close: {last}"
    );
}

#[test]
fn late_older_change_is_ignored() {
    let mut session = Session::new();
    session.open("void main() {}\n");
    session.change(3, WITH_PRINT);
    session.change(2, "void main() {}\n");

    let published = session.collect_for(Duration::from_millis(1000));
    let last = publishes(&published).pop().expect("version 3 is published");
    assert!(
        has_rule(last, PRINT_RULE),
        "older version 2 overwrote version 3"
    );
}
