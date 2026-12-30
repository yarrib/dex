//! Plan and apply a `espal update`: render the new baseline, merge it into the
//! working tree, and (on apply) write files, refresh state, and log history.
//!
//! Split into plan → apply so the CLI can preview with `--dry-run` before
//! anything touches disk (mirrors `plan_mcp_client` / `apply_mcp_plan`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::compat::{align_renamed_config, project_path};
use crate::config::add_missing_settings;
use crate::error::EspalError;
use crate::scaffold::{RenderedTree, keep_existing_paths, render_tree};
use crate::update::baseline::{OldBaseline, ResolvedTemplate, load_old_baseline};
use crate::update::manifest::{
    StateManifest, TemplateState, UpdateHooks, append_history, history_entry_today,
    save_state_manifest, typed_answers, write_baseline,
};
use crate::update::merge::{FileAction, FileChange, merge_trees};
use crate::update::report::UpdateReport;

/// A computed update, ready to preview or apply.
pub struct UpdatePlan {
    pub report: UpdateReport,
    pub changes: Vec<FileChange>,
    pub new_ref: String,
    pub new_version: Option<String>,
    /// The new render (`B`) — becomes the baseline on apply.
    pub new_tree: RenderedTree,
    /// The old render, when it had to be recovered because the project has no
    /// committed baseline yet. See [`save_recovered_baseline`].
    pub recovered_baseline: Option<RenderedTree>,
    /// Answers to persist (existing + any newly-answered variables).
    pub new_answers: BTreeMap<String, toml::Value>,
    /// Hooks carried forward from the new template.
    pub new_hooks: UpdateHooks,
}

impl UpdatePlan {
    /// True when applying would change nothing (no writes, deletes, conflicts).
    #[must_use]
    pub fn is_noop(&self) -> bool {
        self.report.is_empty()
    }

    /// A unified diff for each file whose contents would change.
    #[must_use]
    pub fn diffs(&self, project_dir: &Path) -> Vec<(PathBuf, String)> {
        self.changes
            .iter()
            .filter_map(|change| {
                let new = change.content.as_deref()?;
                let current = project_path(project_dir, &change.path);
                let old = std::fs::read_to_string(current).unwrap_or_default();
                (old != new).then(|| {
                    let diff = diffy::create_patch(&old, new).to_string();
                    (change.path.clone(), diff)
                })
            })
            .collect()
    }
}

/// Whether a project has uncommitted changes, or `None` if it isn't in git.
#[must_use]
pub fn uncommitted_changes(project_dir: &Path) -> Option<bool> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(project_dir)
        .args(["status", "--porcelain", "--", "."])
        .output()
        .ok()?;
    out.status.success().then_some(!out.stdout.is_empty())
}

/// Compute the update without touching the filesystem.
pub fn plan_update(
    project_dir: &Path,
    manifest: &StateManifest,
    resolved: &ResolvedTemplate,
    variables: &HashMap<String, minijinja::Value>,
) -> Result<UpdatePlan, EspalError> {
    let OldBaseline {
        tree: old,
        recovered,
    } = load_old_baseline(project_dir, manifest)?;
    let new_tree = render_tree(&resolved.template, variables)?;

    // Base = A (old render), ours = working tree, theirs = B (new render).
    // SEAM: --smart — the conflict hunks in `changes`/`report.conflicts` are
    // exactly the inputs a future LLM-assisted reconciliation would consume.
    let mut base = old.clone();
    align_renamed_config(&mut base.files, &new_tree.files);
    let mut changes = merge_trees(&base, &new_tree, project_dir)?;
    let keep = keep_existing_paths(&resolved.template, variables)?;
    for change in &mut changes {
        if change.action == FileAction::AddConflict {
            settle_added_file(project_dir, change, &new_tree, &keep)?;
        }
    }
    let report =
        UpdateReport::from_changes(&manifest.template.git_ref, &resolved.new_ref, &changes);

    let new_answers = typed_answers(&resolved.template.variables, variables);
    let new_hooks = resolved
        .template
        .hooks
        .as_ref()
        .map(UpdateHooks::from)
        .unwrap_or_default();

    Ok(UpdatePlan {
        report,
        changes,
        new_ref: resolved.new_ref.clone(),
        new_version: Some(resolved.template.meta.version.clone()),
        new_tree,
        recovered_baseline: recovered.then_some(old),
        new_answers,
        new_hooks,
    })
}

