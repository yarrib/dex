//! Connect espal to coding agents: the MCP server config plus the `espal` skill.
//!
//! [`plan_setup`] works out every file change and writes nothing, so a problem in one
//! file (such as invalid JSON) stops the run before anything is changed.
//!
//! Skills follow the open Agent Skills layout. Claude Code reads `.claude/skills/`;
//! the others read `.agents/skills/`. Both exist per project and in the home directory,
//! except that Genie Code has its own folder there.

use std::path::{Path, PathBuf};

use crate::compat::project_config_path;
use crate::error::{EspalError, McpError, SkillError};
use crate::mcp::{McpClient, build_client_config, has_espal_server};
use crate::skills::load_pack;

/// A coding agent `espal setup` can connect to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodingAgent {
    Claude,
    Copilot,
    Cursor,
    Codex,
    GenieCode,
}

/// Where the setup applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupScope {
    /// Files in the project, to commit and share with the team.
    Project,
    /// Files in the home directory, for every project.
    User,
}

/// What will happen to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupAction {
    Create,
    Update,
    Unchanged,
}

/// A planned file.
#[derive(Debug)]
pub struct SetupFile {
    pub path: PathBuf,
    pub content: String,
    pub action: SetupAction,
}

/// A command the user has to run, for settings a tool manages itself.
#[derive(Debug, PartialEq, Eq)]
pub struct ManualStep {
    pub agent: CodingAgent,
    pub command: String,
}

/// Everything `espal setup` would do.
#[derive(Debug)]
pub struct SetupPlan {
    pub files: Vec<SetupFile>,
    pub manual: Vec<ManualStep>,
    /// Arguments for the `databricks` command that installs Databricks' own skills,
    /// when they'd be useful here.
    pub databricks_skills: Option<Vec<String>>,
}

impl CodingAgent {
    /// All supported agents.
    pub const ALL: [CodingAgent; 5] = [
        CodingAgent::Claude,
        CodingAgent::Copilot,
        CodingAgent::Cursor,
        CodingAgent::Codex,
        CodingAgent::GenieCode,
    ];

    /// Human-readable name.
    #[must_use]
    pub fn display_name(&self) -> &'static str {
        match self {
            CodingAgent::Claude => "Claude Code",
            CodingAgent::Copilot => "GitHub Copilot (VS Code)",
            CodingAgent::Cursor => "Cursor",
            CodingAgent::Codex => "Codex",
            CodingAgent::GenieCode => "Genie Code",
        }
    }

    /// Whether this agent looks to be in use on this machine or in this project.
    #[must_use]
    pub fn is_detected(&self, project_dir: &Path, home: Option<&Path>) -> bool {
        let folder = match self {
            CodingAgent::Claude => ".claude",
            CodingAgent::Copilot => ".vscode",
            CodingAgent::Cursor => ".cursor",
            CodingAgent::Codex => ".codex",
            CodingAgent::GenieCode => ".genie",
        };
        project_dir.join(folder).is_dir() || home.is_some_and(|h| h.join(folder).is_dir())
    }

    fn mcp_client(self) -> McpClient {
        match self {
            CodingAgent::Claude => McpClient::ClaudeCode,
            CodingAgent::Copilot => McpClient::VsCode,
            CodingAgent::Cursor => McpClient::Cursor,
            CodingAgent::Codex => McpClient::Codex,
            CodingAgent::GenieCode => McpClient::GenieCode,
        }
    }

    fn mcp_config(self) -> &'static str {
        match self {
            CodingAgent::Claude => ".mcp.json",
            CodingAgent::Copilot => ".vscode/mcp.json",
            CodingAgent::Cursor => ".cursor/mcp.json",
            CodingAgent::Codex => ".codex/config.toml",
            CodingAgent::GenieCode => ".genie/config.toml",
        }
    }

    fn skills_dir(self, scope: SetupScope) -> &'static str {
        match self {
            CodingAgent::Claude => ".claude/skills",
            CodingAgent::GenieCode if scope == SetupScope::User => ".genie/skills",
            _ => ".agents/skills",
        }
    }

    /// This agent's name in `ug mcp add --agents`.
    pub(crate) fn unity_gateway_name(self) -> &'static str {
        match self {
            CodingAgent::Claude => "claude",
            CodingAgent::Copilot => "copilot",
            CodingAgent::Cursor => "cursor",
            CodingAgent::Codex => "codex",
            CodingAgent::GenieCode => "genie",
        }
    }

    /// This agent's name in `databricks aitools install --agents`. Genie Code comes
    /// with those skills.
    fn databricks_name(self) -> Option<&'static str> {
        match self {
            CodingAgent::Claude => Some("claude-code"),
            CodingAgent::Copilot => Some("copilot"),
            CodingAgent::Cursor => Some("cursor"),
            CodingAgent::Codex => Some("codex"),
            CodingAgent::GenieCode => None,
        }
    }

    /// Claude Code and VS Code manage their own user-level MCP settings, so those are
    /// changed with the tool's command rather than by editing its files.
    fn user_mcp_command(self, command: &str) -> Option<String> {
        match self {
            CodingAgent::Claude => Some(format!(
                "claude mcp add espal --scope user -- \"{command}\" mcp serve"
            )),
            CodingAgent::Copilot => {
                let server = serde_json::json!({
                    "name": "espal", "command": command, "args": ["mcp", "serve"]
                });
                Some(format!("code --add-mcp '{server}'"))
            }
            CodingAgent::Cursor | CodingAgent::Codex | CodingAgent::GenieCode => None,
        }
    }
}

