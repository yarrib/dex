//! Connect coding agents to Databricks data through Genie.
//!
//! Databricks' Unity Gateway CLI (`ug`) writes each agent's connection and keeps it
//! signed in. This works out what to ask it for: the Genie Agents the project itself
//! deployed, or Genie One, which covers the whole workspace.

use serde_json::Value;

use crate::error::{EspalError, McpError};
use crate::setup::CodingAgent;

/// Genie One, which answers from everything the user can see in the workspace.
const GENIE_ONE: &str = "system.ai.genie_one_mcp";

/// A Genie Agent defined in the project's bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenieAgent {
    pub name: String,
    /// `None` until it has been deployed.
    pub id: Option<String>,
}

/// The Genie Agents in the output of `databricks bundle summary --output json`.
pub fn genie_agents(summary: &str) -> Result<Vec<GenieAgent>, EspalError> {
    let summary: Value = serde_json::from_str(summary)
        .map_err(|e| McpError::DataNotConnected(format!("can't read the bundle summary: {e}")))?;
    // Before they were renamed, Genie Agents were called Genie Spaces.
    let agents = ["genie_agents", "genie_spaces"]
        .iter()
        .filter_map(|kind| summary["resources"][kind].as_object())
        .flatten()
        .map(|(key, agent)| {
            let text = |field: &str| agent[field].as_str().filter(|s| !s.is_empty());
            GenieAgent {
                name: text("display_name")
                    .or_else(|| text("title"))
                    .unwrap_or(key)
                    .to_string(),
                id: text("id").map(ToString::to_string),
            }
        })
        .collect();
    Ok(agents)
}

/// The workspace address in the output of `databricks auth describe --output json`.
#[must_use]
pub fn workspace_host(auth: &str) -> Option<String> {
    let auth: Value = serde_json::from_str(auth).ok()?;
    let host = auth["details"]["host"].as_str()?;
    (!host.is_empty()).then(|| host.to_string())
}

/// Arguments for the `ug` command that connects `agents` to the Genie Agents with
/// these `ids`, or to Genie One if there are none. `None` when nothing needs doing.
#[must_use]
pub fn connect_args(
    agents: &[CodingAgent],
    ids: &[&str],
    workspace: Option<&str>,
) -> Option<Vec<String>> {
    // Genie Code can already ask about the whole workspace.
    let agents: Vec<&str> = agents
        .iter()
        .filter(|a| !ids.is_empty() || **a != CodingAgent::GenieCode)
        .map(|a| a.unity_gateway_name())
        .collect();
    if agents.is_empty() {
        return None;
    }
    let names = if ids.is_empty() {
        GENIE_ONE.to_string()
    } else {
        ids.iter()
            .map(|id| format!("genie-space:{id}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut args = vec![
        "mcp".to_string(),
        "add".to_string(),
        "--agents".to_string(),
        agents.join(","),
        "--names".to_string(),
        names,
    ];
    if let Some(workspace) = workspace {
        args.extend(["--workspace".to_string(), workspace.to_string()]);
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_deployed_and_undeployed_agents() {
        // Trimmed from Databricks CLI 1.34.0.
        let summary = r#"{"resources": {"genie_agents": {
            "sales_agent": {"display_name": "[dev a] dev-sales", "id": "01f0ab",
                "url": "https://x/genie/rooms/01f0ab"},
            "stock_agent": {"display_name": "dev-stock", "modified_status": "created"}
        }, "jobs": {"load": {"id": "7"}}}}"#;
        assert_eq!(
            genie_agents(summary).unwrap(),
            [
                GenieAgent {
                    name: "[dev a] dev-sales".into(),
                    id: Some("01f0ab".into())
                },
                GenieAgent {
                    name: "dev-stock".into(),
                    id: None
                },
            ]
        );
        assert!(genie_agents(r#"{"resources": {}}"#).unwrap().is_empty());
        assert!(genie_agents("Error: no").is_err());
    }

    #[test]
    fn reads_the_workspace_address() {
        let auth =
            r#"{"status": "success", "details": {"host": "https://adb-1.2.azuredatabricks.net"}}"#;
        assert_eq!(
            workspace_host(auth).as_deref(),
            Some("https://adb-1.2.azuredatabricks.net")
        );
        assert_eq!(workspace_host(r#"{"status": "error"}"#), None);
    }

    #[test]
    fn asks_for_the_projects_agent_or_genie_one() {
        let agents = [CodingAgent::Claude, CodingAgent::GenieCode];
        let args = |ids: &[&str], host| connect_args(&agents, ids, host).unwrap().join(" ");
        assert_eq!(
            args(&["01f0ab", "01f0cd"], Some("https://w")),
            "mcp add --agents claude,genie --names genie-space:01f0ab,genie-space:01f0cd --workspace https://w"
        );
        assert_eq!(
            args(&[], None),
            "mcp add --agents claude --names system.ai.genie_one_mcp"
        );
        assert_eq!(connect_args(&[CodingAgent::GenieCode], &[], None), None);
    }
}
