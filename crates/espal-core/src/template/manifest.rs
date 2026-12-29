//! Template manifest (`template.toml`) parsing.

use indexmap::IndexMap;
use serde::Deserialize;
use std::path::Path;

use crate::error::{EspalError, TemplateError};
use crate::template::variables::VariableSpecInline;
use crate::template::{TemplateMeta, VariableSpec};

/// Raw deserialized template manifest from `template.toml`.
#[derive(Debug, Deserialize)]
pub struct TemplateManifest {
    pub template: TemplateMetaRaw,
    #[serde(default)]
    variables: VariablesField,
    #[serde(default)]
    pub files: Vec<FileRule>,
    #[serde(default)]
    pub hooks: Option<HooksSpec>,
    /// Post-scaffold activation hook.
    #[serde(default)]
    pub on_success: Option<OnSuccessSpec>,
    /// Skill packs suggested for projects scaffolded from this template.
    #[serde(default)]
    pub skills: Option<TemplateSkillsSpec>,
}

/// Skill packs suggested by a template from the `[skills]` section of `template.toml`.
#[derive(Debug, Deserialize, Default)]
pub struct TemplateSkillsSpec {
    /// Names of skill packs to suggest after scaffolding (e.g. `["default", "databricks"]`).
    #[serde(default)]
    pub packs: Vec<String>,
}

/// Supports both `[[variables]]` array format and `[variables]` inline table format.
///
/// - `[[variables]]` — array of tables, each with an explicit `name` field (legacy)
/// - `[variables]` — inline table where the key is the variable name (preferred)
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum VariablesField {
    /// `[[variables]]` array format — name is an explicit field.
    Array(Vec<VariableSpec>),
    /// `[variables]` inline format — name comes from the map key.
    Map(IndexMap<String, VariableSpecInline>),
}

impl Default for VariablesField {
    fn default() -> Self {
        VariablesField::Array(vec![])
    }
}

/// Raw template metadata from `[template]` section.
#[derive(Debug, Deserialize)]
pub struct TemplateMetaRaw {
    pub name: String,
    pub description: String,
    pub version: String,
    #[serde(default, alias = "min_dex_version")]
    pub min_espal_version: Option<String>,
}

/// Conditional file inclusion / path remapping rule.
#[derive(Debug, Deserialize)]
pub struct FileRule {
    pub src: String,
    #[serde(default)]
    pub dest: Option<String>,
    #[serde(default)]
    pub condition: Option<String>,
    /// When true, overwrite files that already exist in the target directory.
    #[serde(default)]
    pub overwrite: bool,
    /// Role label for context-map generation (e.g. `"entry_point"`, `"config"`).
    #[serde(default)]
    pub context_role: Option<String>,
    /// Human-readable description for context-map generation.
    #[serde(default)]
    pub context_description: Option<String>,
}

/// Hook script references.
///
/// `pre_scaffold`/`post_scaffold` are parsed for forward compatibility but not
/// executed. `pre_update`/`post_update` are copied into `.espal/manifest.toml`
/// at init time and executed by `espal update` (via the CLI layer, same model
/// as `[on_success]`).
#[derive(Debug, Deserialize, Clone)]
pub struct HooksSpec {
    #[serde(default)]
    pub pre_scaffold: Option<String>,
    #[serde(default)]
    pub post_scaffold: Option<String>,
    /// Shell command run before `espal update` plans changes.
    #[serde(default)]
    pub pre_update: Option<String>,
    /// Shell command run after `espal update` applies changes.
    #[serde(default)]
    pub post_update: Option<String>,
}

/// Post-scaffold activation config (`[on_success]` in `template.toml`).
///
/// After scaffolding, the CLI layer can optionally run a setup command (e.g.
/// `uv sync`) in the new project directory and/or print a follow-up message.
#[derive(Debug, Deserialize, Clone)]
pub struct OnSuccessSpec {
    /// Shell command to run in the scaffolded directory (e.g. `"uv sync"`).
    #[serde(default)]
    pub run: Option<String>,
    /// Message to display after scaffold completes (e.g. `"Run: espal run test"`).
    #[serde(default)]
    pub message: Option<String>,
}

impl TemplateManifest {
    /// Parse a `template.toml` file.
    pub fn from_path(path: &Path) -> Result<Self, EspalError> {
        let content = std::fs::read_to_string(path).map_err(|source| EspalError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&content)
    }

    /// Parse a `template.toml` from a string.
    pub fn parse(content: &str) -> Result<Self, EspalError> {
        toml::from_str(content)
            .map_err(|e| EspalError::Template(TemplateError::InvalidManifest(e.to_string())))
    }

