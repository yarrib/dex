//! Compatibility with projects and user config created when the tool was
//! named `dex`.
//!
//! Every lookup prefers the current name and falls back to the old one only if
//! that file exists, so existing projects keep working in place and new ones
//! never see the old names.

use std::path::{Path, PathBuf};

const PROJECT_CONFIG: &str = "espal.toml";
const LEGACY_PROJECT_CONFIG: &str = "dex.toml";

/// The first of `current` / `legacy` that exists, else `current`.
fn existing_or_current(current: PathBuf, legacy: PathBuf) -> PathBuf {
    if !current.exists() && legacy.exists() {
        legacy
    } else {
        current
    }
}

/// Project config: `espal.toml`, or `dex.toml` in older projects.
#[must_use]
pub fn project_config_path(project_dir: &Path) -> PathBuf {
    existing_or_current(
        project_dir.join(PROJECT_CONFIG),
        project_dir.join(LEGACY_PROJECT_CONFIG),
    )
}

/// Agent environment manifest: `espal.agent-env.toml`, or `dex.agent-env.toml`.
#[must_use]
pub fn agent_env_manifest_path(project_dir: &Path) -> PathBuf {
    existing_or_current(
        project_dir.join("espal.agent-env.toml"),
        project_dir.join("dex.agent-env.toml"),
    )
}

/// A file in the user config directory: `<base>/espal/<file>`, or
/// `<base>/dex/<file>`.
pub(crate) fn user_config_file(base: &Path, file: &str) -> PathBuf {
    existing_or_current(base.join("espal").join(file), base.join("dex").join(file))
}

/// Resolve a template or trait path inside a project. Only the project config
/// was renamed; everything else maps to itself.
pub(crate) fn project_path(project_dir: &Path, rel: &Path) -> PathBuf {
    if is_project_config(rel) {
        project_config_path(project_dir)
    } else {
        project_dir.join(rel)
    }
}

fn is_project_config(rel: &Path) -> bool {
    rel == Path::new(PROJECT_CONFIG) || rel == Path::new(LEGACY_PROJECT_CONFIG)
}

/// When a template has moved from `dex.toml` to `espal.toml`, treat the two as
/// one renamed file. Otherwise an update would see a deletion plus an addition
/// and drop the user's tasks and pass-throughs from the merge.
pub(crate) fn align_renamed_config<V>(
    old: &mut std::collections::BTreeMap<PathBuf, V>,
    new: &std::collections::BTreeMap<PathBuf, V>,
) {
    let (current, legacy) = (Path::new(PROJECT_CONFIG), Path::new(LEGACY_PROJECT_CONFIG));
    if new.contains_key(current)
        && !new.contains_key(legacy)
        && !old.contains_key(current)
        && let Some(content) = old.remove(legacy)
    {
        old.insert(current.to_path_buf(), content);
    }
}

/// Map a repo path from this project's own history to its current name.
pub(crate) fn current_crate_path(path: &str) -> String {
    match path.strip_prefix("crates/dex-") {
        Some(rest) => format!("crates/espal-{rest}"),
        None => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn project_config_prefers_current_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = || project_config_path(dir.path());
        assert!(path().ends_with("espal.toml"));
        std::fs::write(dir.path().join("dex.toml"), "").unwrap();
        assert!(path().ends_with("dex.toml"));
        std::fs::write(dir.path().join("espal.toml"), "").unwrap();
        assert!(path().ends_with("espal.toml"));
    }

    #[test]
    fn user_config_falls_back_per_file() {
        let base = tempfile::tempdir().unwrap();
        for dir in ["espal", "dex"] {
            std::fs::create_dir(base.path().join(dir)).unwrap();
        }
        std::fs::write(base.path().join("espal/config.toml"), "").unwrap();
        std::fs::write(base.path().join("dex/standards.toml"), "").unwrap();
        assert!(user_config_file(base.path(), "config.toml").ends_with("espal/config.toml"));
        assert!(user_config_file(base.path(), "standards.toml").ends_with("dex/standards.toml"));
        assert!(user_config_file(base.path(), "presets.toml").ends_with("espal/presets.toml"));
    }

    #[test]
    fn config_rename_is_aligned_only_when_the_template_renamed_it() {
        let tree = |name: &str| BTreeMap::from([(PathBuf::from(name), 1)]);

        let mut old = tree("dex.toml");
        align_renamed_config(&mut old, &tree("espal.toml"));
        assert_eq!(old, tree("espal.toml"));

        let mut old = tree("dex.toml");
        align_renamed_config(&mut old, &tree("dex.toml"));
        assert_eq!(old, tree("dex.toml"));
    }
}
