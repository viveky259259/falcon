//! Agent skills that ship with Falcon.
//!
//! The source of truth is `plugin/skills/<name>/SKILL.md`, which is also the
//! Claude Code plugin in `plugin/`. The same files are compiled into the
//! binary so `falcon x agents skills install` can write them into any project,
//! for agents that read `.claude/skills` (Claude Code) or `.agents/skills`
//! (Codex and other agents that follow that convention).

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// One skill: its folder name and the full `SKILL.md`.
#[derive(Debug, Clone, Copy)]
pub struct Skill {
    pub name: &'static str,
    pub content: &'static str,
}

macro_rules! skill {
    ($name:literal) => {
        Skill {
            name: $name,
            content: include_str!(concat!("../../plugin/skills/", $name, "/SKILL.md")),
        }
    };
}

/// Every skill Falcon ships, in the order they are listed.
pub const SKILLS: &[Skill] = &[
    skill!("falcon-setup"),
    skill!("falcon-dev-loop"),
    skill!("falcon-review"),
    skill!("falcon-verify-app"),
    skill!("falcon-performance"),
];

impl Skill {
    /// The `description` from the frontmatter.
    pub fn description(&self) -> &'static str {
        frontmatter_field(self.content, "description").unwrap_or("")
    }
}

/// A frontmatter field's value (single-line `key: value` between `---` lines).
fn frontmatter_field<'a>(content: &'a str, key: &str) -> Option<&'a str> {
    let body = content.strip_prefix("---\n")?;
    let end = body.find("\n---")?;
    body[..end].lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"'))
    })
}

/// Which agents' skill folders to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    /// Claude Code: `.claude/skills/<name>/SKILL.md`.
    Claude,
    /// Codex and other agents that read `.agents/skills/<name>/SKILL.md`.
    Codex,
}

impl Agent {
    pub fn dir(self) -> &'static str {
        match self {
            Agent::Claude => ".claude/skills",
            Agent::Codex => ".agents/skills",
        }
    }

    /// Parse `claude`, `codex` or `all`.
    pub fn parse_list(s: &str) -> Option<Vec<Agent>> {
        match s {
            "claude" => Some(vec![Agent::Claude]),
            "codex" | "agents" => Some(vec![Agent::Codex]),
            "all" => Some(vec![Agent::Claude, Agent::Codex]),
            _ => None,
        }
    }
}

/// What [`install`] did with each file.
#[derive(Debug, Default)]
pub struct InstallReport {
    pub written: Vec<PathBuf>,
    /// Already identical to the shipped skill.
    pub unchanged: Vec<PathBuf>,
    /// Exists with different content and `force` was not set.
    pub skipped: Vec<PathBuf>,
}

