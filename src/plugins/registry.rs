use colored::Colorize;
use serde::{Deserialize, Serialize};

/// A registry entry for a published plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryEntry {
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub downloads: u64,
    pub rating: f32,
    pub tags: Vec<String>,
    pub url: String,
}

/// Search the plugin registry. No public registry exists yet, so this always
/// returns an empty list rather than invented entries.
pub fn search_registry(_query: &str) -> Vec<RegistryEntry> {
    Vec::new()
}

/// Print registry search results, or explain that no registry exists yet.
pub fn print_search_results(results: &[RegistryEntry], query: &str) {
    println!();
    if results.is_empty() {
        println!("  No plugins found matching '{}'.", query);
        println!(
            "  There is no public plugin registry yet; {} shows installed plugins.",
            "falcon x plugin list".bright_white()
        );
        println!();
        return;
    }

    println!(
        "  {} Plugin Registry — {} result(s) for '{}'",
        "falcon".bright_cyan().bold(),
        results.len(),
        query
    );
    println!();

    for entry in results {
        let stars = "★".repeat(entry.rating.round() as usize);
        println!(
            "  {} v{} — {} {} ({} downloads)",
            entry.name.bright_white().bold(),
            entry.version,
            stars.bright_yellow(),
            format!("{:.1}", entry.rating).dimmed(),
            entry.downloads
        );
        println!("    {}", entry.description.dimmed());
        println!("    tags: {}", entry.tags.join(", ").bright_blue());
        println!("    {}", entry.url.underline());
        println!();
    }
}
