//! Every template available to the user: built-in, local folder and git remotes.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::config::{
    EspalConfig, RemoteSource, git_head_sha, load_espal_config, remote_cache_dir, resolve_remote,
};
use crate::error::{EspalError, TemplateError};
use crate::template::registry::{TemplateSource, list_templates, load_template};
use crate::template::{Template, TemplateMeta};
use crate::update::{SourceKind, SourceRef};

/// Where a template really came from. Remotes are read from a cache folder, so
/// this keeps the URL that `.espal/manifest.toml` records.
#[derive(Debug, Clone)]
pub enum TemplateOrigin {
    Embedded,
    LocalDir(PathBuf),
    Remote(RemoteSource),
}

impl std::fmt::Display for TemplateOrigin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TemplateOrigin::Embedded => f.write_str("built-in"),
            TemplateOrigin::LocalDir(path) => write!(f, "{}", path.display()),
            TemplateOrigin::Remote(remote) => f.write_str(&remote.name),
        }
    }
}

/// One available template.
#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub meta: TemplateMeta,
    pub source: TemplateSource,
    pub origin: TemplateOrigin,
}

impl CatalogEntry {
    /// Load the template's files and variables.
    pub fn load(&self) -> Result<Template, EspalError> {
        load_template(&self.source, &self.meta.name)
    }

    /// The source to record so that `espal update` can find the same revision.
    ///
    /// Remotes are pinned to the cached commit, falling back to the template
    /// version if it can't be read.
    #[must_use]
    pub fn source_ref(&self) -> SourceRef {
        let version = self.meta.version.clone();
        let (kind, location, remote_name, git_ref) = match &self.origin {
            TemplateOrigin::Embedded => (SourceKind::Embedded, None, None, version),
            TemplateOrigin::LocalDir(path) => (
                SourceKind::Directory,
                Some(path.to_string_lossy().to_string()),
                None,
                version,
            ),
            TemplateOrigin::Remote(remote) => (
                SourceKind::Remote,
                Some(remote.url.clone()),
                Some(remote.name.clone()),
                git_head_sha(&remote_cache_dir().join(&remote.name)).unwrap_or(version),
            ),
        };
        SourceRef {
            kind,
            location,
            remote_name,
            git_ref,
        }
    }
}

/// All templates by name. A team's template replaces a built-in one of the same name.
#[derive(Debug, Default)]
pub struct Catalog {
    pub entries: BTreeMap<String, CatalogEntry>,
    /// Sources that couldn't be read.
    pub warnings: Vec<String>,
}

impl Catalog {
    /// Look up a template by name; the error lists what is available.
    pub fn get(&self, name: &str) -> Result<&CatalogEntry, EspalError> {
        self.entries.get(name).ok_or_else(|| {
            let available: Vec<&str> = self.entries.keys().map(String::as_str).collect();
            EspalError::Template(TemplateError::NotFound(format!(
                "{name} (available: {})",
                available.join(", ")
            )))
        })
    }
}

/// Collect the templates from every configured source. `refresh` fetches the
/// latest version of remotes that are already cached.
pub fn load_catalog(refresh: bool) -> Result<Catalog, EspalError> {
    build_catalog(&load_espal_config(), refresh)
}

fn build_catalog(config: &EspalConfig, refresh: bool) -> Result<Catalog, EspalError> {
    let mut catalog = Catalog::default();
    let mut sources = vec![(TemplateSource::Embedded, TemplateOrigin::Embedded)];

    if let Some(dir) = &config.templates_dir {
        sources.push((
            TemplateSource::Directory(dir.clone()),
            TemplateOrigin::LocalDir(dir.clone()),
        ));
    }
    for remote in &config.remotes {
        match resolve_remote(remote, refresh) {
            Ok(local) => sources.push((
                TemplateSource::Directory(local),
                TemplateOrigin::Remote(remote.clone()),
            )),
            Err(e) => catalog
                .warnings
                .push(format!("could not resolve remote '{}': {e}", remote.name)),
        }
    }

    for (source, origin) in sources {
        match list_templates(&source) {
            Ok(metas) => {
                for meta in metas {
                    catalog.entries.insert(
                        meta.name.clone(),
                        CatalogEntry {
                            meta,
                            source: source.clone(),
                            origin: origin.clone(),
                        },
                    );
                }
            }
            Err(e) => catalog
                .warnings
                .push(format!("could not read templates from {origin}: {e}")),
        }
    }

    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_template_replaces_built_in_of_the_same_name() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join("default");
        std::fs::create_dir_all(t.join("files")).unwrap();
        std::fs::write(
            t.join("template.toml"),
            "[template]\nname = \"default\"\ndescription = \"Ours\"\nversion = \"9.0.0\"\n",
        )
        .unwrap();

        let config = EspalConfig {
            templates_dir: Some(dir.path().to_path_buf()),
            ..Default::default()
        };
        let catalog = build_catalog(&config, false).unwrap();
        let entry = catalog.get("default").unwrap();
        assert_eq!(entry.meta.description, "Ours");
        assert_eq!(entry.source_ref().kind, SourceKind::Directory);
        assert!(catalog.entries.contains_key("dabs-package"));
    }

    #[test]
    fn unknown_template_lists_what_is_available() {
        let catalog = build_catalog(&EspalConfig::default(), false).unwrap();
        let err = catalog.get("nope").unwrap_err().to_string();
        assert!(
            err.contains("nope") && err.contains("dabs-package"),
            "{err}"
        );
    }
}
