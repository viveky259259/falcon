//! Falcon Marketplace. There is no hosted marketplace yet, so browsing always
//! returns nothing and the CLI points people at local plugins and presets.

use colored::Colorize;
use serde::{Deserialize, Serialize};
/// A marketplace listing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceListing {
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub category: ListingCategory,
    pub downloads: usize,
    pub rating: f64,
    pub rules_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ListingCategory {
    RulePack,
    ConventionConfig,
    Integration,
    Preset,
}

impl std::fmt::Display for ListingCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RulePack => write!(f, "Rule Pack"),
            Self::ConventionConfig => write!(f, "Convention Config"),
            Self::Integration => write!(f, "Integration"),
            Self::Preset => write!(f, "Preset"),
        }
    }
}

/// Browse the marketplace. No hosted marketplace exists yet, so this always
/// returns an empty list rather than invented listings.
pub fn browse_marketplace(_query: Option<&str>) -> Vec<MarketplaceListing> {
    Vec::new()
}

/// Print marketplace listings.
pub fn print_marketplace(listings: &[MarketplaceListing], query: Option<&str>) {
    println!();
    println!("  {} Marketplace", "falcon".bright_cyan().bold());
    if let Some(q) = query {
        println!("  Search: \"{}\"", q);
    }
    println!();

    if listings.is_empty() {
        println!("  There is no hosted Falcon marketplace yet.");
        println!(
            "  Install a local plugin with {} or apply a built-in preset from {}.",
            "falcon x plugin install <dir>".bright_white(),
            "falcon x preset list".bright_white()
        );
        println!();
        return;
    }

    for listing in listings {
        let cat_color = match listing.category {
            ListingCategory::RulePack => listing.category.to_string().bright_yellow(),
            ListingCategory::ConventionConfig => listing.category.to_string().bright_blue(),
            ListingCategory::Integration => listing.category.to_string().bright_green(),
            ListingCategory::Preset => listing.category.to_string().bright_magenta(),
        };

        println!(
            "  {} {} v{} [{}]",
            "▸".bright_cyan(),
            listing.name.bright_white().bold(),
            listing.version,
            cat_color
        );
        println!("    {}", listing.description.dimmed());
        println!(
            "    by {} · {} downloads · ★ {:.1}{}",
            listing.author,
            listing.downloads,
            listing.rating,
            if listing.rules_count > 0 {
                format!(" · {} rules", listing.rules_count)
            } else {
                String::new()
            }
        );
        println!();
    }
}
