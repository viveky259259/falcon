//! Fake backend responses for a running Flutter app, with no app code
//! changes.
//!
//! [`server`] is a small local HTTP server that answers requests matching a
//! [`rules::MockRule`] and passes everything else through to the real host.
//! [`app_hook`] points a debug app's `dart:io` `HttpClient` traffic at it by
//! evaluating Dart in the app isolate (see [`inject`] for how and the limits).
//!
//! Platforms: macOS/Linux/Windows desktop and the iOS simulator dial the
//! server on 127.0.0.1. Android uses `adb reverse` (emulator or device), or
//! the emulator alias 10.0.2.2 when adb fails on an `emulator-*` device; on
//! any other device a failed `adb reverse` is an error. A physical iPhone and
//! Flutter web are not supported.

pub mod app_hook;
pub mod cli;
pub mod inject;
pub mod response;
pub mod rules;
pub mod server;
pub mod upstream;
pub mod wire;

pub use rules::{load_rules_file, MockRule};
pub use server::{MockServer, Observed, ServerConfig};
