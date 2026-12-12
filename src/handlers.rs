//! Binary-local command handlers for the `falcon` CLI, grouped by concern.
//! `command_dispatch` routes each parsed command to one of these.

use super::*;

mod ai;
mod analyze;
mod audits;
mod checks;
mod common;
mod devtools;
mod ecosystem;
mod enterprise;
mod intelligence;
mod project;
mod project_info;
mod reports;
mod review;
mod tracking;

pub(crate) use ai::*;
pub(crate) use analyze::*;
pub(crate) use audits::*;
pub(crate) use checks::*;
pub(crate) use common::*;
pub(crate) use devtools::*;
pub(crate) use ecosystem::*;
pub(crate) use enterprise::*;
pub(crate) use intelligence::*;
pub(crate) use project::*;
pub(crate) use project_info::*;
pub(crate) use reports::*;
pub(crate) use review::*;
pub(crate) use tracking::*;
