//! Project and user configuration (`espal.toml`, `~/.config/espal/config.toml`).

use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::compat;
use crate::context_graph::ContextConfig;
use crate::error::{ConfigError, EspalError};

// ---------------------------------------------------------------------------
// Project config (espal.toml)
// ---------------------------------------------------------------------------

/// Top-level project configuration from `espal.toml`.
#[derive(Debug, Deserialize)]
pub struct ProjectConfig {
    pub project: ProjectMeta,

    #[serde(default)]
    pub tasks: HashMap<String, TaskSpec>,

    #[serde(default)]
    pub profiles: HashMap<String, ProfileSpec>,

    #[serde(default)]
    pub passthrough: HashMap<String, PassthroughSpec>,

    #[serde(default)]
    pub skills: Option<ProjectSkillsConfig>,

    /// How `espal context` groups the project's history.
    #[serde(default)]
    pub context: ContextConfig,
}

/// Skill configuration from `[skills]` in `espal.toml`.
#[derive(Debug, Deserialize, Default)]
pub struct ProjectSkillsConfig {
    /// Skill pack names to install (e.g. `["default", "databricks"]`).
    #[serde(default)]
    pub packs: Vec<String>,
    /// Install targets (e.g. `["claude", "cursor"]`).
    #[serde(default)]
    pub targets: Vec<String>,
}

/// Project metadata from `[project]` section.
#[derive(Debug, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub template: Option<String>,
    /// Traits applied to this project via `espal add`.
    #[serde(default)]
    pub traits: Vec<String>,
}

/// Task definition from `[tasks.*]` section.
#[derive(Debug, Deserialize)]
pub struct TaskSpec {
    pub command: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Shell commands to run before the task. A failing hook aborts the task.
    #[serde(default)]
    pub pre: Vec<String>,
    /// Shell commands to run after the task succeeds.
    #[serde(default)]
    pub post: Vec<String>,
}

/// Environment profile from `[profiles.*]` section.
#[derive(Debug, Deserialize)]
pub struct ProfileSpec {
    #[serde(default)]
    pub workspace_url: Option<String>,
    #[serde(default)]
    pub cluster_id: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, toml::Value>,
}

/// Pass-through command spec from `[passthrough.*]` section.
#[derive(Debug, Clone, Deserialize)]
pub struct PassthroughSpec {
    pub command: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Load and parse a `espal.toml` project config from a file path.
pub fn load_project_config(path: &Path) -> Result<ProjectConfig, EspalError> {
    let content = std::fs::read_to_string(path).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            EspalError::Config(ConfigError::NotFound(path.to_path_buf()))
        } else {
            EspalError::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    })?;

    let config: ProjectConfig = toml::from_str(&content).map_err(ConfigError::Parse)?;
    Ok(config)
}

// ---------------------------------------------------------------------------
// User / merged config
// ---------------------------------------------------------------------------

/// A git repository containing espal templates.
#[derive(Debug, Clone)]
pub struct RemoteSource {
    pub name: String,
    pub url: String,
    pub git_ref: Option<String>,
}

/// Resolved espal configuration (user + project merged).
#[derive(Debug, Clone, Default)]
pub struct EspalConfig {
    pub templates_dir: Option<PathBuf>,
    pub remotes: Vec<RemoteSource>,
    /// Local directory containing skill packs.
    pub skills_dir: Option<PathBuf>,
    /// Remote git repositories containing skill packs.
    pub skill_remotes: Vec<RemoteSource>,
}

fn user_config_file(file: &str) -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("~/.config"));
    compat::user_config_file(&base, file)
}

/// Well-known paths.
pub fn user_config_path() -> PathBuf {
    user_config_file("config.toml")
}

pub fn standards_path() -> PathBuf {
    user_config_file("standards.toml")
}

pub fn presets_path() -> PathBuf {
    user_config_file("presets.toml")
}

pub fn remote_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("~/.cache"))
        .join("espal")
        .join("templates")
}

/// Cache directory for remote skill pack repositories.
pub fn skills_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("~/.cache"))
        .join("espal")
        .join("skills")
}

