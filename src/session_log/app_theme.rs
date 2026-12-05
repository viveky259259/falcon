//! The Flutter app's theme colour, read from its Dart source, so the session
//! page can use the colours of the app it is about.
//!
//! Recognises, in order of preference: `ColorScheme.fromSeed(seedColor: …)`,
//! `colorSchemeSeed: …`, `ColorScheme(…primary: …)` / `ColorScheme.light(…)`,
//! `primaryColor: …` and `primarySwatch: …`. Colours can be `Colors.<name>`
//! (optionally `.shadeN`, which uses the base colour), `Color(0x…)`,
//! `Color.fromARGB(…)`, `Color.fromRGBO(…)`, or a top-level constant that is
//! one of those.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppTheme {
    /// `#rrggbb`: the seed or primary colour.
    pub color: String,
    /// How the app sets it: `seedColor`, `colorSchemeSeed`, `primary`, `primaryColor`, `primarySwatch`.
    pub kind: String,
    /// The colour expression as written, e.g. `Colors.indigo`.
    pub expression: String,
    /// `lib/main.dart:12`, relative to the project.
    pub source: String,
    /// `dark` when the app's theme is explicitly dark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<String>,
}

const MAX_FILES: usize = 400;
const MAX_FILE_BYTES: u64 = 512 * 1024;

/// Find the app's theme colour under `<project>/lib`, `lib/main.dart` first.
pub fn detect(project: &Path) -> Option<AppTheme> {
    let lib = project.join("lib");
    let mut files: Vec<_> = walkdir::WalkDir::new(&lib)
        .max_depth(6)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| p.extension().is_some_and(|x| x == "dart"))
        .filter(|p| !p.to_string_lossy().ends_with(".g.dart"))
        .take(MAX_FILES)
        .collect();
    files.sort_by_key(|p| (p.file_name().is_none_or(|n| n != "main.dart"), p.clone()));
    let sources: Vec<(String, String)> = files
        .iter()
        .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() <= MAX_FILE_BYTES))
        .filter_map(|p| {
            let text = std::fs::read_to_string(p).ok()?;
            // `lib/main.dart` on every platform.
            let rel = p
                .strip_prefix(project)
                .unwrap_or(p)
                .display()
                .to_string()
                .replace('\\', "/");
            Some((rel, text))
        })
        .collect();
    find_in(&sources)
}

/// Search `(path, text)` pairs; split out for tests.
fn find_in(sources: &[(String, String)]) -> Option<AppTheme> {
    for (kind, pattern) in theme_patterns() {
        for (path, text) in sources {
            for caps in pattern.captures_iter(text) {
                let m = caps.get(1)?;
                let expression = m.as_str().trim().trim_end_matches(',').trim().to_string();
                let Some(color) = resolve(&expression, sources) else {
                    continue;
                };
                let line = text[..m.start()].matches('\n').count() + 1;
                return Some(AppTheme {
                    color,
                    kind: kind.to_string(),
                    expression,
                    source: format!("{path}:{line}"),
                    brightness: dark_theme(text).then(|| "dark".to_string()),
                });
            }
        }
    }
    None
}

fn theme_patterns() -> &'static [(&'static str, Regex)] {
    static P: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    const COLOR: &str = r"(Colors\.\w+(?:\.shade\d+)?|Color\s*\([^)]*\)|Color\.from(?:ARGB|RGBO)\s*\([^)]*\)|[A-Za-z_]\w*)";
    P.get_or_init(|| {
        [
            ("seedColor", r"seedColor\s*:\s*(?:const\s+)?"),
            ("colorSchemeSeed", r"colorSchemeSeed\s*:\s*(?:const\s+)?"),
            (
                "primary",
                r"ColorScheme(?:\.light|\.dark)?\s*\([^;]*?\bprimary\s*:\s*(?:const\s+)?",
            ),
            ("primaryColor", r"primaryColor\s*:\s*(?:const\s+)?"),
            ("primarySwatch", r"primarySwatch\s*:\s*(?:const\s+)?"),
        ]
        .into_iter()
        .map(|(k, prefix)| {
            (
                k,
                Regex::new(&format!("{prefix}{COLOR}")).expect("valid regex"),
            )
        })
        .collect()
    })
}

fn dark_theme(text: &str) -> bool {
    text.contains("themeMode: ThemeMode.dark")
        || Regex::new(
            r"(?:ThemeData|ColorScheme\.fromSeed)\s*\([^;]*brightness\s*:\s*Brightness\.dark",
        )
        .is_ok_and(|r| r.is_match(text))
}

/// A colour expression as `#rrggbb`; identifiers are looked up as constants.
fn resolve(expr: &str, sources: &[(String, String)]) -> Option<String> {
    if let Some(hex) = parse_color(expr) {
        return Some(hex);
    }
    if !expr.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let def = Regex::new(&format!(
        r"\b{}\s*=\s*(?:const\s+)?(Colors\.\w+(?:\.shade\d+)?|Color\s*\([^)]*\)|Color\.from(?:ARGB|RGBO)\s*\([^)]*\))",
        regex::escape(expr)
    ))
    .ok()?;
    sources.iter().find_map(|(_, text)| {
        def.captures(text)
            .and_then(|c| parse_color(c.get(1)?.as_str()))
    })
}

