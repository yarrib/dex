//! `espal setup` — connect espal to coding agents.

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::Command;

use clap::{Args, ValueEnum};
use console::style;
use dialoguer::{Confirm, MultiSelect};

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
}

impl From<AgentArg> for CodingAgent {
    fn from(agent: AgentArg) -> Self {
        match agent {
            AgentArg::Claude => CodingAgent::Claude,
            AgentArg::Copilot => CodingAgent::Copilot,
            AgentArg::Cursor => CodingAgent::Cursor,
            AgentArg::Codex => CodingAgent::Codex,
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

    println!();
    if args.dry_run {
        output::print_dim("Dry run — no files were changed.");
        return Ok(());
    }
    if scope == SetupScope::Project {
        println!("Commit these files so your team gets the same setup.");
    }
    println!("Restart your coding agent, then ask it to start a new project with Espalier.");
    if agents.contains(&CodingAgent::Codex) && scope == SetupScope::Project {
        output::print_dim("Codex reads the project's config only once you trust the project.");
    }
    if args.command.is_none() {
        output::print_dim(
            "If an agent can't find espal, re-run with --command \"$(command -v espal)\".",
        );
    }
    Ok(())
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
