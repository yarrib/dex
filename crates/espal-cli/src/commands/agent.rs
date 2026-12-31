//! `espal agent` — scaffold and manage AI agent projects.
//!
//! Thin wrapper over `espal init` that restricts the template to the `agent-*`
//! family and prompts for the SDK choice up front.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use dialoguer::Select;

use espal_core::EspalError;
use espal_core::error::ConfigError;

use crate::commands::init::{self, InitArgs};

#[derive(Args)]
pub struct AgentArgs {
    #[command(subcommand)]
    pub command: AgentCommand,
}

#[derive(Subcommand)]
pub enum AgentCommand {
    /// Scaffold a new AI agent project.
    New(NewArgs),
}

#[derive(Args)]
pub struct NewArgs {
    /// SDK to use for the agent. If omitted, you'll be prompted.
    #[arg(long, value_enum)]
    sdk: Option<Sdk>,

    /// Runtime for the agent. `durable` scaffolds `agent-dbos`: every model and
    /// tool call is a checkpointed DBOS step (requires `--sdk anthropic|openai|pydantic-ai`).
    #[arg(long, value_enum, default_value_t = Runtime::Standard)]
    runtime: Runtime,

    /// Decision layer: typed triage decisions (with confidence) before the agent
    /// acts. jev = TypeSafe Jev, escalating unsure answers to the LLM; llm = a
    /// Jev-like stand-in on the agent's own model. If omitted, you'll be prompted.
    #[arg(long, value_enum)]
    decisions: Option<DecisionBackend>,

    /// Target directory.
    #[arg(short, long, default_value = ".")]
    dir: String,

    /// Use defaults for all variables (non-interactive).
    #[arg(long)]
    no_prompt: bool,

    /// TOML file of pre-filled variable values.
    #[arg(long)]
    standards: Option<PathBuf>,

    /// Named preset profile to load.
    #[arg(long)]
    preset: Option<String>,

    /// TOML presets file to use instead of the default location.
    #[arg(long)]
    presets_file: Option<PathBuf>,

    /// Load pre-filled variable values from a saved answers file.
    #[arg(long)]
    answers: Option<PathBuf>,

    /// Save answered variable values to a TOML file after scaffold.
    #[arg(long, short = 's', num_args = 0..=1, default_missing_value = "")]
    save_answers: Option<String>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum Runtime {
    /// Plain agent loop (agent-anthropic / agent-openai / agent-baml / agent-pydantic-ai).
    Standard,
    /// Durable agent runs on DBOS (agent-dbos).
    Durable,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum Sdk {
    Anthropic,
    Openai,
    Baml,
    PydanticAi,
    Langgraph,
}

impl Sdk {
    fn template_name(self) -> &'static str {
        match self {
            Sdk::Anthropic => "agent-anthropic",
            Sdk::Openai => "agent-openai",
            Sdk::Baml => "agent-baml",
            Sdk::PydanticAi => "agent-pydantic-ai",
            Sdk::Langgraph => "agent-bricks",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Sdk::Anthropic => "anthropic — Anthropic SDK (claude-* models)",
            Sdk::Openai => "openai — OpenAI SDK (gpt-* or any OpenAI-compatible endpoint)",
            Sdk::Baml => "baml — BAML typed functions (any provider)",
            Sdk::PydanticAi => "pydantic-ai — Pydantic AI (any provider, typed outputs)",
            Sdk::Langgraph => "langgraph — LangGraph on Databricks Agent Bricks (beta)",
        }
    }
}

/// Value of the agent templates' `decision_backend` variable.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum DecisionBackend {
    None,
    Jev,
    Llm,
}

impl DecisionBackend {
    fn as_str(self) -> &'static str {
        match self {
            DecisionBackend::None => "none",
            DecisionBackend::Jev => "jev",
            DecisionBackend::Llm => "llm",
        }
    }
}