/// Clone or update a remote skill repository, returning the local cache path.
pub fn resolve_skill_remote(remote: &RemoteSource, update: bool) -> Result<PathBuf, EspalError> {
    let dest = skills_cache_dir().join(&remote.name);

    if dest.exists() {
        if update {
            git_pull(&dest, remote.git_ref.as_deref());
        }
    } else {
        std::fs::create_dir_all(dest.parent().unwrap_or(&dest)).map_err(|source| {
            EspalError::Io {
                path: dest.clone(),
                source,
            }
        })?;
        git_clone(&remote.url, &dest, remote.git_ref.as_deref())?;
    }

    Ok(dest)
}

/// Load variable pre-fills from a standards TOML file.
///
/// Returns a flat map of variable name → string value.
pub fn load_standards(path: Option<&Path>) -> Result<HashMap<String, String>, EspalError> {
    let target = match path {
        Some(p) => p.to_path_buf(),
        None => standards_path(),
    };

    if !target.exists() {
        return Ok(HashMap::new());
    }

    let content = std::fs::read_to_string(&target).map_err(|source| EspalError::Io {
        path: target.clone(),
        source,
    })?;

    let table: HashMap<String, toml::Value> =
        toml::from_str(&content).map_err(ConfigError::Parse)?;

    Ok(table
        .into_iter()
        .map(|(k, v)| (k, toml_value_to_string(&v)))
        .collect())
}

/// Load variable pre-fills for a named preset profile.
///
/// Presets group related variable values under named profiles so you can
/// pre-fill different sets of variables depending on the project type:
///
/// ```toml
/// # ~/.config/espal/presets.toml
///
/// [profiles.ml-project]
/// workspace_url  = "https://ml.cloud.databricks.com"
/// cluster_id     = "0123-456789-ml"
/// python_version = "3.12"
///
/// [profiles.etl]
/// workspace_url  = "https://etl.cloud.databricks.com"
/// python_version = "3.11"
/// ```
///
/// Select a profile with `espal init --preset ml-project`.
///
/// With an explicit `path`, only that file is searched. Otherwise the user's
/// presets file is searched first, then `bundled`: the contents of the
/// `presets.toml` shipped with the template, if it has one.
///
/// Returns an error if the file does not exist or the named profile is missing.
pub fn load_preset(
    path: Option<&Path>,
    bundled: Option<&str>,
    profile: &str,
) -> Result<HashMap<String, String>, EspalError> {
    let bundled = bundled.filter(|_| path.is_none());
    let target = match path {
        Some(p) => p.to_path_buf(),
        None => presets_path(),
    };

    let mut profiles = toml::Table::new();
    if let Some(content) = bundled {
        profiles.extend(parse_profiles(content)?);
    }
    if target.exists() {
        let content = std::fs::read_to_string(&target).map_err(|source| EspalError::Io {
            path: target.clone(),
            source,
        })?;
        // The user's profiles replace bundled ones with the same name.
        profiles.extend(parse_profiles(&content)?);
    } else if bundled.is_none() {
        return Err(EspalError::Config(ConfigError::NotFound(target)));
    }

    let profile_table = profiles
        .get(profile)
        .and_then(|v| v.as_table())
        .ok_or_else(|| {
            let available: Vec<&str> = profiles.keys().map(String::as_str).collect();
            EspalError::Config(ConfigError::Invalid(format!(
                "preset '{}' not found. Available: {}",
                profile,
                if available.is_empty() {
                    "(none)".to_string()
                } else {
                    available.join(", ")
                }
            )))
        })?;

    Ok(profile_table
        .iter()
        .map(|(k, v)| (k.clone(), toml_value_to_string(v)))
        .collect())
}

fn parse_profiles(content: &str) -> Result<toml::Table, EspalError> {
    let mut table: toml::Table = toml::from_str(content).map_err(ConfigError::Parse)?;
    match table.remove("profiles") {
        Some(toml::Value::Table(profiles)) => Ok(profiles),
        _ => Err(EspalError::Config(ConfigError::Invalid(
            "presets file has no [profiles] section".to_string(),
        ))),
    }
}

