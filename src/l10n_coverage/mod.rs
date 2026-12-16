//! Localization Coverage Module — Analyzes Flutter project localization files
//! (ARB, plus slang and easy_localization JSON).
//!
//! This module provides comprehensive localization (l10n) auditing for Flutter projects,
//! detecting and reporting on:
//! - **Missing translations** — Keys present in the template ARB but missing in other locale ARBs
//! - **Extra/orphaned keys** — Keys in locale ARBs that don't exist in the template
//! - **Unused l10n keys** — Keys defined in ARB files but never referenced in Dart code
//! - **Placeholder mismatches** — Template has `{name}` placeholder but translation is missing it
//! - **Empty translations** — Keys with empty string values
//! - **Locale coverage score** — Per-locale and overall coverage percentages
//!
//! # Example
//!
//! ```ignore
//! let report = analyze_l10n_coverage(Path::new("."))?;
//! print_l10n_report(&report);
//! write_l10n_html_report(&report, Path::new("l10n_coverage.html"))?;
//! ```

use anyhow::Result;
use colored::Colorize;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

mod json_formats;

mod analyze;
mod arb;
mod html;
mod print;
mod types;

pub use analyze::*;
use arb::*;
pub use html::*;
pub use print::*;
pub use types::*;

#[cfg(test)]
mod tests;
