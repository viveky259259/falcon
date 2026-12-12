//! Argument shapes the inspection tools accept, with their defaults.

use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    #[serde(default)]
    pub(super) attach: Option<String>,
    #[serde(default)]
    pub(super) path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReloadArgs {
    #[serde(default)]
    pub(super) attach: Option<String>,
    #[serde(default)]
    pub(super) path: Option<String>,
    #[serde(default)]
    pub(super) full_restart: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WidgetTreeArgs {
    #[serde(default)]
    pub(super) attach: Option<String>,
    #[serde(default)]
    pub(super) path: Option<String>,
    #[serde(default = "default_mode")]
    pub(super) mode: String,
    #[serde(default = "default_limit")]
    pub(super) limit: usize,
    #[serde(default)]
    pub(super) native: bool,
    #[serde(default)]
    pub(super) device: Option<String>,
}

pub(super) fn default_mode() -> String {
    "visible".to_string()
}

pub(super) fn default_limit() -> usize {
    150
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LogsArgs {
    #[serde(default)]
    pub(super) attach: Option<String>,
    #[serde(default)]
    pub(super) path: Option<String>,
    #[serde(default)]
    pub(super) since: u64,
    #[serde(default)]
    pub(super) errors_only: bool,
    #[serde(default = "default_log_limit")]
    pub(super) limit: usize,
    #[serde(default = "default_listen")]
    pub(super) listen_secs: u64,
}

pub(super) fn default_log_limit() -> usize {
    200
}

pub(super) fn default_listen() -> u64 {
    3
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimedArgs {
    #[serde(default)]
    pub(super) attach: Option<String>,
    #[serde(default)]
    pub(super) path: Option<String>,
    #[serde(default)]
    pub(super) kind: Option<String>,
    #[serde(default = "default_duration")]
    pub(super) duration_secs: u64,
    #[serde(default = "default_jank")]
    pub(super) jank_ms: f64,
    #[serde(default)]
    pub(super) gc: bool,
    #[serde(default)]
    pub(super) steps: Vec<Value>,
}

pub(super) fn default_duration() -> u64 {
    5
}

pub(super) fn default_jank() -> f64 {
    16.0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JourneyArgs {
    #[serde(default)]
    pub(super) attach: Option<String>,
    #[serde(default)]
    pub(super) path: Option<String>,
    #[serde(default)]
    pub(super) device: Option<String>,
    #[serde(default = "default_journey_duration")]
    pub(super) duration_secs: u64,
    #[serde(default = "default_interval")]
    pub(super) interval_secs: u64,
    #[serde(default)]
    pub(super) output_dir: Option<String>,
    #[serde(default = "default_max_images")]
    pub(super) max_images: usize,
    #[serde(default)]
    pub(super) steps: Vec<Value>,
}

pub(super) fn default_journey_duration() -> u64 {
    15
}

pub(super) fn default_interval() -> u64 {
    3
}

pub(super) fn default_max_images() -> usize {
    4
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct VerifyArgs {
    #[serde(default = "dot")]
    pub(super) path: String,
    pub(super) target: String,
    pub(super) device: String,
    #[serde(default = "default_verify_timeout")]
    pub(super) timeout_secs: u64,
    #[serde(default)]
    pub(super) output_dir: Option<String>,
    #[serde(default)]
    pub(super) physical_camera: bool,
}

pub(super) fn dot() -> String {
    ".".to_string()
}

pub(super) fn default_verify_timeout() -> u64 {
    180
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StopArgs {
    #[serde(default)]
    pub(super) path: Option<String>,
}
