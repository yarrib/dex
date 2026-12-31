//! espal CLI — single-binary Rust CLI for data project operations.

mod commands;
mod output;

use clap::Parser;

/// Extensible CLI for data project operations.
#[derive(Parser)]
#[command(name = "espal", version, about)]
enum Cli {
    /// Connect espal to Claude, Copilot, Cursor, Codex or Genie Code.
    Setup(commands::setup::SetupArgs),
    /// Scaffold a new project from a template.
    Init(commands::init::InitArgs),
    /// Scaffold and manage AI agent projects.
    Agent(commands::agent::AgentArgs),
    /// Generate a reproducible dev environment for coding agents.
    AgentEnv(commands::agent_env::AgentEnvArgs),
    /// Add a composable trait to an existing project.
    Add(commands::add::AddArgs),
    /// Re-apply template changes to an existing project.
    Update(commands::update::UpdateArgs),
    /// Manage and install AI agent skill packs.
    Skills(commands::skills::SkillsArgs),
    /// MCP server for AI tool integration.
    Mcp(commands::mcp::McpArgs),
    /// List and inspect available templates.
    Templates(commands::templates::TemplatesArgs),
    /// Run a task defined in espal.toml.
    Run(commands::run::RunArgs),
    /// Build the project-memory knowledge graph in .context/wiki/.
    Context(commands::context::ContextArgs),
    /// Run a pass-through command defined in espal.toml.
    #[command(external_subcommand)]
    External(Vec<String>),
}

fn main() {
    let cli = Cli::parse();

    let result = match cli {
        Cli::Setup(args) => commands::setup::run(args),
        Cli::Init(args) => commands::init::run(args),
        Cli::Agent(args) => commands::agent::run(args),
        Cli::AgentEnv(args) => commands::agent_env::run(args),
        Cli::Add(args) => commands::add::run(args),
        Cli::Update(args) => commands::update::run(args),
        Cli::Skills(args) => commands::skills::run(args),
        Cli::Mcp(args) => commands::mcp::run(args),
        Cli::Templates(args) => commands::templates::run(args),
        Cli::Run(args) => commands::run::run(args),
        Cli::Context(args) => commands::context::run(args),
        Cli::External(args) => commands::passthrough::run(args),
    };

    if let Err(e) = result {
        output::print_error(&e.to_string());
        std::process::exit(1);
    }
}
