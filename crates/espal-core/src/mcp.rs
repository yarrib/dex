//! Wire the espal MCP server into AI coding assistants' config files.
//!
//! All logic here is pure business logic: given a client and the relevant base
//! directories, compute the config file path and merge a `espal` server entry into
//! the existing config **without disturbing other servers**. No terminal output —
//! the CLI layer renders the results.
//!
//! Every client launches the same command (`espal mcp serve`) over stdio; clients
//! differ only in (a) where the config file lives and (b) its surrounding shape:
//!
//! - `mcpServers` JSON — Claude Code, Claude Desktop, Cursor, Antigravity
//! - `servers` JSON (with `"type": "stdio"`) — VS Code / GitHub Copilot
//! - `context_servers` JSON — Zed
//! - `mcp_servers` TOML — OpenAI Codex CLI, Databricks Genie Code CLI

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::error::{EspalError, McpError};

/// The MCP server name written into each client config.
const SERVER_KEY: &str = "espal";

/// A supported MCP client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpClient {
    /// Claude Code — `.mcp.json` at the project root (`mcpServers`).
    ClaudeCode,
    /// Claude Desktop — OS-specific user config (`mcpServers`).
    ClaudeDesktop,
    /// Cursor — `~/.cursor/mcp.json` (`mcpServers`).
    Cursor,
    /// VS Code / GitHub Copilot — `.vscode/mcp.json` (`servers`, `type: stdio`).
    VsCode,
    /// OpenAI Codex CLI — `~/.codex/config.toml` (`[mcp_servers.espal]`).
    Codex,
    /// Databricks Genie Code CLI — `~/.genie/config.toml` (`[mcp_servers.espal]`).
    GenieCode,
    /// Zed — `~/.config/zed/settings.json` (`context_servers`).
    Zed,
    /// Google Antigravity — `~/.gemini/config/mcp_config.json` (`mcpServers`).
    Antigravity,
}

/// The shape of a client's config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    /// JSON with a top-level `mcpServers` object.
    McpServers,
    /// JSON with a top-level `servers` object; entries carry `"type": "stdio"`.
    Servers,
    /// JSON with a top-level `context_servers` object (Zed).
    ContextServers,
    /// TOML with `[mcp_servers.<name>]` tables (Codex, Genie Code).
    CodexToml,
}

impl McpClient {
    /// All supported clients.
    pub const ALL: [McpClient; 8] = [
        McpClient::ClaudeCode,
        McpClient::ClaudeDesktop,
        McpClient::Cursor,
        McpClient::VsCode,
        McpClient::Codex,
        McpClient::GenieCode,
        McpClient::Zed,
        McpClient::Antigravity,
    ];

    /// Parse a client from a string identifier (case-insensitive, with aliases).
    pub fn parse(s: &str) -> Result<Self, EspalError> {
        match s.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "claude-code" | "claudecode" | "claude" => Ok(McpClient::ClaudeCode),
            "claude-desktop" | "claudedesktop" | "desktop" => Ok(McpClient::ClaudeDesktop),
            "cursor" => Ok(McpClient::Cursor),
            "vscode" | "vs-code" | "copilot" | "github-copilot" => Ok(McpClient::VsCode),
            "codex" => Ok(McpClient::Codex),
            "genie-code" | "genie" => Ok(McpClient::GenieCode),
            "zed" => Ok(McpClient::Zed),
            "antigravity" => Ok(McpClient::Antigravity),
            other => Err(EspalError::Mcp(McpError::UnknownClient(other.to_string()))),
        }
    }

    /// The canonical string identifier used on the CLI.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            McpClient::ClaudeCode => "claude-code",
            McpClient::ClaudeDesktop => "claude-desktop",
            McpClient::Cursor => "cursor",
            McpClient::VsCode => "vscode",
            McpClient::Codex => "codex",
            McpClient::GenieCode => "genie-code",
            McpClient::Zed => "zed",
            McpClient::Antigravity => "antigravity",
        }
    }

    /// Human-readable name including where the config lives.
    #[must_use]
    pub fn display_name(&self) -> &'static str {
        match self {
            McpClient::ClaudeCode => "Claude Code (.mcp.json in project)",
            McpClient::ClaudeDesktop => "Claude Desktop (user config)",
            McpClient::Cursor => "Cursor (~/.cursor/mcp.json)",
            McpClient::VsCode => "VS Code / GitHub Copilot (.vscode/mcp.json in project)",
            McpClient::Codex => "OpenAI Codex CLI (~/.codex/config.toml)",
            McpClient::GenieCode => "Databricks Genie Code CLI (~/.genie/config.toml)",
            McpClient::Zed => "Zed (~/.config/zed/settings.json)",
            McpClient::Antigravity => "Google Antigravity (~/.gemini/config/mcp_config.json)",
        }
    }

    /// Whether the config lives in the project directory (vs. user-global).
    #[must_use]
    pub fn is_project_scoped(&self) -> bool {
        matches!(self, McpClient::ClaudeCode | McpClient::VsCode)
    }

    fn format(&self) -> Format {
        match self {
            McpClient::ClaudeCode | McpClient::ClaudeDesktop | McpClient::Antigravity => {
                Format::McpServers
            }
            McpClient::Cursor => Format::McpServers,
            McpClient::VsCode => Format::Servers,
            McpClient::Zed => Format::ContextServers,
            McpClient::Codex | McpClient::GenieCode => Format::CodexToml,
        }
    }
}