    /// Return variables in prompt order.
    ///
    /// Variables with an explicit `order` field are sorted by that value first.
    /// Variables without `order` follow in their original definition order.
    /// This means you can mix ordered and unordered variables: ordered ones are
    /// promoted to the front, unordered ones trail in document order.
    #[must_use]
    pub fn variables(&self) -> Vec<VariableSpec> {
        let mut vars: Vec<VariableSpec> = match &self.variables {
            VariablesField::Array(v) => v.clone(),
            VariablesField::Map(m) => m
                .iter()
                .map(|(name, spec)| spec.clone().into_spec(name.clone()))
                .collect(),
        };
        // Stable sort: (has_no_order=false, order) < (has_no_order=true, 0)
        // so explicitly-ordered vars come first, unordered trail in original position.
        vars.sort_by_key(|v| (v.order.is_none(), v.order.unwrap_or(0)));
        vars
    }

    /// Convert to a `TemplateMeta` for listing.
    #[must_use]
    pub fn meta(&self) -> TemplateMeta {
        TemplateMeta {
            name: self.template.name.clone(),
            description: self.template.description.clone(),
            version: self.template.version.clone(),
            min_espal_version: self.template.min_espal_version.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minimal_manifest() {
        let toml_str = r#"
            [template]
            name = "default"
            description = "Default project template"
            version = "0.1.0"
        "#;
        let manifest = TemplateManifest::parse(toml_str).unwrap();
        assert_eq!(manifest.template.name, "default");
        assert!(manifest.variables().is_empty());
        assert!(manifest.files.is_empty());
    }

    #[test]
    fn parse_full_manifest() {
        let toml_str = r#"
            [template]
            name = "ml-pipeline"
            description = "ML pipeline template"
            version = "0.1.0"
            min_espal_version = "0.1.0"

            [[variables]]
            name = "project_name"
            prompt = "Project name"
            type = "string"
            required = true
            validate = "^[a-z][a-z0-9_-]*$"

            [[variables]]
            name = "python_version"
            prompt = "Python version"
            type = "choice"
            choices = ["3.10", "3.11", "3.12"]
            default = "3.11"

            [[files]]
            src = ".github/"
            condition = "include_ci"

            [hooks]
            post_scaffold = "hooks/post_scaffold.py"
        "#;
        let manifest = TemplateManifest::parse(toml_str).unwrap();
        assert_eq!(manifest.variables().len(), 2);
        assert_eq!(manifest.files.len(), 1);
        assert!(manifest.hooks.unwrap().post_scaffold.is_some());
    }

    #[test]
    fn parse_inline_variables_format() {
        let toml_str = r#"
            [template]
            name = "default"
            description = "Default project template"
            version = "0.1.0"

            [variables]
            project_name = { prompt = "Project name", required = true, order = 1 }
            python_version = { prompt = "Python version", type = "choice", choices = ["3.12", "3.11"], default = "3.12", order = 2 }
            author = { prompt = "Author name" }
        "#;
        let manifest = TemplateManifest::parse(toml_str).unwrap();
        let vars = manifest.variables();
        assert_eq!(vars.len(), 3);
        // ordered vars come first
        assert_eq!(vars[0].name, "project_name");
        assert_eq!(vars[1].name, "python_version");
        // unordered trails
        assert_eq!(vars[2].name, "author");
    }

    #[test]
    fn parse_on_success_section() {
        let toml_str = r#"
            [template]
            name = "default"
            description = "Test"
            version = "0.1.0"

            [on_success]
            run = "uv sync"
            message = "Project ready. Run: espal run test"
        "#;
        let manifest = TemplateManifest::parse(toml_str).unwrap();
        let on_success = manifest.on_success.expect("on_success should be parsed");
        assert_eq!(on_success.run.as_deref(), Some("uv sync"));
        assert_eq!(
            on_success.message.as_deref(),
            Some("Project ready. Run: espal run test")
        );
    }

    #[test]
    fn parse_on_success_run_only() {
        let toml_str = r#"
            [template]
            name = "default"
            description = "Test"
            version = "0.1.0"

            [on_success]
            run = "pip install -e ."
        "#;
        let manifest = TemplateManifest::parse(toml_str).unwrap();
        let on_success = manifest.on_success.expect("on_success should be parsed");
        assert_eq!(on_success.run.as_deref(), Some("pip install -e ."));
        assert!(on_success.message.is_none());
    }

    #[test]
    fn inline_variables_order_field_sorts_correctly() {
        let toml_str = r#"
            [template]
            name = "test"
            description = "Test"
            version = "0.1.0"

            [variables]
            b_var = { prompt = "B", order = 2 }
            a_var = { prompt = "A", order = 1 }
            c_var = { prompt = "C" }
        "#;
        let manifest = TemplateManifest::parse(toml_str).unwrap();
        let vars = manifest.variables();
        assert_eq!(vars[0].name, "a_var");
        assert_eq!(vars[1].name, "b_var");
        assert_eq!(vars[2].name, "c_var");
    }
}