/// Template name plus `(variable, value)` overrides to apply when scaffolding it.
type TemplateChoice = (&'static str, Vec<(String, String)>);

/// Resolve the template name and variable overrides for an SDK + runtime pair.
fn resolve_template(sdk: Sdk, runtime: Runtime) -> Result<TemplateChoice, EspalError> {
    match (runtime, sdk) {
        (Runtime::Standard, sdk) => Ok((sdk.template_name(), Vec::new())),
        (Runtime::Durable, Sdk::Baml | Sdk::Langgraph) => {
            Err(EspalError::Config(ConfigError::Invalid(
                "--runtime durable supports --sdk anthropic, openai or pydantic-ai".into(),
            )))
        }
        (Runtime::Durable, sdk) => {
            let llm_sdk = match sdk {
                Sdk::Anthropic => "anthropic",
                Sdk::PydanticAi => "pydantic_ai",
                _ => "openai",
            };
            Ok((
                "agent-dbos",
                vec![("llm_sdk".to_string(), llm_sdk.to_string())],
            ))
        }
    }
}

pub fn run(args: AgentArgs) -> Result<(), EspalError> {
    match args.command {
        AgentCommand::New(a) => run_new(a),
    }
}

fn run_new(args: NewArgs) -> Result<(), EspalError> {
    let sdk = match args.sdk {
        Some(s) => s,
        None if args.no_prompt => Sdk::Anthropic,
        None => prompt_sdk(args.runtime)?,
    };
    let (template, mut overrides) = resolve_template(sdk, args.runtime)?;
    if let Some(backend) = args.decisions {
        if sdk == Sdk::Langgraph {
            return Err(EspalError::Config(ConfigError::Invalid(
                "--decisions isn't available with --sdk langgraph".into(),
            )));
        }
        overrides.push(("decision_backend".to_string(), backend.as_str().to_string()));
    }

    let init_args = InitArgs {
        template: template.to_string(),
        dir: args.dir,
        no_prompt: args.no_prompt,
        standards: args.standards,
        preset: args.preset,
        presets_file: args.presets_file,
        answers: args.answers,
        save_answers: args.save_answers,
        overrides,
    };

    init::run(init_args)
}

fn prompt_sdk(runtime: Runtime) -> Result<Sdk, EspalError> {
    let options: Vec<Sdk> = match runtime {
        Runtime::Standard => vec![
            Sdk::Anthropic,
            Sdk::Openai,
            Sdk::Baml,
            Sdk::PydanticAi,
            Sdk::Langgraph,
        ],
        Runtime::Durable => vec![Sdk::Anthropic, Sdk::Openai, Sdk::PydanticAi],
    };
    let labels: Vec<&str> = options.iter().map(|s| s.label()).collect();

    let selection = Select::new()
        .with_prompt("Choose SDK")
        .items(&labels)
        .default(0)
        .interact()
        .map_err(|e| EspalError::Config(ConfigError::Invalid(e.to_string())))?;

    Ok(options[selection])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_runtime_maps_sdk_to_template() {
        let (t, o) = resolve_template(Sdk::Openai, Runtime::Standard).unwrap();
        assert_eq!(t, "agent-openai");
        assert!(o.is_empty());
    }

    #[test]
    fn durable_runtime_resolves_to_agent_dbos_with_llm_sdk() {
        let (t, o) = resolve_template(Sdk::Anthropic, Runtime::Durable).unwrap();
        assert_eq!(t, "agent-dbos");
        assert_eq!(o, vec![("llm_sdk".to_string(), "anthropic".to_string())]);
        let (_, o) = resolve_template(Sdk::Openai, Runtime::Durable).unwrap();
        assert_eq!(o[0].1, "openai");
    }

    #[test]
    fn pydantic_ai_maps_to_its_template_and_to_the_dbos_llm_sdk() {
        let (t, _) = resolve_template(Sdk::PydanticAi, Runtime::Standard).unwrap();
        assert_eq!(t, "agent-pydantic-ai");
        let (t, o) = resolve_template(Sdk::PydanticAi, Runtime::Durable).unwrap();
        assert_eq!(t, "agent-dbos");
        assert_eq!(o, vec![("llm_sdk".to_string(), "pydantic_ai".to_string())]);
    }

    #[test]
    fn langgraph_maps_to_agent_bricks() {
        let (t, _) = resolve_template(Sdk::Langgraph, Runtime::Standard).unwrap();
        assert_eq!(t, "agent-bricks");
    }

    #[test]
    fn durable_runtime_rejects_baml_and_langgraph() {
        assert!(resolve_template(Sdk::Baml, Runtime::Durable).is_err());
        assert!(resolve_template(Sdk::Langgraph, Runtime::Durable).is_err());
    }
}
