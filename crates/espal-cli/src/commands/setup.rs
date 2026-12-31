//! `espal setup` — connect espal to coding agents.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::Command;

use clap::{Args, ValueEnum};
use console::style;
use dialoguer::{Confirm, MultiSelect};

use espal_core::genie::{connect_args, genie_agents, workspace_host};
use espal_core::setup::{
    CodingAgent, SetupAction, SetupScope, apply_setup, plan_setup, setup_home_dir,
};
use espal_core::{EspalError, McpError};

use crate::output;

#[derive(Clone, Copy, ValueEnum)]
enum AgentArg {
    Claude,
    #[value(alias = "vscode")]
    Copilot,
    Cursor,
    Codex,
    #[value(alias = "genie")]
    GenieCode,
}

impl From<AgentArg> for CodingAgent {
    fn from(agent: AgentArg) -> Self {
        match agent {
            AgentArg::Claude => CodingAgent::Claude,
            AgentArg::Copilot => CodingAgent::Copilot,
            AgentArg::Cursor => CodingAgent::Cursor,
            AgentArg::Codex => CodingAgent::Codex,
            AgentArg::GenieCode => CodingAgent::GenieCode,
        }
    }
}

#[derive(Args)]
pub struct SetupArgs {
    /// Coding agents to connect. Leave out to choose from a list.
    #[arg(value_enum)]
    agents: Vec<AgentArg>,

    /// Connect every supported agent.
    #[arg(long, conflicts_with = "agents")]
    all: bool,

    /// Set up your home directory, for every project, instead of this project.
    #[arg(long, conflicts_with = "dir")]
    user: bool,

    /// Project directory.
    #[arg(short, long, default_value = ".")]
    dir: PathBuf,

    /// Program the agent starts. Use a full path if it can't find `espal`.
    #[arg(long)]
    command: Option<String>,

    /// Also let the agents ask questions about your Databricks data, through Genie.
    /// Uses the project's own Genie Agent if it has one.
    #[arg(long)]
    data: bool,

    /// Bundle target whose Genie Agent to use.
    #[arg(short, long, requires = "data")]
    target: Option<String>,

    /// Show what would change without writing anything.
    #[arg(long)]
    dry_run: bool,
}

pub fn run(args: SetupArgs) -> Result<(), EspalError> {
    let (scope, base) = if args.user {
        (SetupScope::User, setup_home_dir()?)
    } else {
        let dir = args.dir.canonicalize().map_err(|source| EspalError::Io {
            path: args.dir.clone(),
            source,
        })?;
        (SetupScope::Project, dir)
    };

    let agents = choose_agents(&args, &base)?;
    if agents.is_empty() {
        output::print_dim("Nothing selected.");
        return Ok(());
    }

    let plan = plan_setup(&agents, scope, &base, args.command.as_deref())?;
    if !args.dry_run {
        apply_setup(&plan)?;
    }

    println!();
    for file in &plan.files {
        let verb = match (file.action, args.dry_run) {
            (SetupAction::Create, false) => "created",
            (SetupAction::Create, true) => "would create",
            (SetupAction::Update, false) => "updated",
            (SetupAction::Update, true) => "would update",
            (SetupAction::Unchanged, _) => "already set",
        };
        let path = file.path.strip_prefix(&base).unwrap_or(&file.path);
        let prefix = if args.user { "~/" } else { "" };
        println!("  {} {verb} {prefix}{}", style("✓").green(), path.display());
    }

    if !plan.manual.is_empty() {
        println!("\nTo finish, run:");
        for step in &plan.manual {
            println!(
                "\n  {}\n  {}",
                style(step.agent.display_name()).dim(),
                step.command
            );
        }
    }

    if let Some(command) = &plan.databricks_skills {
        offer_databricks_skills(command, args.dry_run);
    }

    let is_databricks = base.join("databricks.yml").is_file();
    let data = if args.data {
        let project = (scope == SetupScope::Project && is_databricks).then_some(base.as_path());
        connect_data(&agents, project, args.target.as_deref(), args.dry_run)
    } else {
        if scope == SetupScope::Project && is_databricks {
            println!(
                "\nTo let your agents ask questions about your data too, add {}.",
                style("--data").bold()
            );
        }
        Ok(())
    };

    println!();
    if args.dry_run {
        output::print_dim("Dry run — no files were changed.");
        return data;
    }
    if scope == SetupScope::Project {
        println!("Commit these files so your team gets the same setup.");
    }
    println!("Restart your coding agent, then ask it to start a new project with Espalier.");
    for agent in [CodingAgent::Codex, CodingAgent::GenieCode] {
        if agents.contains(&agent) && scope == SetupScope::Project {
            output::print_dim(&format!(
                "{} reads the project's config only once you trust the project.",
                agent.display_name()
            ));
        }
    }
    if args.command.is_none() {
        output::print_dim(
            "If an agent can't find espal, re-run with --command \"$(command -v espal)\".",
        );
    }
    data
}