/// Save prompt answers to a TOML file for later replay.
///
/// The answers file format:
/// ```toml
/// # Saved by espal on 2026-04-09
/// template = "dabs-package"
///
/// [values]
/// project_name = "user_events"
/// python_version = "3.12"
/// include_notebook = true
/// use_serverless = false
/// ```
///
/// Values retain their original types (booleans, strings) so that replay is
/// faithful. The file is user-owned; espal only writes it when `--save-answers`
/// is explicitly passed.
pub fn save_answers(
    path: &Path,
    template_name: &str,
    values: &HashMap<String, toml::Value>,
) -> Result<(), EspalError> {
    let date = chrono_date_today();
    let mut lines = vec![
        format!("# Saved by espal on {date}"),
        format!("template = {:?}", template_name),
        String::new(),
        "[values]".to_string(),
    ];
    for (k, v) in values {
        let rendered = match v {
            toml::Value::Boolean(b) => format!("{k} = {b}"),
            toml::Value::String(s) => format!("{k} = {:?}", s),
            toml::Value::Integer(i) => format!("{k} = {i}"),
            toml::Value::Float(f) => format!("{k} = {f}"),
            _ => format!("{k} = {:?}", v.to_string()),
        };
        lines.push(rendered);
    }
    lines.push(String::new());
    let content = lines.join("\n");

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent).map_err(|source| EspalError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    std::fs::write(path, content).map_err(|source| EspalError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    Ok(())
}

/// Load variable pre-fills from a saved answers TOML file.
///
/// Returns the typed values from the `[values]` section. Returns an empty map
/// if the file does not exist (so that `--answers` with a missing file is
/// gracefully handled by the caller).
pub fn load_answers(path: &Path) -> Result<HashMap<String, toml::Value>, EspalError> {
    if !path.exists() {
        return Ok(HashMap::new());
    }

    let content = std::fs::read_to_string(path).map_err(|source| EspalError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let table: toml::Table = toml::from_str(&content).map_err(ConfigError::Parse)?;

    let values = table
        .get("values")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();

    Ok(values.into_iter().collect())
}

/// Return today's date as an ISO 8601 string (YYYY-MM-DD) without pulling in chrono.
pub(crate) fn chrono_date_today() -> String {
    // Use the system time offset from Unix epoch to derive a calendar date.
    // This is a lightweight calculation that avoids a heavy dependency.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // Days since Unix epoch.
    let days = secs / 86400;

    // Rata Die algorithm: convert epoch days (1970-01-01 = day 0) to Y-M-D.
    // We add the epoch offset (719_468 days from 0000-03-01 to 1970-01-01).
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };

    format!("{y:04}-{m:02}-{d:02}")
}

/// Load and merge user config (`~/.config/espal/config.toml`) and project
/// config (`./espal.toml`). Project config takes precedence; remotes are additive.
pub fn load_espal_config() -> EspalConfig {
    let user = parse_config_file(&user_config_path());
    let project = parse_config_file(&compat::project_config_path(Path::new(".")));
    merge_configs(user, project)
}

fn parse_config_file(path: &Path) -> EspalConfig {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return EspalConfig::default(),
    };

    let data: toml::Table = match toml::from_str(&content) {
        Ok(t) => t,
        Err(_) => return EspalConfig::default(),
    };

    let templates = data
        .get("templates")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();

    let templates_dir = templates.get("dir").and_then(|v| v.as_str()).map(|s| {
        let expanded = shellexpand::tilde(s);
        PathBuf::from(expanded.as_ref())
    });

    let remotes = templates
        .get("remotes")
        .and_then(|v| v.as_array())
        .map(|arr| parse_remote_sources(arr))
        .unwrap_or_default();

    // Parse [skills] section.
    let skills = data
        .get("skills")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();

    let skills_dir = skills.get("dir").and_then(|v| v.as_str()).map(|s| {
        let expanded = shellexpand::tilde(s);
        PathBuf::from(expanded.as_ref())
    });

    let skill_remotes = skills
        .get("remotes")
        .and_then(|v| v.as_array())
        .map(|arr| parse_remote_sources(arr))
        .unwrap_or_default();

    EspalConfig {
        templates_dir,
        remotes,
        skills_dir,
        skill_remotes,
    }
}

