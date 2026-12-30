//! Creating a project: everything `espal init` leaves on disk.
//!
//! The CLI and the MCP server both create projects through here, so a project
//! made by a coding agent is the same as one made by hand.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::compat::project_config_path;
use crate::context_map::write_context_map;
use crate::error::EspalError;
use crate::scaffold::{ScaffoldResult, render_tree, scaffold};
use crate::template::Template;
use crate::update::{SourceRef, record_project_state};

/// A project that was just created.
#[derive(Debug)]
pub struct CreatedProject {
    pub scaffold: ScaffoldResult,
    /// Whether `espal.toml` was written (templates may bring their own).
    pub config_written: bool,
    /// Steps that failed without spoiling the project.
    pub warnings: Vec<String>,
}

/// Write the template's files, then `.context-map.json`, `espal.toml` and the
/// `.espal/` state that `espal update` needs.
pub fn create_project(
    template: &Template,
    source: &SourceRef,
    target: &Path,
    variables: &HashMap<String, minijinja::Value>,
    espal_version: &str,
) -> Result<CreatedProject, EspalError> {
    let result = scaffold(template, target, variables)?;
    let mut warnings = Vec::new();

    if let Err(e) = write_context_map(&result, template, target, variables) {
        warnings.push(format!("could not write .context-map.json: {e}"));
    }

    let config_written = write_project_config(template, target, variables)?;

    if let Err(e) = record_project_state(target, template, source, espal_version, variables) {
        warnings.push(format!("could not write .espal/ update state: {e}"));
    }

    Ok(CreatedProject {
        scaffold: result,
        config_written,
        warnings,
    })
}

/// Files already in `target` that creating this project would replace.
pub fn existing_files(
    template: &Template,
    target: &Path,
    variables: &HashMap<String, minijinja::Value>,
) -> Result<Vec<PathBuf>, EspalError> {
    Ok(render_tree(template, variables)?
        .files
        .into_keys()
        .filter(|path| target.join(path).exists())
        .collect())
}

fn write_project_config(
    template: &Template,
    target: &Path,
    variables: &HashMap<String, minijinja::Value>,
) -> Result<bool, EspalError> {
    let path = project_config_path(target);
    if path.exists() {
        return Ok(false);
    }

    let name = variables
        .get("project_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&template.meta.name);

    let mut doc = toml_edit::DocumentMut::new();
    doc["project"] = toml_edit::table();
    doc["project"]["name"] = toml_edit::value(name);
    doc["project"]["template"] = toml_edit::value(template.meta.name.as_str());
    if !template.suggested_skills.is_empty() {
        doc["skills"] = toml_edit::table();
        let packs: toml_edit::Array = template.suggested_skills.iter().collect();
        doc["skills"]["packs"] = toml_edit::value(packs);
    }

    std::fs::write(&path, doc.to_string()).map_err(|source| EspalError::Io {
        path: path.clone(),
        source,
    })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::registry::{TemplateSource, load_template};
    use crate::update::{SourceKind, load_state_manifest};

    fn create(name: &str, target: &Path) -> (Template, HashMap<String, minijinja::Value>) {
        let template = load_template(&TemplateSource::Embedded, name).unwrap();
        let variables = crate::template::answers::resolve_answers(
            &template.variables,
            &crate::template::answers::AnswerSources {
                project_name: Some("demo"),
                ..Default::default()
            },
        )
        .unwrap()
        .values;
        let source = SourceRef {
            kind: SourceKind::Embedded,
            location: None,
            remote_name: None,
            git_ref: template.meta.version.clone(),
        };
        let created = create_project(&template, &source, target, &variables, "1.2.3").unwrap();
        assert!(created.warnings.is_empty(), "{:?}", created.warnings);
        (template, variables)
    }

    #[test]
    fn created_project_has_config_and_update_state() {
        for name in ["default", "dabs-package", "databricks-app-react"] {
            let dir = tempfile::tempdir().unwrap();
            create(name, dir.path());
            let config =
                crate::config::load_project_config(&dir.path().join("espal.toml")).unwrap();
            assert_eq!(config.project.name, "demo", "{name}");
            assert_eq!(load_state_manifest(dir.path()).unwrap().template.name, name);
        }
    }

    #[test]
    fn existing_files_lists_what_would_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let (template, variables) = create("default", dir.path());
        let clashes = existing_files(&template, dir.path(), &variables).unwrap();
        assert!(!clashes.is_empty());

        let empty = tempfile::tempdir().unwrap();
        assert!(
            existing_files(&template, empty.path(), &variables)
                .unwrap()
                .is_empty()
        );
    }
}