fn parse_color(expr: &str) -> Option<String> {
    let expr = expr.trim();
    if let Some(name) = expr.strip_prefix("Colors.") {
        let base = name.split('.').next()?;
        return material_color(base).map(|c| format!("#{c:06x}"));
    }
    let inner = |prefix: &str| {
        expr.strip_prefix(prefix)
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('('))
            .and_then(|r| r.strip_suffix(')'))
    };
    if let Some(args) = inner("Color.fromARGB") {
        let n: Vec<u32> = args
            .split(',')
            .filter_map(|a| a.trim().parse().ok())
            .collect();
        return (n.len() == 4 && n[1..].iter().all(|v| *v < 256))
            .then(|| format!("#{:02x}{:02x}{:02x}", n[1], n[2], n[3]));
    }
    if let Some(args) = inner("Color.fromRGBO") {
        let n: Vec<u32> = args
            .split(',')
            .take(3)
            .filter_map(|a| a.trim().parse().ok())
            .collect();
        return (n.len() == 3 && n.iter().all(|v| *v < 256))
            .then(|| format!("#{:02x}{:02x}{:02x}", n[0], n[1], n[2]));
    }
    let args = inner("Color")?.trim().trim_end_matches(',');
    let hex = args
        .strip_prefix("0x")
        .or_else(|| args.strip_prefix("0X"))?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(format!("#{:06x}", value & 0x00ff_ffff))
}

/// Flutter's `Colors.<name>` primary (500) values.
fn material_color(name: &str) -> Option<u32> {
    Some(match name {
        "red" => 0xF44336,
        "pink" => 0xE91E63,
        "purple" => 0x9C27B0,
        "deepPurple" => 0x673AB7,
        "indigo" => 0x3F51B5,
        "blue" => 0x2196F3,
        "lightBlue" => 0x03A9F4,
        "cyan" => 0x00BCD4,
        "teal" => 0x009688,
        "green" => 0x4CAF50,
        "lightGreen" => 0x8BC34A,
        "lime" => 0xCDDC39,
        "yellow" => 0xFFEB3B,
        "amber" => 0xFFC107,
        "orange" => 0xFF9800,
        "deepOrange" => 0xFF5722,
        "brown" => 0x795548,
        "grey" => 0x9E9E9E,
        "blueGrey" => 0x607D8B,
        "black" => 0x000000,
        "white" => 0xFFFFFF,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Option<AppTheme> {
        find_in(&[("lib/main.dart".into(), text.into())])
    }

    #[test]
    fn reads_color_scheme_seed() {
        let t = one("MaterialApp(\n  theme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true),\n)").unwrap();
        assert_eq!(t.color, "#3f51b5");
        assert_eq!(t.kind, "colorSchemeSeed");
        assert_eq!(t.expression, "Colors.indigo");
        assert_eq!(t.source, "lib/main.dart:2");
        assert_eq!(t.brightness, None);
    }

    #[test]
    fn prefers_from_seed_and_reads_hex_and_dark_mode() {
        let t = one(
            "ThemeData(primarySwatch: Colors.red, colorScheme: ColorScheme.fromSeed(seedColor: const Color(0xFF6750A4), brightness: Brightness.dark))",
        )
        .unwrap();
        assert_eq!(t.color, "#6750a4");
        assert_eq!(t.kind, "seedColor");
        assert_eq!(t.brightness.as_deref(), Some("dark"));
    }

    #[test]
    fn resolves_constants_and_other_forms() {
        let src = "const kBrand = Color.fromARGB(255, 16, 185, 129);\nfinal theme = ThemeData(colorSchemeSeed: kBrand);";
        assert_eq!(one(src).unwrap().color, "#10b981");
        assert_eq!(
            one("ColorScheme.light(primary: Color.fromRGBO(1, 2, 3, 1.0))")
                .unwrap()
                .color,
            "#010203"
        );
        assert_eq!(
            one("ThemeData(primarySwatch: Colors.teal.shade700)")
                .unwrap()
                .color,
            "#009688"
        );
        assert!(one("ThemeData(colorSchemeSeed: widget.seed)").is_none());
        assert!(one("void main() {}").is_none());
    }

    #[test]
    fn detect_reads_the_project_lib_folder() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("lib/src")).unwrap();
        std::fs::write(
            tmp.path().join("lib/src/theme.dart"),
            "final t = ThemeData(colorSchemeSeed: Colors.orange);",
        )
        .unwrap();
        std::fs::write(tmp.path().join("lib/main.dart"), "void main() {}").unwrap();
        let t = detect(tmp.path()).unwrap();
        assert_eq!(t.color, "#ff9800");
        assert_eq!(t.source, "lib/src/theme.dart:1");
    }
}