fn merge_configs(user: EspalConfig, project: EspalConfig) -> EspalConfig {
    let project_names: std::collections::HashSet<_> =
        project.remotes.iter().map(|r| r.name.clone()).collect();
    let mut merged_remotes = project.remotes;
    merged_remotes.extend(
        user.remotes
            .into_iter()
            .filter(|r| !project_names.contains(&r.name)),
    );

    let skill_project_names: std::collections::HashSet<_> = project
        .skill_remotes
        .iter()
        .map(|r| r.name.clone())
        .collect();
    let mut merged_skill_remotes = project.skill_remotes;
    merged_skill_remotes.extend(
        user.skill_remotes
            .into_iter()
            .filter(|r| !skill_project_names.contains(&r.name)),
    );

    EspalConfig {
        templates_dir: project.templates_dir.or(user.templates_dir),
        remotes: merged_remotes,
        skills_dir: project.skills_dir.or(user.skills_dir),
        skill_remotes: merged_skill_remotes,
    }
}

fn parse_remote_sources(arr: &[toml::Value]) -> Vec<RemoteSource> {
    arr.iter()
        .filter_map(|item| {
            let t = item.as_table()?;
            let name = t.get("name")?.as_str()?.to_string();
            let url = t.get("url")?.as_str()?.to_string();
            let git_ref = t.get("ref").and_then(|v| v.as_str()).map(String::from);
            Some(RemoteSource { name, url, git_ref })
        })
        .collect()
}

/// Clone or update a remote template repository, returning the local cache path.
pub fn resolve_remote(remote: &RemoteSource, update: bool) -> Result<PathBuf, EspalError> {
    let dest = remote_cache_dir().join(&remote.name);

    if dest.exists() {
        if update {
            git_pull(&dest, remote.git_ref.as_deref());
        }
    } else {
        std::fs::create_dir_all(dest.parent().unwrap_or(&dest)).map_err(|source| {
            EspalError::Io {
                path: dest.clone(),
                source,
            }
        })?;
        git_clone(&remote.url, &dest, remote.git_ref.as_deref())?;
    }

    Ok(dest)
}

fn git_clone(url: &str, dest: &Path, git_ref: Option<&str>) -> Result<(), EspalError> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(["clone", "--depth", "1"]);
    if let Some(r) = git_ref {
        cmd.args(["--branch", r]);
    }
    cmd.arg(url).arg(dest);

    let output = cmd.output().map_err(|source| EspalError::Io {
        path: dest.to_path_buf(),
        source,
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(EspalError::Config(ConfigError::Invalid(format!(
            "failed to clone template repo '{url}': {stderr}"
        ))));
    }

    Ok(())
}

/// Return the commit SHA at HEAD of a local git repository (works on the
/// shallow clones produced by `resolve_remote`). Used to pin the exact
/// template revision in `.espal/manifest.toml` at init time.
pub fn git_head_sha(repo_dir: &Path) -> Result<String, EspalError> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|source| EspalError::Io {
            path: repo_dir.to_path_buf(),
            source,
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(EspalError::Config(ConfigError::Invalid(format!(
            "could not read HEAD of '{}': {}",
            repo_dir.display(),
            stderr.trim()
        ))));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn git_pull(dest: &Path, git_ref: Option<&str>) {
    // Non-fatal: stale cache is better than no cache.
    let dest_str = dest.to_string_lossy().to_string();

    if let Some(r) = git_ref {
        let _ = std::process::Command::new("git")
            .args(["-C", &dest_str, "fetch", "--depth", "1", "origin", r])
            .output();
    } else {
        let _ = std::process::Command::new("git")
            .args(["-C", &dest_str, "pull", "--ff-only"])
            .output();
    }
}

/// Record an applied trait in `espal.toml` by appending its name to
/// `[project].traits`. Idempotent: re-applying a trait that is already
/// listed is a no-op.
///
/// Edits the file in place, so comments and layout are kept.
pub fn record_trait(project_dir: &Path, trait_name: &str) -> Result<(), EspalError> {
    let path = compat::project_config_path(project_dir);
    let content = std::fs::read_to_string(&path).map_err(|source| EspalError::Io {
        path: path.clone(),
        source,
    })?;

    let mut doc: toml_edit::DocumentMut = content
        .parse()
        .map_err(|e: toml_edit::TomlError| ConfigError::Invalid(e.to_string()))?;

    if let Some(project) = doc
        .get_mut("project")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        let traits = project
            .entry("traits")
            .or_insert_with(|| toml_edit::value(toml_edit::Array::new()));
        // A malformed traits field is left alone.
        if let Some(list) = traits.as_array_mut()
            && !list.iter().any(|v| v.as_str() == Some(trait_name))
        {
            list.push(trait_name);
        }
    }

    std::fs::write(&path, doc.to_string()).map_err(|source| EspalError::Io {
        path: path.clone(),
        source,
    })
}