/// Work out the changes needed to connect espal to `agents`, without writing anything.
///
/// `base` is the project directory, or the home directory for [`SetupScope::User`].
/// `command` is the executable the agent should start. With `None`, an existing espal
/// entry is left as it is and a new one uses `espal`.
pub fn plan_setup(
    agents: &[CodingAgent],
    scope: SetupScope,
    base: &Path,
    command: Option<&str>,
) -> Result<SetupPlan, EspalError> {
    let is_databricks = scope == SetupScope::Project && base.join("databricks.yml").is_file();
    let mut packs = vec!["espal"];
    if scope == SetupScope::Project && project_config_path(base).is_file() {
        packs.push("workflow");
        if is_databricks {
            packs.push("databricks");
        }
    }
    let skills = load_skills(&packs)?;

    let mut plan = SetupPlan {
        files: Vec::new(),
        manual: Vec::new(),
        databricks_skills: databricks_skills_args(agents).filter(|_| is_databricks),
    };
    for &agent in agents {
        let manual = match scope {
            SetupScope::User => agent.user_mcp_command(command.unwrap_or("espal")),
            SetupScope::Project => None,
        };
        if let Some(command) = manual {
            plan.manual.push(ManualStep { agent, command });
        } else {
            plan.files.push(plan_mcp_file(agent, base, command)?);
        }

        for (name, content) in &skills {
            let path = base
                .join(agent.skills_dir(scope))
                .join(name)
                .join("SKILL.md");
            if !plan.files.iter().any(|f| f.path == path) {
                let existing = read_if_exists(&path)?;
                plan.files.push(planned(path, existing, content.clone()));
            }
        }
    }
    Ok(plan)
}

/// The name and text of every skill in the built-in `packs`.
fn load_skills(packs: &[&str]) -> Result<Vec<(String, String)>, EspalError> {
    let mut skills = Vec::new();
    for name in packs {
        let mut pack = load_pack(name, None, &[])?;
        for skill in &pack.manifest.skills {
            let content = pack
                .files
                .remove(&skill.file)
                .ok_or_else(|| SkillError::PackNotFound((*name).to_string()))?;
            skills.push((skill.name.clone(), content));
        }
    }
    Ok(skills)
}

/// Databricks installs into the home directory, because its project-level install
/// doesn't support every agent.
fn databricks_skills_args(agents: &[CodingAgent]) -> Option<Vec<String>> {
    let names: Vec<&str> = agents.iter().filter_map(|a| a.databricks_name()).collect();
    if names.is_empty() {
        return None;
    }
    let args = ["aitools", "install", "--scope", "global", "--agents"]
        .into_iter()
        .map(String::from)
        .chain([names.join(",")])
        .collect();
    Some(args)
}

/// Write the planned files, skipping unchanged ones.
pub fn apply_setup(plan: &SetupPlan) -> Result<(), EspalError> {
    for file in &plan.files {
        if file.action == SetupAction::Unchanged {
            continue;
        }
        if let Some(parent) = file.path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| EspalError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        std::fs::write(&file.path, &file.content).map_err(|source| EspalError::Io {
            path: file.path.clone(),
            source,
        })?;
    }
    Ok(())
}

fn plan_mcp_file(
    agent: CodingAgent,
    base: &Path,
    command: Option<&str>,
) -> Result<SetupFile, EspalError> {
    let path = base.join(agent.mcp_config());
    let shown = path.display().to_string();
    let existing = read_if_exists(&path)?;
    let client = agent.mcp_client();
    let current = existing.as_deref().unwrap_or("");

    let content = if command.is_none() && has_espal_server(client, current, &shown)? {
        current.to_string()
    } else {
        build_client_config(client, current, command.unwrap_or("espal"), &shown)?
    };
    Ok(planned(path, existing, content))
}

fn planned(path: PathBuf, existing: Option<String>, content: String) -> SetupFile {
    let action = match existing {
        None => SetupAction::Create,
        Some(old) if old == content => SetupAction::Unchanged,
        Some(_) => SetupAction::Update,
    };
    SetupFile {
        path,
        content,
        action,
    }
}