/// Connect `agents` to the Genie Agents in the bundle at `project`, or to Genie One.
fn connect_data(
    agents: &[CodingAgent],
    project: Option<&Path>,
    target: Option<&str>,
    dry_run: bool,
) -> Result<(), EspalError> {
    let mut ids = Vec::new();
    let mut workspace = None;
    println!();
    if let Some(project) = project {
        let summary = databricks_json(project, &["bundle", "summary"], target)?;
        let found = genie_agents(&summary)?;
        for agent in &found {
            match &agent.id {
                Some(id) => {
                    println!("Connecting to this project's Genie Agent: {}", agent.name);
                    ids.push(id.clone());
                }
                None => output::print_warning(&format!(
                    "{} isn't deployed yet, so agents can't use it. Deploy it, then run this again.",
                    agent.name
                )),
            }
        }
        if ids.is_empty() && !found.is_empty() {
            return Err(McpError::DataNotConnected(
                "this project's Genie Agent has to be deployed first".into(),
            )
            .into());
        }
        // Without this, the connection could go to another workspace.
        let auth = databricks_json(project, &["auth", "describe"], target)?;
        workspace = workspace_host(&auth);
    }
    if ids.is_empty() {
        println!("Connecting to Genie One, which answers from all the data you can see.");
        if agents.contains(&CodingAgent::GenieCode) {
            output::print_dim("Genie Code can already do this.");
        }
    }

    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let Some(ug_args) = connect_args(agents, &ids, workspace.as_deref()) else {
        return Ok(());
    };
    let shown = format!("ug {}", ug_args.join(" "));
    if dry_run {
        println!("Would run:\n\n  {shown}");
        return Ok(());
    }
    println!("Running {}", style(&shown).dim());
    println!("If your browser opens, sign in to Databricks there.\n");
    match Command::new("ug").args(&ug_args).status() {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(McpError::DataNotConnected(format!(
            "ug didn't finish. Fix what it reported, then run: {shown}"
        ))
        .into()),
        Err(_) => Err(McpError::DataNotConnected(
            "this needs Databricks' ug tool. Install it with `uv tool install unity-gateway`, \
             then run this again"
                .into(),
        )
        .into()),
    }
}

/// Output of a `databricks` command, run in the project so it uses the bundle's workspace.
fn databricks_json(
    project: &Path,
    args: &[&str],
    target: Option<&str>,
) -> Result<String, EspalError> {
    let mut command = Command::new("databricks");
    command
        .current_dir(project)
        .args(args)
        .args(["--output", "json"]);
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    let shown = format!("databricks {}", args.join(" "));
    let failed = |reason: &str| {
        EspalError::from(McpError::DataNotConnected(format!(
            "`{shown}` failed: {reason}"
        )))
    };
    let out = command.output().map_err(|e| failed(&e.to_string()))?;
    if !out.status.success() {
        return Err(failed(String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Databricks publishes its own skills. They go in the home directory, so ask first,
/// and only show the command when nobody can answer.
fn offer_databricks_skills(args: &[String], dry_run: bool) {
    let shown = format!("databricks {}", args.join(" "));
    println!("\nDatabricks has its own skills for bundles, jobs, pipelines and more.");

    let can_run = !dry_run
        && std::io::stdin().is_terminal()
        && Command::new("databricks")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
    if !can_run {
        println!("To install them for all your projects, run:\n\n  {shown}");
        return;
    }
    let install = Confirm::new()
        .with_prompt("Install them for all your projects?")
        .default(true)
        .interact()
        .unwrap_or(false);
    if !install {
        println!("You can do it later with:\n\n  {shown}");
        return;
    }
    let ok = Command::new("databricks")
        .args(args)
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        output::print_warning(&format!(
            "that didn't finish. Update the Databricks CLI, then run: {shown}"
        ));
    }
}

fn choose_agents(args: &SetupArgs, base: &std::path::Path) -> Result<Vec<CodingAgent>, EspalError> {
    if args.all {
        return Ok(CodingAgent::ALL.to_vec());
    }
    if !args.agents.is_empty() {
        return Ok(args.agents.iter().map(|&a| a.into()).collect());
    }
    if !std::io::stdin().is_terminal() {
        return Err(EspalError::Mcp(McpError::NoAgentChosen));
    }

    let home = setup_home_dir().ok();
    let choices: Vec<(&str, bool)> = CodingAgent::ALL
        .iter()
        .map(|a| (a.display_name(), a.is_detected(base, home.as_deref())))
        .collect();
    let picked = MultiSelect::new()
        .with_prompt("Which coding agents do you use? (space to select, enter to confirm)")
        .items_checked(&choices)
        .interact()
        .map_err(|e| EspalError::Io {
            path: PathBuf::from("<stdin>"),
            source: std::io::Error::other(e.to_string()),
        })?;
    Ok(picked.into_iter().map(|i| CodingAgent::ALL[i]).collect())
}