/// Add the settings in `template` that `local` doesn't have. Values, comments and
/// layout already in `local` are kept. `None` if either isn't valid TOML.
pub(crate) fn add_missing_settings(local: &str, template: &str) -> Option<String> {
    let mut doc: toml_edit::DocumentMut = local.parse().ok()?;
    let template: toml_edit::DocumentMut = template.parse().ok()?;
    add_missing(doc.as_table_mut(), template.as_table());
    Some(doc.to_string())
}

fn add_missing(local: &mut toml_edit::Table, template: &toml_edit::Table) {
    for (key, theirs) in template {
        match (local.get_mut(key), theirs) {
            (None, _) => {
                let mut added = theirs.clone();
                move_to_end(&mut added);
                local.insert(key, added);
            }
            (Some(toml_edit::Item::Table(ours)), toml_edit::Item::Table(theirs)) => {
                add_missing(ours, theirs);
            }
            _ => {}
        }
    }
}

/// Tables are written in order of position, so give added ones a high one.
fn move_to_end(item: &mut toml_edit::Item) {
    if let toml_edit::Item::Table(table) = item {
        if let Some(position) = table.position() {
            table.set_position(position + 10_000);
        }
        for (_, child) in table.iter_mut() {
            move_to_end(child);
        }
    }
}

