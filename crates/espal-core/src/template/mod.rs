//! Template system: engine, manifest parsing, registry, and variable handling.

pub mod answers;
pub mod catalog;
pub mod engine;
pub mod manifest;
pub mod registry;
pub mod variables;

pub use answers::{AnswerSources, ResolvedAnswers, resolve_answers};
pub use catalog::{Catalog, CatalogEntry, TemplateOrigin, load_catalog};
pub use engine::TemplateEngine;
pub use manifest::{FileRule, HooksSpec, OnSuccessSpec, TemplateManifest, TemplateSkillsSpec};
pub use registry::TemplateSource;
pub use variables::{VariableSpec, VariableType};

use std::collections::HashMap;
use std::path::PathBuf;

/// Metadata about a template (for listing/selection).
#[derive(Debug, Clone)]
pub struct TemplateMeta {
    pub name: String,
    pub description: String,
    pub version: String,
    pub min_espal_version: Option<String>,
}

/// A fully-loaded template ready for rendering.
#[derive(Debug)]
pub struct Template {
    pub meta: TemplateMeta,
    pub variables: Vec<VariableSpec>,
    pub file_rules: Vec<FileRule>,
    /// Map from relative path to template content.
    pub files: HashMap<PathBuf, String>,
    /// Skill packs suggested by this template (from `[skills]` in `template.toml`).
    pub suggested_skills: Vec<String>,
    /// Post-scaffold activation config (from `[on_success]` in `template.toml`).
    pub on_success: Option<OnSuccessSpec>,
    /// Hook commands (from `[hooks]` in `template.toml`). Only the
    /// `pre_update`/`post_update` hooks are executed (by `espal update`).
    pub hooks: Option<HooksSpec>,
}
