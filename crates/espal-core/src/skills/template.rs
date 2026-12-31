//! Installing the skill packs a template suggests into a new project.

use std::collections::HashMap;
use std::path::Path;

use crate::config::load_espal_config;
use crate::error::EspalError;
use crate::skills::{InstallTarget, install_skills, load_pack_with_remote_fetch};

/// What [`install_template_skills`] did.
#[derive(Debug, Default)]
pub struct InstalledSkills {
    pub files: usize,
    pub warnings: Vec<String>,
}

/// Install the given skill packs into `target_dir` for the given targets, and
/// record the choice in `espal.toml`.
///
/// A pack that can't be loaded is reported in the result, not treated as an error.
pub fn install_template_skills(
    target_dir: &Path,
    packs: &[String],
    targets: &[InstallTarget],
) -> Result<InstalledSkills, EspalError> {
    let config = load_espal_config();
    let mut installed = InstalledSkills::default();

    for pack_name in packs {
        match load_pack_with_remote_fetch(
            pack_name,
            config.skills_dir.as_deref(),
            &config.skill_remotes,
            false,
        ) {
            Ok(pack) => {
                installed.files += install_skills(&pack, target_dir, targets)?
                    .files_written
                    .len();
            }
            Err(e) => installed
                .warnings
                .push(format!("could not load pack '{pack_name}': {e}")),
        }
    }

    let espal_toml = crate::project_config_path(target_dir);
    if espal_toml.exists() {
        write_skills_to_espal_toml(&espal_toml, packs, targets)?;
    }

    Ok(installed)
}

/// Resolve the install-targets list from a scaffolded project's variables.
/// Honors the `ai_tools` variable if present (CSV string or single token);
/// falls back to all four targets otherwise.
#[must_use]
pub fn resolve_install_targets(
    variables: &HashMap<String, minijinja::Value>,
) -> Vec<InstallTarget> {
    let raw = variables
        .get("ai_tools")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    if let Some(s) = raw
        && !s.is_empty()
    {
        let parsed: Vec<InstallTarget> = s
            .split(',')
            .filter_map(|tok| InstallTarget::parse(tok.trim()).ok())
            .collect();
        if !parsed.is_empty() {
            return parsed;
        }
    }

    vec![
        InstallTarget::Claude,
        InstallTarget::Cursor,
        InstallTarget::Copilot,
        InstallTarget::Generic,
    ]
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Append or update the `[skills]` section in `espal.toml`.
pub fn write_skills_to_espal_toml(
    path: &Path,
    packs: &[String],
    targets: &[InstallTarget],
) -> Result<(), EspalError> {
    let existing = std::fs::read_to_string(path).map_err(|source| EspalError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    // Remove existing [skills] section if present (naive but safe for TOML).
    let without_skills = remove_toml_section(&existing, "skills");

    let target_strs: Vec<String> = targets
        .iter()
        .map(|t| format!("\"{}\"", t.as_str()))
        .collect();
    let pack_strs: Vec<String> = packs.iter().map(|p| format!("\"{}\"", p)).collect();

    let skills_section = format!(
        "\n[skills]\npacks   = [{}]\ntargets = [{}]\n",
        pack_strs.join(", "),
        target_strs.join(", ")
    );

    let updated = without_skills + &skills_section;
    std::fs::write(path, updated).map_err(|source| EspalError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Remove a top-level `[section]` block from TOML text (removes until next `[` or EOF).
fn remove_toml_section(content: &str, section: &str) -> String {
    let header = format!("[{}]", section);
    let mut result = String::new();
    let mut in_section = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == header {
            in_section = true;
            continue;
        }
        if in_section && trimmed.starts_with('[') && !trimmed.starts_with("[[") {
            in_section = false;
        }
        if !in_section {
            result.push_str(line);
            result.push('\n');
        }
    }

    result
}