/// Commit-ready the baseline of a project that predates committed baselines,
/// for updates that change nothing else. Returns whether a file was written.
pub fn save_recovered_baseline(project_dir: &Path, plan: &UpdatePlan) -> Result<bool, EspalError> {
    match &plan.recovered_baseline {
        Some(tree) => write_baseline(project_dir, tree).map(|()| true),
        None => Ok(false),
    }
}

/// Apply a previously computed plan: write/delete files, refresh the baseline
/// and manifest, and append a history entry.
pub fn apply_update(
    project_dir: &Path,
    manifest: &StateManifest,
    plan: &UpdatePlan,
    espal_version: &str,
) -> Result<(), EspalError> {
    for change in &plan.changes {
        apply_change(project_dir, change)?;
    }

    // Next update diffs against this render, so the baseline tracks B.
    write_baseline(project_dir, &plan.new_tree)?;

    let new_manifest = StateManifest {
        schema_version: manifest.schema_version,
        template: TemplateState {
            name: manifest.template.name.clone(),
            source: manifest.template.source,
            location: manifest.template.location.clone(),
            remote_name: manifest.template.remote_name.clone(),
            git_ref: plan.new_ref.clone(),
            version: plan.new_version.clone(),
            espal_version: Some(espal_version.to_string()),
        },
        answers: plan.new_answers.clone(),
        hooks: plan.new_hooks.clone(),
    };
    save_state_manifest(project_dir, &new_manifest)?;

    append_history(
        project_dir,
        &history_entry_today(
            &manifest.template.git_ref,
            &plan.new_ref,
            Some(espal_version),
            plan.report.files_changed(),
            plan.report.conflicts.len(),
        ),
    )?;

    Ok(())
}

/// Avoid conflict markers where a template adds a file the project already has
/// and there is a safe answer.
///
/// - `espal.toml`: `espal init` writes a minimal one for templates without their
///   own, so nearly every project has one. Settings it lacks are added.
/// - Files marked `overwrite = false`: the project's own file is kept.
fn settle_added_file(
    project_dir: &Path,
    change: &mut FileChange,
    new_tree: &RenderedTree,
    keep: &BTreeSet<PathBuf>,
) -> Result<(), EspalError> {
    if change.path == Path::new("espal.toml") {
        let path = project_path(project_dir, &change.path);
        let local = std::fs::read_to_string(&path).map_err(|source| EspalError::Io {
            path: path.clone(),
            source,
        })?;
        if let Some(merged) = new_tree
            .files
            .get(&change.path)
            .and_then(|theirs| add_missing_settings(&local, theirs))
        {
            change.action = FileAction::Merged;
            change.content = Some(merged);
            if change.content.as_deref() == Some(local.as_str()) {
                change.action = FileAction::Unchanged;
                change.content = None;
            }
            return Ok(());
        }
    }
    if keep.contains(&change.path) {
        change.action = FileAction::KeptLocal;
        change.content = None;
    }
    Ok(())
}

fn apply_change(project_dir: &Path, change: &FileChange) -> Result<(), EspalError> {
    let dest = project_dir.join(&change.path);
    match change.action {
        FileAction::Deleted => {
            if dest.exists() {
                std::fs::remove_file(&dest).map_err(|source| EspalError::Io {
                    path: dest.clone(),
                    source,
                })?;
            }
            Ok(())
        }
        // Unchanged / DeleteConflict / LocallyDeleted / BinaryConflict carry no
        // content and leave the working tree untouched.
        _ => {
            let Some(content) = &change.content else {
                return Ok(());
            };
            // The one renamed file: move the old config so only one remains.
            let existing = project_path(project_dir, &change.path);
            if existing != dest && existing.exists() {
                std::fs::rename(&existing, &dest).map_err(|source| EspalError::Io {
                    path: existing.clone(),
                    source,
                })?;
            }
            if let Some(parent) = dest.parent()
                && !parent.exists()
            {
                std::fs::create_dir_all(parent).map_err(|source| EspalError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            std::fs::write(&dest, content).map_err(|source| EspalError::Io {
                path: dest.clone(),
                source,
            })
        }
    }
}