/// A planned change to a single client's config file.
#[derive(Debug)]
pub struct McpInstallPlan {
    pub client: McpClient,
    /// The config file that will be written.
    pub path: PathBuf,
    /// `true` if the file does not exist yet (will be created).
    pub created: bool,
    /// The full new file contents.
    pub content: String,
}

/// Compute the change needed to wire espal into `client`, without writing anything.
///
/// `project_dir` is used for project-scoped clients (Claude Code, VS Code).
/// `command` is the executable the client should launch (usually `"espal"`, or an
/// absolute path when `espal` is not on the client's `PATH`).
pub fn plan_mcp_client(
    client: McpClient,
    project_dir: &Path,
    command: &str,
) -> Result<McpInstallPlan, EspalError> {
    let home = dirs::home_dir();
    let path = resolve_config_path(client, project_dir, home.as_deref())?;

    let existing = if path.exists() {
        std::fs::read_to_string(&path).map_err(|source| EspalError::Io {
            path: path.clone(),
            source,
        })?
    } else {
        String::new()
    };

    let content = build_client_config(client, &existing, command, &path.display().to_string())?;

    Ok(McpInstallPlan {
        client,
        created: !path.exists(),
        path,
        content,
    })
}

/// Write a previously computed plan to disk, creating parent directories.
pub fn apply_mcp_plan(plan: &McpInstallPlan) -> Result<(), EspalError> {
    if let Some(parent) = plan.path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| EspalError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(&plan.path, &plan.content).map_err(|source| EspalError::Io {
        path: plan.path.clone(),
        source,
    })
}

// ---------------------------------------------------------------------------
// Path resolution (pure)
// ---------------------------------------------------------------------------

/// Resolve the config file path for `client`. `home` is required for
/// user-scoped clients; project-scoped clients use `project_dir`.
pub(crate) fn resolve_config_path(
    client: McpClient,
    project_dir: &Path,
    home: Option<&Path>,
) -> Result<PathBuf, EspalError> {
    let path = match client {
        McpClient::ClaudeCode => project_dir.join(".mcp.json"),
        McpClient::VsCode => project_dir.join(".vscode").join("mcp.json"),
        McpClient::Cursor => home_path(home, client)?.join(".cursor").join("mcp.json"),
        McpClient::Codex => home_path(home, client)?.join(".codex").join("config.toml"),
        McpClient::GenieCode => home_path(home, client)?.join(".genie").join("config.toml"),
        McpClient::Zed => home_path(home, client)?
            .join(".config")
            .join("zed")
            .join("settings.json"),
        McpClient::Antigravity => home_path(home, client)?
            .join(".gemini")
            .join("config")
            .join("mcp_config.json"),
        McpClient::ClaudeDesktop => claude_desktop_path(home_path(home, client)?),
    };
    Ok(path)
}

fn home_path(home: Option<&Path>, client: McpClient) -> Result<&Path, EspalError> {
    home.ok_or(EspalError::Mcp(McpError::HomeDirNotFound(client.as_str())))
}

/// Claude Desktop's config path is OS-specific.
fn claude_desktop_path(home: &Path) -> PathBuf {
    match std::env::consts::OS {
        "macos" => home
            .join("Library")
            .join("Application Support")
            .join("Claude")
            .join("claude_desktop_config.json"),
        "windows" => home
            .join("AppData")
            .join("Roaming")
            .join("Claude")
            .join("claude_desktop_config.json"),
        // Linux and others.
        _ => home
            .join(".config")
            .join("Claude")
            .join("claude_desktop_config.json"),
    }
}

// ---------------------------------------------------------------------------
// Config building / merging (pure)
// ---------------------------------------------------------------------------

