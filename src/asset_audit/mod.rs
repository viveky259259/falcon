//! Asset Optimizer — Analyzes Flutter project assets for optimization opportunities.
//!
//! This module provides comprehensive asset auditing for Flutter projects, detecting:
//! - Oversized images exceeding configurable thresholds
//! - Unused assets declared in pubspec.yaml but never referenced in code
//! - Missing WebP alternatives for large image files
//! - Duplicate assets identified by content hash
//! - Unoptimized SVGs with embedded fonts or unnecessary metadata
//!
//! # Example
//!
//! ```ignore
//! let report = audit_assets(Path::new("."))?;
//! print_asset_report(&report);
//! write_asset_html_report(&report, Path::new("asset_audit.html"))?;
//! ```

use anyhow::Result;
use colored::Colorize;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

mod audit;
mod html;
mod print;
mod scan;
mod types;

pub use audit::*;
pub use html::*;
pub use print::*;
use scan::*;
pub use types::*;

#[cfg(test)]
mod tests;
