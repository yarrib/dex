//! espal-core — template engine, config parsing, and scaffolding for espal.
//!
//! This crate contains all business logic. No UI, no terminal output, no Python
//! dependencies. It returns structured data; the calling layer renders it.

pub mod agent_env;
pub mod apply_trait;
mod compat;
pub mod config;
pub mod context_graph;
pub mod context_map;
pub mod error;
pub mod genie;
pub mod mcp;
pub mod project;
pub mod scaffold;
pub mod setup;
pub mod skills;
pub mod template;
pub mod traits;
pub mod update;

pub use agent_env::{
    AgentEnvFilePlan, AgentEnvManifest, AgentEnvPlan, FileState, apply_agent_env_plan,
    plan_agent_env_init,
};
pub use apply_trait::{TraitPlan, TraitResult, apply_trait, plan_trait};
pub use compat::{agent_env_manifest_path, project_config_path};
pub use config::{
    EspalConfig, PassthroughSpec, ProjectConfig, ProjectSkillsConfig, RemoteSource, git_head_sha,
    load_answers, load_espal_config, load_preset, load_project_config, load_standards,
    presets_path, record_trait, remote_cache_dir, resolve_remote, resolve_skill_remote,
    save_answers, skills_cache_dir,
};
pub use context_graph::{
    Area, AreaConfig, Areas, Change, ContextConfig, Edge, EdgeKind, Explanation, ExportOptions,
    ExportReport, Node, NodeClass, SyncOptions, SyncReport, TemplateOrigin,
    export as export_context_graph, sync as sync_context_graph, why,
};
pub use context_map::{ContextMap, write_context_map};
pub use error::{AgentEnvError, ContextError, EspalError, McpError, SkillError, UpdateError};
pub use mcp::{McpClient, McpInstallPlan, apply_mcp_plan, build_client_config, plan_mcp_client};
pub use project::{CreatedProject, create_project, existing_files};
pub use scaffold::{RenderedTree, ScaffoldResult, render_tree, scaffold};
pub use setup::{CodingAgent, SetupPlan, SetupScope, apply_setup, plan_setup};
pub use skills::{
    InstallResult, InstallTarget, SkillPack, SkillPackEntry, SkillSource, install_skills,
    list_packs, load_pack, load_pack_with_remote_fetch,
};
pub use template::OnSuccessSpec;
pub use template::{HooksSpec, Template, TemplateMeta, TemplateSource};
pub use traits::{Trait, TraitMeta, list_traits, load_trait};
pub use update::{
    FileAction, FileChange, HistoryEntry, ResolvedTemplate, SourceKind, SourceRef, StateManifest,
    TemplateState, UpdateHooks, UpdatePlan, UpdateReport, apply_update, load_state_manifest,
    merge_trees, plan_update, record_project_state, resolve_new_template, save_state_manifest,
    typed_answers, write_project_state,
};

/// This version of Espalier.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Result type alias for espal operations.
pub type Result<T> = std::result::Result<T, EspalError>;