/// Build the new file contents for `client` by merging a `espal` server entry into
/// `existing` (which may be empty). `path` is used only for error messages.
pub fn build_client_config(
    client: McpClient,
    existing: &str,
    command: &str,
    path: &str,
) -> Result<String, EspalError> {
    match client.format() {
        Format::McpServers => merge_json(existing, "mcpServers", json_entry(command), path),
        Format::Servers => merge_json(existing, "servers", servers_entry(command), path),
        Format::ContextServers => {
            merge_json(existing, "context_servers", context_entry(command), path)
        }
        Format::CodexToml => merge_codex_toml(existing, command, path),
    }
}

fn json_entry(command: &str) -> Value {
    json!({ "command": command, "args": ["mcp", "serve"] })
}

fn servers_entry(command: &str) -> Value {
    json!({ "type": "stdio", "command": command, "args": ["mcp", "serve"] })
}

fn context_entry(command: &str) -> Value {
    json!({ "source": "custom", "command": command, "args": ["mcp", "serve"], "env": {} })
}

fn merge_json(
    existing: &str,
    top_key: &str,
    entry: Value,
    path: &str,
) -> Result<String, EspalError> {
    let mut root: Value = if existing.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(existing).map_err(|e| McpError::Parse {
            path: path.to_string(),
            message: e.to_string(),
        })?
    };

    let obj = root.as_object_mut().ok_or_else(|| McpError::NotAnObject {
        path: path.to_string(),
        key: "<root>".to_string(),
    })?;

    let servers = obj.entry(top_key).or_insert_with(|| json!({}));
    let servers_obj = servers
        .as_object_mut()
        .ok_or_else(|| McpError::NotAnObject {
            path: path.to_string(),
            key: top_key.to_string(),
        })?;
    servers_obj.insert(SERVER_KEY.to_string(), entry);

    let mut out = serde_json::to_string_pretty(&root).map_err(|e| McpError::Serialize {
        path: path.to_string(),
        message: e.to_string(),
    })?;
    out.push('\n');
    Ok(out)
}

/// Edits the file in place, so the user's comments and layout survive.
fn merge_codex_toml(existing: &str, command: &str, path: &str) -> Result<String, EspalError> {
    let mut doc = parse_codex_toml(existing, path)?;

    let servers = doc
        .entry("mcp_servers")
        .or_insert_with(|| {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            toml_edit::Item::Table(table)
        })
        .as_table_like_mut()
        .ok_or_else(|| McpError::NotAnObject {
            path: path.to_string(),
            key: "mcp_servers".to_string(),
        })?;

    let mut espal = toml_edit::Table::new();
    espal.insert("command", toml_edit::value(command));
    espal.insert(
        "args",
        toml_edit::value(toml_edit::Array::from_iter(["mcp", "serve"])),
    );
    servers.insert(SERVER_KEY, toml_edit::Item::Table(espal));
    Ok(doc.to_string())
}

fn parse_codex_toml(existing: &str, path: &str) -> Result<toml_edit::DocumentMut, McpError> {
    existing
        .parse()
        .map_err(|e: toml_edit::TomlError| McpError::Parse {
            path: path.to_string(),
            message: e.to_string(),
        })
}

