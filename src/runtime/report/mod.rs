//! Runtime report generation — data model, console output, and HTML dashboard.

pub mod console;
pub mod html;

use super::diagnostics::{
    analyze_cpu, analyze_memory, analyze_network_with, analyze_rendering, CpuSummary, MemoryTrend,
    NetworkSummary, RenderingSummary, RuntimeSnapshot,
};
use super::network_capture::NetworkCapture;
use super::RuntimeThresholds;

// ──────────────────────────────────────────────────────────────────────
// Report data model
// ──────────────────────────────────────────────────────────────────────

/// Severity for a runtime issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeSeverity {
    Info,
    Warning,
    Error,
}

/// A single runtime issue detected during the check.
#[derive(Debug, Clone)]
pub struct RuntimeIssue {
    pub severity: RuntimeSeverity,
    pub category: &'static str,
    pub title: String,
    pub detail: String,
    pub suggestion: String,
}

/// The full runtime analysis report.
#[derive(Debug, Clone)]
pub struct RuntimeReport {
    pub overall_score: u32,
    pub grade: &'static str,
    pub duration_secs: f64,
    pub snapshot_count: usize,
    pub memory: MemoryTrend,
    pub rendering: RenderingSummary,
    pub network: NetworkSummary,
    pub cpu: CpuSummary,
    pub issues: Vec<RuntimeIssue>,
    /// Per-dimension scores (0–100).
    pub scores: RuntimeScores,
}

#[derive(Debug, Clone)]
pub struct RuntimeScores {
    pub memory: u32,
    /// `None` when the app drew no frames, so there was nothing to measure.
    pub rendering: Option<u32>,
    /// `None` when the network was not measured.
    pub network: Option<u32>,
    pub cpu: u32,
    pub stability: u32,
}

impl RuntimeScores {
    /// Weighted average of the measured dimensions. Weights are memory 25,
    /// rendering 30, network 15, CPU 15, stability 15; an unmeasured
    /// rendering or network is left out and the other weights are scaled up
    /// to fill its share.
    pub fn overall(&self) -> u32 {
        let mut parts = vec![(self.memory, 25), (self.cpu, 15), (self.stability, 15)];
        if let Some(rendering) = self.rendering {
            parts.push((rendering, 30));
        }
        if let Some(network) = self.network {
            parts.push((network, 15));
        }
        let weight: u32 = parts.iter().map(|(_, w)| w).sum();
        let total: u32 = parts.iter().map(|(score, w)| score * w).sum();
        total / weight
    }
}

impl RuntimeReport {
    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == RuntimeSeverity::Error)
            .count()
    }
    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == RuntimeSeverity::Warning)
            .count()
    }
    pub fn info_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == RuntimeSeverity::Info)
            .count()
    }
}

// ──────────────────────────────────────────────────────────────────────
// Report builder
// ──────────────────────────────────────────────────────────────────────

/// Analyse collected snapshots and produce a scored `RuntimeReport`.
///
/// Nothing says whether network profiling was on, so the network is
/// reported as not measured; see [`build_report_with_network`].
pub fn build_report(
    snapshots: &[RuntimeSnapshot],
    thresholds: &RuntimeThresholds,
) -> RuntimeReport {
    build_report_with_network(snapshots, thresholds, &NetworkCapture::default())
}

/// Like [`build_report`], with what `network` says about whether HTTP
/// profiling was enabled and read.
pub fn build_report_with_network(
    snapshots: &[RuntimeSnapshot],
    thresholds: &RuntimeThresholds,
    network: &NetworkCapture,
) -> RuntimeReport {
    let memory = analyze_memory(snapshots);
    let rendering = analyze_rendering(snapshots);
    let network = analyze_network_with(snapshots, network);
    let cpu = analyze_cpu(snapshots);

    let mut issues = Vec::new();

    // ── Memory issues ────────────────────────────────────────────────
    let memory_score = score_memory(&memory, thresholds, &mut issues);

    // ── Rendering issues ─────────────────────────────────────────────
    let rendering_score = rendering_score(&rendering, thresholds, &mut issues);

    // ── Network issues ───────────────────────────────────────────────
    let network_score = network_score(&network, &mut issues);

    // ── CPU issues ───────────────────────────────────────────────────
    let cpu_score = score_cpu(&cpu, thresholds, &mut issues);

    // ── Stability (lack of crashes / isolate errors) ─────────────────
    let stability_score = score_stability(snapshots, &mut issues);

    let scores = RuntimeScores {
        memory: memory_score,
        rendering: rendering_score,
        network: network_score,
        cpu: cpu_score,
        stability: stability_score,
    };

    // Weighted overall score, without rendering or the network when they
    // weren't measured.
    let overall = scores.overall();

    let grade = match overall {
        90..=100 => "A",
        80..=89 => "B",
        70..=79 => "C",
        60..=69 => "D",
        _ => "F",
    };

    let duration_secs = snapshots.last().map(|s| s.elapsed_secs).unwrap_or(0.0);

    RuntimeReport {
        overall_score: overall,
        grade,
        duration_secs,
        snapshot_count: snapshots.len(),
        memory,
        rendering,
        network,
        cpu,
        issues,
        scores,
    }
}

mod scoring;
use scoring::*;

#[cfg(test)]
mod tests;
