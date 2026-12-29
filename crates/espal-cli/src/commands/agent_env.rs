//! `espal agent-env` — generate a reproducible dev environment for coding agents.
//!
//! Reads `espal.agent-env.toml` and generates a devcontainer, an auth bootstrap
//! script, a verify script, and a CI workflow stub via
//! `espal_core::agent_env::{plan_agent_env_init, apply_agent_env_plan}`.

use std::path::PathBuf;

use clap::{Args, Subcommand};
use console::style;

use espal_core::agent_env::{
    AgentEnvManifest, FileState, apply_agent_env_plan, plan_agent_env_init,
};
use espal_core::error::EspalError;

#[derive(Args)]
pub struct AgentEnvArgs {
    #[command(subcommand)]
    pub cmd: AgentEnvCommand,
}

#[derive(Subcommand)]
pub enum AgentEnvCommand {
    /// Generate .devcontainer/, auth bootstrap, verify, and CI files from espal.agent-env.toml.
    Init(InitArgs),
}

#[derive(Args)]
pub struct InitArgs {
    /// Project directory containing espal.agent-env.toml.
    #[arg(short, long, default_value = ".")]
    dir: String,

    /// Show what would be written without modifying any files.
    #[arg(long)]
    dry_run: bool,
}

pub fn run(args: AgentEnvArgs) -> Result<(), EspalError> {
    match args.cmd {
        AgentEnvCommand::Init(a) => run_init(a),
    }
}

fn run_init(args: InitArgs) -> Result<(), EspalError> {
    let project_dir = PathBuf::from(&args.dir)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(&args.dir));

    let manifest_path = espal_core::agent_env_manifest_path(&project_dir);
    let manifest = AgentEnvManifest::from_path(&manifest_path)?;
    manifest.validate()?;

    println!("\n{}\n", style("espal agent-env init").bold());

    let plan = plan_agent_env_init(&manifest, &project_dir)?;

    if args.dry_run {
        for file in &plan.files {
            let verb = match file.state {
                FileState::Created => "create",
                FileState::Updated => "update",
                FileState::Unchanged => "unchanged",
            };
            println!(
                "  {} would {} {}",
                style("•").cyan(),
                verb,
                style(file.path.display()).dim()
            );
        }
        println!(
            "\n{}",
            style("Dry run — no files were modified. Re-run without --dry-run to apply.").dim()
        );
    } else {
        apply_agent_env_plan(&plan)?;
        let mut created = 0usize;
        let mut updated = 0usize;
        for file in &plan.files {
            let verb = match file.state {
                FileState::Created => {
                    created += 1;
                    "created"
                }
                FileState::Updated => {
                    updated += 1;
                    "updated"
                }
                FileState::Unchanged => "unchanged",
            };
            println!(
                "  {} {} {}",
                style("✓").green(),
                verb,
                style(file.path.display()).dim()
            );
        }
        println!(
            "\n{} {} created, {} updated, {} unchanged.",
            style("Done!").green().bold(),
            created,
            updated,
            plan.files.len() - created - updated
        );
    }

    Ok(())
}