/// Whether `existing` already has a espal server entry for `client`.
pub(crate) fn has_espal_server(
    client: McpClient,
    existing: &str,
    path: &str,
) -> Result<bool, EspalError> {
    if existing.trim().is_empty() {
        return Ok(false);
    }
    let key = match client.format() {
        Format::McpServers => "mcpServers",
        Format::Servers => "servers",
        Format::ContextServers => "context_servers",
        Format::CodexToml => {
            let doc = parse_codex_toml(existing, path)?;
            return Ok(doc
                .get("mcp_servers")
                .and_then(|servers| servers.get(SERVER_KEY))
                .is_some());
        }
    };
    let root: Value = serde_json::from_str(existing).map_err(|e| McpError::Parse {
        path: path.to_string(),
        message: e.to_string(),
    })?;
    Ok(root.get(key).and_then(|s| s.get(SERVER_KEY)).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_aliases() {
        assert_eq!(McpClient::parse("vscode").unwrap(), McpClient::VsCode);
        assert_eq!(McpClient::parse("copilot").unwrap(), McpClient::VsCode);
        assert_eq!(
            McpClient::parse("Claude_Code").unwrap(),
            McpClient::ClaudeCode
        );
        assert!(McpClient::parse("nope").is_err());
    }

    #[test]
    fn project_scoped_paths_use_project_dir() {
        let proj = Path::new("/tmp/proj");
        let cc = resolve_config_path(McpClient::ClaudeCode, proj, None).unwrap();
        assert_eq!(cc, Path::new("/tmp/proj/.mcp.json"));
        let vs = resolve_config_path(McpClient::VsCode, proj, None).unwrap();
        assert_eq!(vs, Path::new("/tmp/proj/.vscode/mcp.json"));
    }

    #[test]
    fn user_scoped_paths_need_home() {
        let proj = Path::new("/tmp/proj");
        assert!(resolve_config_path(McpClient::Cursor, proj, None).is_err());

        let home = Path::new("/home/u");
        let cursor = resolve_config_path(McpClient::Cursor, proj, Some(home)).unwrap();
        assert_eq!(cursor, Path::new("/home/u/.cursor/mcp.json"));
        let codex = resolve_config_path(McpClient::Codex, proj, Some(home)).unwrap();
        assert_eq!(codex, Path::new("/home/u/.codex/config.toml"));
        let zed = resolve_config_path(McpClient::Zed, proj, Some(home)).unwrap();
        assert_eq!(zed, Path::new("/home/u/.config/zed/settings.json"));
        let ag = resolve_config_path(McpClient::Antigravity, proj, Some(home)).unwrap();
        assert_eq!(ag, Path::new("/home/u/.gemini/config/mcp_config.json"));
    }

    #[test]
    fn merge_into_empty_mcpservers() {
        let out =
            build_client_config(McpClient::ClaudeCode, "", "espal", "/tmp/.mcp.json").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["mcpServers"]["espal"]["command"], "espal");
        assert_eq!(v["mcpServers"]["espal"]["args"][0], "mcp");
        assert_eq!(v["mcpServers"]["espal"]["args"][1], "serve");
    }

    #[test]
    fn merge_preserves_existing_servers() {
        let existing = r#"{
  "mcpServers": {
    "other": { "command": "foo", "args": ["bar"] }
  }
}"#;
        let out =
            build_client_config(McpClient::Cursor, existing, "espal", "/tmp/mcp.json").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        // Existing server untouched.
        assert_eq!(v["mcpServers"]["other"]["command"], "foo");
        // espal added.
        assert_eq!(v["mcpServers"]["espal"]["command"], "espal");
    }

    #[test]
    fn vscode_uses_servers_key_and_stdio_type() {
        let out =
            build_client_config(McpClient::VsCode, "", "espal", "/tmp/.vscode/mcp.json").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["servers"]["espal"]["type"], "stdio");
        assert_eq!(v["servers"]["espal"]["command"], "espal");
        assert!(v.get("mcpServers").is_none());
    }

    #[test]
    fn zed_uses_context_servers_with_custom_source() {
        let out = build_client_config(McpClient::Zed, "", "espal", "/tmp/settings.json").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["context_servers"]["espal"]["source"], "custom");
        assert_eq!(v["context_servers"]["espal"]["command"], "espal");
        assert!(v["context_servers"]["espal"]["env"].is_object());
    }

    #[test]
    fn codex_merges_toml_and_preserves_other_tables() {
        let existing =
            "[model]\nname = \"gpt-5\"\n\n[mcp_servers.other]\ncommand = \"foo\"\nargs = [\"x\"]\n";
        let out = build_client_config(
            McpClient::Codex,
            existing,
            "/abs/espal",
            "/home/u/.codex/config.toml",
        )
        .unwrap();
        let v: toml::Value = out.parse().unwrap();
        assert_eq!(v["model"]["name"].as_str(), Some("gpt-5"));
        assert_eq!(v["mcp_servers"]["other"]["command"].as_str(), Some("foo"));
        assert_eq!(
            v["mcp_servers"]["espal"]["command"].as_str(),
            Some("/abs/espal")
        );
        assert_eq!(
            v["mcp_servers"]["espal"]["args"].as_array().unwrap().len(),
            2
        );
    }

    #[test]
    fn merge_rejects_non_object_root() {
        let err = build_client_config(McpClient::Cursor, "[1,2,3]", "espal", "/tmp/x.json");
        assert!(err.is_err());
    }

    #[test]
    fn custom_command_path_is_used() {
        let out = build_client_config(
            McpClient::ClaudeDesktop,
            "",
            "/Users/me/.local/bin/espal",
            "/tmp/cfg.json",
        )
        .unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            v["mcpServers"]["espal"]["command"],
            "/Users/me/.local/bin/espal"
        );
    }

    #[test]
    fn codex_keeps_comments_and_other_settings() {
        let existing =
            "# my notes\nmodel = \"x\" # fast\n\n[mcp_servers.other]\ncommand = \"foo\"\n";
        let out = build_client_config(McpClient::Codex, existing, "espal", "c.toml").unwrap();
        assert!(out.starts_with(existing), "{out}");
        assert!(
            out.contains("[mcp_servers.espal]\ncommand = \"espal\""),
            "{out}"
        );
    }
}