fn toml_value_to_string(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => s.clone(),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(f) => f.to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minimal_config() {
        let toml_str = r#"
            [project]
            name = "my-project"
        "#;
        let config: ProjectConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.project.name, "my-project");
        assert!(config.tasks.is_empty());
        assert!(config.profiles.is_empty());
    }

    #[test]
    fn parse_full_config() {
        let toml_str = r#"
            [project]
            name = "ml-pipeline"
            description = "Revenue forecasting"
            template = "ml-pipeline"

            [tasks.test]
            command = "pytest tests/"
            description = "Run tests"

            [tasks.build]
            command = "python -m build"
            depends_on = ["test"]

            [profiles.dev]
            workspace_url = "https://dev.cloud.databricks.com"
            cluster_id = "0123-456789-abcdef"

            [passthrough.db]
            command = "databricks"
            description = "Databricks CLI"
        "#;
        let config: ProjectConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.project.name, "ml-pipeline");
        assert_eq!(config.tasks.len(), 2);
        assert_eq!(config.tasks["build"].depends_on, vec!["test"]);
        assert_eq!(
            config.profiles["dev"].cluster_id.as_deref(),
            Some("0123-456789-abcdef")
        );
        assert_eq!(config.passthrough["db"].command, "databricks");
    }

    #[test]
    fn merge_configs_project_overrides_user() {
        let user = EspalConfig {
            templates_dir: Some(PathBuf::from("/user/templates")),
            remotes: vec![RemoteSource {
                name: "shared".into(),
                url: "https://example.com/shared".into(),
                git_ref: None,
            }],
            skills_dir: None,
            skill_remotes: vec![],
        };
        let project = EspalConfig {
            templates_dir: Some(PathBuf::from("/project/templates")),
            remotes: vec![],
            skills_dir: None,
            skill_remotes: vec![],
        };
        let merged = merge_configs(user, project);
        assert_eq!(
            merged.templates_dir,
            Some(PathBuf::from("/project/templates"))
        );
        assert_eq!(merged.remotes.len(), 1);
        assert_eq!(merged.remotes[0].name, "shared");
    }

    #[test]
    fn load_preset_explicit_file_ignores_bundled() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("presets.toml");
        std::fs::write(&path, "[profiles.mine]\na = \"1\"\n").unwrap();
        let bundled = "[profiles.shipped]\na = \"2\"\n";
        assert!(load_preset(Some(&path), Some(bundled), "shipped").is_err());
        assert_eq!(
            load_preset(Some(&path), Some(bundled), "mine").unwrap()["a"],
            "1"
        );
    }

    #[test]
    fn load_preset_happy_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("presets.toml");
        std::fs::write(
            &path,
            r#"
[profiles.ml-project]
workspace_url = "https://ml.cloud.databricks.com"
cluster_id = "0123-ml"
python_version = "3.12"

[profiles.etl]
workspace_url = "https://etl.cloud.databricks.com"
"#,
        )
        .unwrap();

        let preset = load_preset(Some(&path), None, "ml-project").unwrap();
        assert_eq!(
            preset.get("workspace_url").unwrap(),
            "https://ml.cloud.databricks.com"
        );
        assert_eq!(preset.get("cluster_id").unwrap(), "0123-ml");
        assert_eq!(preset.get("python_version").unwrap(), "3.12");

        // Other profile is unaffected
        let etl = load_preset(Some(&path), None, "etl").unwrap();
        assert_eq!(
            etl.get("workspace_url").unwrap(),
            "https://etl.cloud.databricks.com"
        );
        assert!(!etl.contains_key("cluster_id"));
    }

    #[test]
    fn load_preset_unknown_profile_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("presets.toml");
        std::fs::write(
            &path,
            "[profiles.ml-project]\nworkspace_url = \"https://example.com\"\n",
        )
        .unwrap();
        let result = load_preset(Some(&path), None, "does-not-exist");
        assert!(
            matches!(result, Err(EspalError::Config(ConfigError::Invalid(_)))),
            "expected ConfigError::Invalid for unknown profile"
        );
    }

    #[test]
    fn load_preset_missing_file_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.toml");
        let result = load_preset(Some(&path), None, "ml-project");
        assert!(
            matches!(result, Err(EspalError::Config(ConfigError::NotFound(_)))),
            "expected ConfigError::NotFound for missing file"
        );
    }

    #[test]
    fn parse_task_hooks() {
        let toml_str = r#"
            [project]
            name = "my-project"

            [tasks.deploy]
            command = "databricks bundle deploy"
            pre = ["echo 'pre-deploy'", "./scripts/check-auth.sh"]
            post = ["echo 'post-deploy'"]

            [tasks.simple]
            command = "echo simple"
        "#;
        let config: ProjectConfig = toml::from_str(toml_str).unwrap();
        let deploy = &config.tasks["deploy"];
        assert_eq!(
            deploy.pre,
            vec!["echo 'pre-deploy'", "./scripts/check-auth.sh"]
        );
        assert_eq!(deploy.post, vec!["echo 'post-deploy'"]);
        let simple = &config.tasks["simple"];
        assert!(simple.pre.is_empty());
        assert!(simple.post.is_empty());
    }

    #[test]
    fn load_project_config_not_found() {
        let result = load_project_config(Path::new("/nonexistent/espal.toml"));
        assert!(
            matches!(result, Err(EspalError::Config(ConfigError::NotFound(_)))),
            "expected ConfigError::NotFound"
        );
    }

    #[test]
    fn load_project_config_invalid_toml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("espal.toml");
        std::fs::write(&path, "this is not valid toml ][[[").unwrap();
        let result = load_project_config(&path);
        assert!(
            matches!(result, Err(EspalError::Config(ConfigError::Parse(_)))),
            "expected ConfigError::Parse"
        );
    }

    #[test]
    fn load_standards_missing_path_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.toml");
        let standards = load_standards(Some(&path)).unwrap();
        assert!(standards.is_empty());
    }

    #[test]
    fn load_standards_from_string() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("standards.toml");
        std::fs::write(&path, "author = \"yarrib\"\npython_version = \"3.12\"\n").unwrap();
        let standards = load_standards(Some(&path)).unwrap();
        assert_eq!(standards.get("author").unwrap(), "yarrib");
        assert_eq!(standards.get("python_version").unwrap(), "3.12");
    }

    #[test]
    fn save_and_load_answers_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answers.toml");

        let mut values = HashMap::new();
        values.insert(
            "project_name".to_string(),
            toml::Value::String("my_proj".to_string()),
        );
        values.insert("include_notebook".to_string(), toml::Value::Boolean(false));
        values.insert(
            "python_version".to_string(),
            toml::Value::String("3.11".to_string()),
        );

        save_answers(&path, "dabs-package", &values).unwrap();

        let loaded = load_answers(&path).unwrap();
        assert_eq!(
            loaded.get("project_name"),
            Some(&toml::Value::String("my_proj".to_string()))
        );
        assert_eq!(
            loaded.get("include_notebook"),
            Some(&toml::Value::Boolean(false))
        );
        assert_eq!(
            loaded.get("python_version"),
            Some(&toml::Value::String("3.11".to_string()))
        );
    }

    #[test]
    fn load_answers_missing_file_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.toml");
        let loaded = load_answers(&path).unwrap();
        assert!(loaded.is_empty());
    }

    #[test]
    fn save_answers_writes_readable_toml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answers.toml");
        let mut values = HashMap::new();
        values.insert("use_serverless".to_string(), toml::Value::Boolean(true));
        save_answers(&path, "dabs-package", &values).unwrap();

        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("template = \"dabs-package\""));
        assert!(content.contains("[values]"));
        assert!(content.contains("use_serverless = true"));
    }

    #[test]
    fn missing_settings_are_added_after_existing_ones() {
        let local = "# ours\n[project]\nname = \"mine\"\n\n[tasks.test]\ncommand = \"make test\"\n\n[tasks.docker]\ncommand = \"docker build .\"\n";
        let template = "[project]\nname = \"theirs\"\ntemplate = \"t\"\n\n[tasks.test]\ncommand = \"pytest\"\n\n[tasks.lint]\ncommand = \"ruff check\"\n";
        let merged = add_missing_settings(local, template).unwrap();
        assert_eq!(
            merged,
            "# ours\n[project]\nname = \"mine\"\ntemplate = \"t\"\n\n[tasks.test]\ncommand = \"make test\"\n\n[tasks.docker]\ncommand = \"docker build .\"\n\n[tasks.lint]\ncommand = \"ruff check\"\n"
        );
        assert_eq!(add_missing_settings(&merged, template).unwrap(), merged);
        assert!(add_missing_settings("not toml [", template).is_none());
    }

    #[test]
    fn record_trait_adds_to_espal_toml() {
        let dir = tempfile::tempdir().unwrap();
        let espal_toml = dir.path().join("espal.toml");
        std::fs::write(
            &espal_toml,
            "[project]\nname = \"my-project\"\ntemplate = \"default\"\n",
        )
        .unwrap();

        record_trait(dir.path(), "docker").unwrap();

        let config = load_project_config(&espal_toml).unwrap();
        assert_eq!(config.project.traits, vec!["docker"]);
    }

    #[test]
    fn record_trait_keeps_comments() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("espal.toml");
        let before =
            "# ours\n[project]\nname = \"x\" # name\n\n[tasks.test]\ncommand = \"pytest\"\n";
        std::fs::write(&path, before).unwrap();
        record_trait(dir.path(), "docker").unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(after.replace("traits = [\"docker\"]\n", ""), before);
    }

    #[test]
    fn record_trait_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let espal_toml = dir.path().join("espal.toml");
        std::fs::write(
            &espal_toml,
            "[project]\nname = \"my-project\"\ntraits = [\"docker\"]\n",
        )
        .unwrap();

        record_trait(dir.path(), "docker").unwrap();

        let config = load_project_config(&espal_toml).unwrap();
        assert_eq!(config.project.traits, vec!["docker"]);
    }

    #[test]
    fn record_trait_appends_new_trait() {
        let dir = tempfile::tempdir().unwrap();
        let espal_toml = dir.path().join("espal.toml");
        std::fs::write(
            &espal_toml,
            "[project]\nname = \"my-project\"\ntraits = [\"docker\"]\n",
        )
        .unwrap();

        record_trait(dir.path(), "ci-github").unwrap();

        let config = load_project_config(&espal_toml).unwrap();
        assert!(config.project.traits.contains(&"docker".to_string()));
        assert!(config.project.traits.contains(&"ci-github".to_string()));
    }
}