/// Write every skill into `project` for each agent in `agents`. A file that
/// already matches is left alone; one that differs (an older Falcon's skill,
/// or the user's edit) is kept unless `force` is set.
pub fn install(project: &Path, agents: &[Agent], force: bool) -> Result<InstallReport> {
    if !project.is_dir() {
        anyhow::bail!(
            "{} is not an existing directory; pass the project root",
            project.display()
        );
    }
    let mut report = InstallReport::default();
    for agent in agents {
        for skill in SKILLS {
            let dir = project.join(agent.dir()).join(skill.name);
            let file = dir.join("SKILL.md");
            match std::fs::read(&file) {
                Ok(existing) if existing == skill.content.as_bytes() => {
                    report.unchanged.push(file);
                    continue;
                }
                Ok(_) if !force => {
                    report.skipped.push(file);
                    continue;
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(e).with_context(|| format!("reading {}", file.display()));
                }
            }
            std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
            std::fs::write(&file, skill.content)
                .with_context(|| format!("writing {}", file.display()))?;
            report.written.push(file);
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin_skills_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin/skills")
    }

    /// A new folder under plugin/skills must also be compiled in, or the
    /// plugin and `falcon x agents skills install` would ship different sets.
    #[test]
    fn every_plugin_skill_is_embedded() {
        let mut on_disk: Vec<String> = std::fs::read_dir(plugin_skills_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().join("SKILL.md").is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        on_disk.sort();
        let mut embedded: Vec<String> = SKILLS.iter().map(|s| s.name.to_string()).collect();
        embedded.sort();
        assert_eq!(on_disk, embedded);
    }

    /// The frontmatter must be valid YAML: a loader that can't parse it
    /// registers the skill with no description, and it is never chosen. An
    /// unquoted description with `: ` in it is the usual way to break it.
    #[test]
    fn frontmatter_is_valid_yaml() {
        for skill in SKILLS {
            let body = skill.content.strip_prefix("---\n").expect("frontmatter");
            let yaml = &body[..body.find("\n---").expect("frontmatter end")];
            let parsed: serde_yaml::Value = serde_yaml::from_str(yaml)
                .unwrap_or_else(|e| panic!("{}: frontmatter is not valid YAML: {e}", skill.name));
            assert_eq!(parsed["name"].as_str(), Some(skill.name));
            assert_eq!(
                parsed["description"].as_str(),
                Some(skill.description()),
                "{}",
                skill.name
            );
        }
    }

    #[test]
    fn skills_have_matching_names_and_usable_descriptions() {
        for skill in SKILLS {
            assert_eq!(
                frontmatter_field(skill.content, "name"),
                Some(skill.name),
                "{}: frontmatter name must match its folder",
                skill.name
            );
            let d = skill.description();
            assert!(d.len() > 60, "{}: description too thin", skill.name);
            assert!(
                d.len() < 1024,
                "{}: description too long for listings",
                skill.name
            );
            assert!(d.contains("Use "), "{}: say when to use it", skill.name);
        }
    }

    /// Skills name MCP tools; a renamed or removed tool must not leave a skill
    /// pointing at nothing.
    #[test]
    fn skills_only_mention_tools_that_exist() {
        let tools: Vec<String> = crate::mcp::tools::list_tools()
            .into_iter()
            .map(|t| t.name)
            .collect();
        let all: String = SKILLS.iter().map(|s| s.content).collect();
        for used in [
            "lint_file",
            "lint_diff",
            "review",
            "explain",
            "fix_safe",
            "score",
            "conventions",
            "generate_tests",
            "run_app",
            "stop_app",
            "reload",
            "screenshot",
            "widget_tree",
            "interact",
            "logs",
            "tree_diff",
            "app_metrics",
            "journey",
            "verify",
            "doctor",
        ] {
            assert!(
                tools.iter().any(|t| t == used),
                "skills rely on missing tool `{used}`"
            );
        }
        for tool in &tools {
            // A whole word: `review` inside `falcon-review` doesn't count.
            let word = regex::Regex::new(&format!(r"(^|[^\w-]){}([^\w-]|$)", regex::escape(tool)))
                .unwrap();
            assert!(word.is_match(&all), "no skill mentions the `{tool}` tool");
        }
    }

    /// Every `tool {param, param: "value"}` a skill writes must use parameters
    /// (and enum values) the tool really has, and every `"action": "x"` must
    /// be an interact action: a skill that teaches a call the server rejects
    /// is worse than none.
    #[test]
    fn skill_tool_calls_match_the_tool_schemas() {
        let tools = crate::mcp::tools::list_tools();
        let schema = |name: &str| {
            tools
                .iter()
                .find(|t| t.name == name)
                .map(|t| t.input_schema["properties"].clone())
        };
        let call = regex::Regex::new(r"([a-z_]+) \{([^}`]*)\}").unwrap();
        let action = regex::Regex::new(r#""action": "([a-z_]+)""#).unwrap();
        let mut problems = Vec::new();
        // The server instructions teach the same calls, so check them too.
        let instructions = Skill {
            name: "server-instructions",
            content: crate::mcp::instructions::SERVER_INSTRUCTIONS,
        };
        for skill in SKILLS.iter().chain(std::iter::once(&instructions)) {
            for caps in call.captures_iter(skill.content) {
                let Some(props) = schema(&caps[1]) else {
                    continue;
                };
                for part in caps[2].split(',') {
                    let part = part.trim();
                    if part.is_empty() || part.starts_with("...") {
                        continue;
                    }
                    let (key, value) = match part.split_once(':') {
                        Some((k, v)) => (k.trim().trim_matches('"'), Some(v.trim())),
                        None => (part.trim_matches('"'), None),
                    };
                    let Some(prop) = props.get(key) else {
                        problems.push(format!(
                            "{}: `{}` has no parameter `{key}`",
                            skill.name, &caps[1]
                        ));
                        continue;
                    };
                    let (Some(value), Some(allowed)) = (value, prop["enum"].as_array()) else {
                        continue;
                    };
                    for v in value.split('|').map(|v| v.trim().trim_matches('"')) {
                        if !allowed.iter().any(|a| a == v) {
                            problems.push(format!(
                                "{}: `{}` `{key}` has no value `{v}`",
                                skill.name, &caps[1]
                            ));
                        }
                    }
                }
            }
            for caps in action.captures_iter(skill.content) {
                if !crate::mcp::interact_tool::ACTIONS.contains(&&caps[1]) {
                    problems.push(format!(
                        "{}: interact has no action `{}`",
                        skill.name, &caps[1]
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn install_writes_each_agent_and_respects_edits() {
        let dir = tempfile::tempdir().unwrap();
        let report = install(dir.path(), &[Agent::Claude, Agent::Codex], false).unwrap();
        assert_eq!(report.written.len(), SKILLS.len() * 2);
        let file = dir.path().join(".claude/skills/falcon-review/SKILL.md");
        assert!(file.is_file());
        assert!(dir
            .path()
            .join(".agents/skills/falcon-setup/SKILL.md")
            .is_file());

        let again = install(dir.path(), &[Agent::Claude], false).unwrap();
        assert!(again.written.is_empty());
        assert_eq!(again.unchanged.len(), SKILLS.len());

        std::fs::write(&file, "my notes").unwrap();
        let kept = install(dir.path(), &[Agent::Claude], false).unwrap();
        assert_eq!(kept.skipped, vec![file.clone()]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "my notes");
        let forced = install(dir.path(), &[Agent::Claude], true).unwrap();
        assert_eq!(forced.written, vec![file.clone()]);

        // Bytes that aren't UTF-8 are still someone's file: keep them.
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        let binary = install(dir.path(), &[Agent::Claude], false).unwrap();
        assert_eq!(binary.skipped, vec![file.clone()]);
        assert_eq!(std::fs::read(&file).unwrap(), vec![0xff, 0xfe, 0x00]);
    }

    /// Installed plugins only update when plugin.json's version changes, so
    /// it moves with the crate.
    #[test]
    fn plugin_version_matches_the_crate() {
        let manifest = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin/.claude-plugin/plugin.json"),
        )
        .unwrap();
        let json: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(json["name"], "falcon");
    }

    #[test]
    fn install_refuses_a_missing_directory() {
        let err = install(Path::new("/definitely/not/here"), &[Agent::Claude], false);
        assert!(err
            .unwrap_err()
            .to_string()
            .contains("not an existing directory"));
    }

    #[test]
    fn agent_lists_parse() {
        assert_eq!(Agent::parse_list("all").unwrap().len(), 2);
        assert_eq!(Agent::parse_list("claude"), Some(vec![Agent::Claude]));
        assert!(Agent::parse_list("vim").is_none());
    }
}
