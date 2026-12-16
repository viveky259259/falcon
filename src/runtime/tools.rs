// The submodules share these imports and constants through `use super::*`.
use super::connection::{launch_flutter_run, VmServiceClient};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use colored::Colorize;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

const DEFAULT_TOP_ALLOCATIONS_LIMIT: usize = 10;
const DEFAULT_TOP_PROCESS_BUCKETS_LIMIT: usize = 10;
const DEFAULT_TOP_REQUESTS_LIMIT: usize = 20;
const DEFAULT_TOP_SOCKETS_LIMIT: usize = 20;
const DEFAULT_TOP_TIMELINE_COUNTS_LIMIT: usize = 10;
const DEFAULT_TOP_TIMELINE_DURATIONS_LIMIT: usize = 10;
const DEFAULT_TOP_HOT_FUNCTIONS_LIMIT: usize = 10;
const DEFAULT_STACK_FRAME_LIMIT: usize = 20;
const DEFAULT_LOG_EVENT_LIMIT: usize = 200;
/// How long the `flutter screenshot` fallback may run, tool startup included.
const FLUTTER_SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(60);

mod collect;
mod print;
mod route_log;
mod screenshot;
mod summarize;
mod summarize_debug;
mod summarize_inspector;
mod trace;
mod tree_diff;
mod types;

pub use collect::*;
pub use print::*;
pub use route_log::*;
pub use screenshot::*;
pub(crate) use summarize::*;
use summarize_debug::*;
use summarize_inspector::*;
pub use trace::*;
pub use tree_diff::*;
pub use types::*;

#[cfg(test)]
mod tests;
