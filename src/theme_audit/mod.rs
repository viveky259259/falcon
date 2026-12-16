//! Theme Auditor — Analyzes Flutter projects for theme consistency issues.
//!
//! This module provides comprehensive theme auditing for Flutter projects, detecting:
//! - Hardcoded colors (Color(0x...), Colors.red, hex literals) instead of Theme.of(context).colorScheme.*
//! - Hardcoded font sizes (fontSize: 14 literals) instead of Theme.of(context).textTheme.*
//! - Hardcoded padding/margin (EdgeInsets.all(8.0)) with magic numbers instead of design tokens
//! - Inconsistent theme usage — Mix of Theme.of(context) and hardcoded values in same file
//! - Missing dark mode support — ThemeData defined but no darkTheme in MaterialApp
//! - Hardcoded text styles (TextStyle(...)) with inline properties instead of theme references
//! - Direct Material color usage (Colors.blue[700]) instead of semantic colors
//!
//! # Example
//!
//! ```text
//! let report = audit_theme(Path::new("."))?;
//! print_theme_report(&report);
//! write_theme_html_report(&report, Path::new("theme_audit.html"))?;
//! ```

use anyhow::Result;
use colored::Colorize;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

mod analyze;
mod html;
mod print;
mod types;

pub use analyze::*;
pub use html::*;
pub use print::*;
pub use types::*;

#[cfg(test)]
mod tests;