fn read_if_exists(path: &Path) -> Result<Option<String>, EspalError> {
    match std::fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(EspalError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// The home directory, needed for [`SetupScope::User`].
pub fn setup_home_dir() -> Result<PathBuf, EspalError> {
    dirs::home_dir().ok_or(EspalError::Mcp(McpError::HomeDirNotFound("user-level")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(plan: &SetupPlan, base: &Path) -> Vec<String> {
        plan.files
            .iter()
            .map(|f| f.path.strip_prefix(base).unwrap().display().to_string())
            .collect()
    }

    #[test]
    fn project_setup_covers_every_agent_with_two_skill_copies() {
        let dir = tempfile::tempdir().unwrap();
        let plan = plan_setup(&CodingAgent::ALL, SetupScope::Project, dir.path(), None).unwrap();
        assert_eq!(
            paths(&plan, dir.path()),
            [
                ".mcp.json",
                ".claude/skills/espal/SKILL.md",
                ".vscode/mcp.json",
                ".agents/skills/espal/SKILL.md",
                ".cursor/mcp.json",
                ".codex/config.toml",
                ".genie/config.toml",
            ]
        );
        assert!(plan.manual.is_empty());
        assert!(
            std::fs::read_dir(dir.path()).unwrap().next().is_none(),
            "planning must not write"
        );
    }

    #[test]
    fn running_twice_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let plan = || plan_setup(&CodingAgent::ALL, SetupScope::Project, dir.path(), None);
        apply_setup(&plan().unwrap()).unwrap();
        assert!(
            plan()
                .unwrap()
                .files
                .iter()
                .all(|f| f.action == SetupAction::Unchanged)
        );
    }

    #[test]
    fn keeps_a_custom_command_unless_told_otherwise() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".mcp.json");
        let custom = r#"{"mcpServers":{"espal":{"command":"/opt/espal"}}}"#;
        std::fs::write(&config, custom).unwrap();
        let plan = |command| {
            plan_setup(
                &[CodingAgent::Claude],
                SetupScope::Project,
                dir.path(),
                command,
            )
            .unwrap()
        };
        assert_eq!(plan(None).files[0].action, SetupAction::Unchanged);
        let changed = plan(Some("/new/espal"));
        assert_eq!(changed.files[0].action, SetupAction::Update);
        assert!(changed.files[0].content.contains("/new/espal"));
    }

    #[test]
    fn user_setup_leaves_tool_managed_settings_to_the_tool() {
        let home = tempfile::tempdir().unwrap();
        let plan = plan_setup(&CodingAgent::ALL, SetupScope::User, home.path(), None).unwrap();
        assert_eq!(
            paths(&plan, home.path()),
            [
                ".claude/skills/espal/SKILL.md",
                ".agents/skills/espal/SKILL.md",
                ".cursor/mcp.json",
                ".codex/config.toml",
                ".genie/config.toml",
                ".genie/skills/espal/SKILL.md",
            ]
        );
        assert_eq!(plan.manual.len(), 2);
        assert!(plan.manual[0].command.starts_with("claude mcp add espal"));
        assert!(plan.manual[1].command.starts_with("code --add-mcp"));
    }

    #[test]
    fn invalid_config_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".mcp.json"), "{ nope").unwrap();
        let result = plan_setup(
            &[CodingAgent::Claude],
            SetupScope::Project,
            dir.path(),
            None,
        );
        assert!(result.is_err());
    }

    #[test]
    fn espalier_projects_also_get_the_workflow_skills() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("espal.toml"), "[project]\n").unwrap();
        let plan = |agents: &[CodingAgent]| {
            plan_setup(agents, SetupScope::Project, dir.path(), None).unwrap()
        };

        let python = plan(&[CodingAgent::Claude]);
        assert_eq!(
            paths(&python, dir.path()),
            [
                ".mcp.json",
                ".claude/skills/espal/SKILL.md",
                ".claude/skills/ship-change/SKILL.md",
                ".claude/skills/update-from-template/SKILL.md",
                ".claude/skills/explain-history/SKILL.md",
            ]
        );
        assert!(python.databricks_skills.is_none());

        std::fs::write(dir.path().join("databricks.yml"), "").unwrap();
        let bundle = plan(&[CodingAgent::Claude, CodingAgent::Copilot]);
        assert!(
            paths(&bundle, dir.path())
                .contains(&".agents/skills/first-deploy/SKILL.md".to_string())
        );
        assert_eq!(
            bundle.databricks_skills.unwrap().join(" "),
            "aitools install --scope global --agents claude-code,copilot"
        );
    }

    #[test]
    fn skills_have_valid_frontmatter() {
        for (name, skill) in load_skills(&["espal", "workflow", "databricks"]).unwrap() {
            assert!(
                skill.starts_with(&format!("---\nname: {name}\ndescription: ")),
                "{name}"
            );
            let description = skill
                .lines()
                .nth(2)
                .unwrap()
                .trim_start_matches("description: ");
            assert!(description.len() < 1024, "{name}: the standard's limit");
            assert!(
                !description.contains(": "),
                "{name}: not valid YAML unquoted"
            );
        }
    }
}
