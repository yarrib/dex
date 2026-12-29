//! Acquire the "old" and "new" rendered baselines an update diffs between.
//!
//! - **old baseline** (`A`): read from `.espal/baseline.json`, the tree that was
//!   rendered at the currently-recorded ref. Reading the committed file — rather
//!   than re-rendering an old template that may no longer exist — is what makes
//!   updates work offline and for embedded templates whose old version is gone.
//! - **new template**: loaded from the recorded source so it can be rendered
//!   with the (possibly augmented) answers into the "new" baseline `B`.
//!
//! Remote ref resolution (latest-tag / worktree materialization) is layered on
//! top of this in a later step; here a remote source is loaded from its local
//! cache clone, and its ref is the clone's current HEAD.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::config::{RemoteSource, remote_cache_dir, resolve_remote};
use crate::error::{EspalError, UpdateError};
use crate::scaffold::{RenderedTree, render_tree};
use crate::template::registry::load_template;
use crate::template::{Template, TemplateSource};
use crate::update::manifest::{StateManifest, baseline_path, load_baseline, load_legacy_baseline};
use crate::update::remote::{ensure_commit, fetch_updates, load_template_at_ref, target_refish};
use crate::update::{SourceKind, TemplateState};

/// The template at the update target, plus the ref it resolved to.
pub struct ResolvedTemplate {
    pub template: Template,
    pub new_ref: String,
}

/// The old rendered baseline (`A`) and how it was obtained.
pub struct OldBaseline {
    pub tree: RenderedTree,
    /// True when `.espal/baseline.json` was missing and the tree came from a
    /// fallback, so it still needs to be written for other clones to use.
    pub recovered: bool,
}

/// Load the old rendered baseline (`A`).
///
/// Normally this is the committed `.espal/baseline.json`. Projects generated
/// before that file was committed fall back to, in order:
///
/// 1. remote templates: re-rendering the recorded commit. Preferred over the
///    cache, which goes stale when someone else's update is pulled.
/// 2. the git-ignored cache left on the machine that generated the project.
pub fn load_old_baseline(
    project_dir: &Path,
    manifest: &StateManifest,
) -> Result<OldBaseline, EspalError> {
    if let Some(tree) = load_baseline(project_dir)? {
        return Ok(OldBaseline {
            tree,
            recovered: false,
        });
    }

    let rebuilt = match manifest.template.source {
        SourceKind::Remote => Some(rebuild_remote_baseline(manifest)),
        SourceKind::Embedded | SourceKind::Directory => None,
    };
    if let Some(Ok(tree)) = rebuilt {
        return Ok(OldBaseline {
            tree,
            recovered: true,
        });
    }

    if let Some(tree) = load_legacy_baseline(project_dir)? {
        return Ok(OldBaseline {
            tree,
            recovered: true,
        });
    }

    let path = baseline_path(project_dir);
    let reason = match rebuilt {
        Some(Err(e)) => format!(
            "{} is missing, and rebuilding it failed: {e}",
            path.display()
        ),
        _ => format!("{} is missing", path.display()),
    };
    Err(EspalError::Update(UpdateError::BaselineUnavailable(reason)))
}

/// Re-render a remote template at the recorded commit with the recorded
/// answers, reproducing what was generated at the last init/update.
fn rebuild_remote_baseline(manifest: &StateManifest) -> Result<RenderedTree, EspalError> {
    let state = &manifest.template;
    let cache = ensure_remote_cache(state)?;
    ensure_commit(&cache, &state.git_ref);
    let template = load_template_at_ref(&cache, &state.name, &state.git_ref)?.template;

    let mut variables: HashMap<String, minijinja::Value> = manifest
        .answers
        .iter()
        .map(|(name, value)| (name.clone(), minijinja::Value::from_serialize(value)))
        .collect();
    for spec in &template.variables {
        if let Some(default) = &spec.default {
            variables
                .entry(spec.name.clone())
                .or_insert_with(|| minijinja::Value::from_serialize(default));
        }
    }
    render_tree(&template, &variables)
}

/// Load the template at the update target and resolve the ref it corresponds to.
///
/// `explicit_ref` is honored for remote sources (checkout that ref); for
/// embedded/directory sources the ref is always the template's own version.
pub fn resolve_new_template(
    manifest: &StateManifest,
    explicit_ref: Option<&str>,
) -> Result<ResolvedTemplate, EspalError> {
    let state = &manifest.template;
    match state.source {
        SourceKind::Embedded => {
            let template = load_template(&TemplateSource::Embedded, &state.name)?;
            let new_ref = template.meta.version.clone();
            Ok(ResolvedTemplate { template, new_ref })
        }
        SourceKind::Directory => {
            let base = directory_base(state)?;
            let template = load_template(&TemplateSource::Directory(base), &state.name)?;
            let new_ref = template.meta.version.clone();
            Ok(ResolvedTemplate { template, new_ref })
        }
        SourceKind::Remote => resolve_remote_template(state, explicit_ref),
    }
}

fn directory_base(state: &TemplateState) -> Result<PathBuf, EspalError> {
    let location = state.location.as_ref().ok_or_else(|| {
        EspalError::Update(UpdateError::RefResolution {
            git_ref: state.git_ref.clone(),
            message: "directory template has no recorded location".to_string(),
        })
    })?;
    Ok(PathBuf::from(location))
}

/// Resolve and load a remote template from its local cache clone.
///
/// Fetches updates (best-effort — offline is tolerated), selects the target ref
/// (explicit `--ref`, else latest tag, else the default branch head), and
/// materializes it via a detached worktree. The recorded ref is the resolved
/// commit SHA.
fn resolve_remote_template(
    state: &TemplateState,
    explicit_ref: Option<&str>,
) -> Result<ResolvedTemplate, EspalError> {
    let cache = ensure_remote_cache(state)?;

    let online = fetch_updates(&cache);
    let refish = target_refish(&cache, explicit_ref);

    let revision = load_template_at_ref(&cache, &state.name, &refish).map_err(|e| {
        // Distinguish "we're offline and the ref isn't cached" from other errors.
        if !online {
            EspalError::Update(UpdateError::Offline(format!(
                "could not resolve '{refish}' from the local cache while offline"
            )))
        } else {
            e
        }
    })?;

    Ok(ResolvedTemplate {
        template: revision.template,
        new_ref: revision.sha,
    })
}

/// Path of the local cache clone for a remote template, cloning it if missing.
fn ensure_remote_cache(state: &TemplateState) -> Result<PathBuf, EspalError> {
    // The cache clone is keyed by the configured remote name, recorded at init.
    let remote_name = state.remote_name.clone().ok_or_else(|| {
        EspalError::Update(UpdateError::RefResolution {
            git_ref: state.git_ref.clone(),
            message: "remote template state is missing its remote_name".to_string(),
        })
    })?;
    let cache = remote_cache_dir().join(&remote_name);

    // Re-clone if the cache was cleared (needs the URL from `location`).
    if !cache.is_dir()
        && let Some(url) = &state.location
    {
        let remote = RemoteSource {
            name: remote_name.clone(),
            url: url.clone(),
            git_ref: None,
        };
        resolve_remote(&remote, true)?;
    }
    if !cache.is_dir() {
        return Err(EspalError::Update(UpdateError::Offline(format!(
            "remote template cache '{}' is missing and could not be cloned",
            cache.display()
        ))));
    }
    Ok(cache)
}
