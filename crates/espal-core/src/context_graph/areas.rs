//! The parts of a codebase that project memory groups commits by.
//!
//! They come from `[[context.areas]]` in `espal.toml`, or are worked out from the
//! repository's folders when there are none.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::RawCommit;

/// Most folders listed as their own area. The rest go to "Other code".
const MAX_CODE_AREAS: usize = 12;

const OTHER: &str = "Other code";
const TESTS: &str = "Tests";
const SETUP: &str = "Project setup";
const DOCS: &str = "Docs";
const TOOLING: &str = "CI and tooling";
const REMOVED: &str = "Removed code";

/// Legible on both light and dark pages.
const COLORS: [&str; 12] = [
    "#e6194b", "#3cb44b", "#4363d8", "#f58231", "#911eb4", "#22b8cf", "#f032e6", "#9a6324",
    "#808000", "#469990", "#c2255c", "#5c7cfa",
];

/// `[context]` in `espal.toml`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContextConfig {
    #[serde(default)]
    pub areas: Vec<AreaConfig>,
}

/// One `[[context.areas]]` entry.
#[derive(Debug, Clone, Deserialize)]
pub struct AreaConfig {
    pub name: String,
    /// Files and folders in this area. The most specific match wins, and `"."`
    /// matches everything.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Commit scopes that put a commit here, such as `mcp` in `feat(mcp): ...`.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Supporting files, such as docs and CI. A commit is filed here only if it
    /// changes nothing else, and is faded in the graph.
    #[serde(default)]
    pub background: bool,
}

/// A part of the codebase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    pub name: String,
    /// Color in the graph view, as `#rrggbb`.
    pub color: &'static str,
    pub background: bool,
}

/// Every area of a repository, in reading order, and the rules for filing commits.
#[derive(Debug, Clone)]
pub struct Areas {
    list: Vec<Area>,
    rules: Rules,
}

#[derive(Debug, Clone)]
enum Rules {
    Configured(Vec<AreaConfig>),
    Detected(Layout),
}

impl Areas {
    /// The configured areas, or ones detected from the `tracked` files.
    #[must_use]
    pub fn new(config: &ContextConfig, commits: &[RawCommit], tracked: &[String]) -> Areas {
        if config.areas.is_empty() {
            Areas::detect(commits, tracked)
        } else {
            Areas::configured(&config.areas)
        }
    }

    fn configured(areas: &[AreaConfig]) -> Areas {
        let mut names: Vec<(String, bool)> = areas
            .iter()
            .map(|a| (a.name.clone(), a.background))
            .collect();
        if !names.iter().any(|(name, _)| name == OTHER) {
            names.push((OTHER.to_string(), false));
        }
        Areas {
            list: build_list(names),
            rules: Rules::Configured(areas.to_vec()),
        }
    }

    fn detect(commits: &[RawCommit], tracked: &[String]) -> Areas {
        let layout = Layout::new(tracked);
        let mut commits_per_area: BTreeMap<String, usize> = BTreeMap::new();
        for commit in commits {
            let touched: BTreeSet<String> = commit.files.iter().map(|f| layout.area(f)).collect();
            for name in touched {
                *commits_per_area.entry(name).or_default() += 1;
            }
        }
        let mut code: Vec<(String, usize)> = commits_per_area
            .into_iter()
            .filter(|(name, _)| !is_fixed(name))
            .collect();
        code.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        code.truncate(MAX_CODE_AREAS);

        let names = code
            .into_iter()
            .map(|(name, _)| (name, false))
            .chain([(OTHER.to_string(), false)])
            .chain([TESTS, SETUP, DOCS, TOOLING, REMOVED].map(|name| (name.to_string(), true)))
            .collect();
        Areas {
            list: build_list(names),
            rules: Rules::Detected(layout),
        }
    }

    /// All areas, in reading order.
    #[must_use]
    pub fn all(&self) -> &[Area] {
        &self.list
    }

    /// The area for a commit: the one its scope names, else the one most of its
    /// files are in. Supporting files count only when there's nothing else.
    #[must_use]
    pub fn of_commit(&self, scope: Option<&str>, files: &[String]) -> Area {
        if let Some(i) = scope.and_then(|s| self.of_scope(s)) {
            return self.list[i].clone();
        }
        let mut counts = vec![0usize; self.list.len()];
        for file in files {
            counts[self.of_path(file)] += 1;
        }
        let busiest = |background: bool| {
            (0..self.list.len())
                .filter(|&i| self.list[i].background == background && counts[i] > 0)
                .min_by_key(|&i| (std::cmp::Reverse(counts[i]), i))
        };
        let i = busiest(false)
            .or_else(|| busiest(true))
            .unwrap_or_else(|| self.index(OTHER));
        self.list[i].clone()
    }

    fn of_path(&self, path: &str) -> usize {
        match &self.rules {
            Rules::Configured(areas) => areas
                .iter()
                .enumerate()
                .filter_map(|(i, a)| {
                    let best = a.paths.iter().filter_map(|p| match_len(p, path)).max()?;
                    Some((best, std::cmp::Reverse(i)))
                })
                .max()
                .map_or_else(|| self.index(OTHER), |(_, i)| i.0),
            Rules::Detected(layout) => self.index(&layout.area(path)),
        }
    }

    fn of_scope(&self, scope: &str) -> Option<usize> {
        let scope = normalize(scope);
        match &self.rules {
            Rules::Configured(areas) => areas
                .iter()
                .position(|a| a.scopes.iter().any(|s| normalize(s) == scope)),
            Rules::Detected(_) => {
                let fixed = match scope.as_str() {
                    "docs" => Some(DOCS),
                    "ci" | "release" | "build" | "devcontainer" => Some(TOOLING),
                    "deps" => Some(SETUP),
                    "test" | "tests" => Some(TESTS),
                    _ => None,
                };
                fixed.map(|name| self.index(name)).or_else(|| {
                    self.list.iter().position(|a| {
                        !is_fixed(&a.name)
                            && a.name
                                .trim_end_matches('/')
                                .rsplit('/')
                                .next()
                                .is_some_and(|folder| normalize(folder) == scope)
                    })
                })
            }
        }
    }

    /// Position of the area called `name`, or of the catch-all.
    fn index(&self, name: &str) -> usize {
        let find = |n: &str| self.list.iter().position(|a| a.name == n);
        find(name).or_else(|| find(OTHER)).unwrap_or(0)
    }
}

fn build_list(names: Vec<(String, bool)>) -> Vec<Area> {
    names
        .into_iter()
        .zip(COLORS.iter().cycle())
        .map(|((name, background), color)| Area {
            name,
            color,
            background,
        })
        .collect()
}

fn is_fixed(name: &str) -> bool {
    [OTHER, TESTS, SETUP, DOCS, TOOLING, REMOVED].contains(&name)
}

fn normalize(name: &str) -> String {
    name.to_ascii_lowercase().replace('_', "-")
}

/// How much of `path` the configured `rule` matches, or `None`.
fn match_len(rule: &str, path: &str) -> Option<usize> {
    let rule = rule.trim_start_matches("./").trim_end_matches('/');
    if rule == "." || rule.is_empty() {
        return Some(0);
    }
    let rest = path.strip_prefix(rule)?;
    (rest.is_empty() || rest.starts_with('/')).then_some(rule.len())
}

/// The folders in a repository today.
#[derive(Debug, Clone)]
struct Layout {
    /// Each folder's direct subfolders.
    children: BTreeMap<String, BTreeSet<String>>,
    /// Every area that has a file today.
    current: BTreeSet<String>,
}

impl Layout {
    fn new(tracked: &[String]) -> Layout {
        let mut layout = Layout {
            children: BTreeMap::new(),
            current: BTreeSet::new(),
        };
        for file in tracked {
            let folders = folders(file);
            for depth in 0..folders.len() {
                layout
                    .children
                    .entry(folders[..depth].join("/"))
                    .or_default()
                    .insert(folders[depth].to_string());
            }
        }
        layout.current = tracked.iter().map(|f| layout.name(f)).collect();
        layout
    }

    fn area(&self, path: &str) -> String {
        let name = self.name(path);
        if is_fixed(&name) || self.current.contains(&name) {
            name
        } else {
            REMOVED.to_string()
        }
    }

    fn name(&self, path: &str) -> String {
        let folders = folders(path);
        let Some(first) = folders.first() else {
            let lower = path.to_ascii_lowercase();
            let is_doc = [".md", ".rst", ".txt"].iter().any(|e| lower.ends_with(e))
                || lower.starts_with("license");
            let is_requirements = lower.starts_with("requirements");
            return if is_doc && !is_requirements {
                DOCS
            } else {
                SETUP
            }
            .to_string();
        };
        match *first {
            "docs" | "doc" | "documentation" | ".context" => return DOCS.to_string(),
            "tests" | "test" | "e2e" => return TESTS.to_string(),
            "scripts" | "tools" | "ci" => return TOOLING.to_string(),
            f if f.starts_with('.') => return TOOLING.to_string(),
            _ => {}
        }
        // Step into folders that only hold other code, such as `src/`, and into a
        // lone package, so that `src/shop/orders/` is an area rather than `src/`.
        let mut depth = 0;
        while depth + 1 < folders.len() {
            let parent = folders[..depth].join("/");
            let holds_code = is_container(folders[depth])
                || (depth > 0
                    && is_container(folders[depth - 1])
                    && self.children.get(&parent).is_some_and(|c| c.len() == 1));
            if !holds_code {
                break;
            }
            depth += 1;
        }
        format!("{}/", folders[..=depth].join("/"))
    }
}

fn is_container(folder: &str) -> bool {
    matches!(
        folder,
        "src" | "lib" | "libs" | "crates" | "packages" | "apps"
    )
}

fn folders(path: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    fn commit(files: &[&str]) -> RawCommit {
        RawCommit {
            sha: String::new(),
            short_sha: String::new(),
            author: String::new(),
            date: String::new(),
            subject: String::new(),
            body: String::new(),
            files: strings(files),
        }
    }

    fn detected(files: &[&str]) -> Areas {
        Areas::new(&ContextConfig::default(), &[commit(files)], &strings(files))
    }

    #[test]
    fn a_single_package_is_split_into_its_folders() {
        let areas = detected(&[
            "src/shop/orders/load.py",
            "src/shop/main.py",
            "resources/job.yml",
            "tests/test_main.py",
            "pyproject.toml",
            "requirements.txt",
            "README.md",
            ".github/workflows/ci.yml",
        ]);
        let of = |file: &str| areas.of_commit(None, &strings(&[file])).name;
        assert_eq!(of("src/shop/orders/load.py"), "src/shop/orders/");
        assert_eq!(of("src/shop/main.py"), "src/shop/");
        assert_eq!(of("resources/job.yml"), "resources/");
        assert_eq!(of("tests/test_main.py"), TESTS);
        assert_eq!(of("pyproject.toml"), SETUP);
        assert_eq!(of("requirements.txt"), SETUP);
        assert_eq!(of("README.md"), DOCS);
        assert_eq!(of(".github/workflows/ci.yml"), TOOLING);
        assert_eq!(of("old/thing.py"), REMOVED);
    }

    #[test]
    fn several_packages_are_an_area_each() {
        let areas = detected(&["packages/api/src/a.ts", "packages/web/src/b.ts"]);
        let of = |file: &str| areas.of_commit(None, &strings(&[file])).name;
        assert_eq!(of("packages/api/src/a.ts"), "packages/api/");
        assert_eq!(of("packages/web/src/b.ts"), "packages/web/");
    }

    #[test]
    fn code_wins_over_supporting_files() {
        let areas = detected(&["src/a/x.py", "src/b/y.py", "docs/a.md", "docs/b.md"]);
        let files = strings(&["docs/a.md", "docs/b.md", "src/b/y.py"]);
        assert_eq!(areas.of_commit(None, &files).name, "src/b/");
        assert_eq!(areas.of_commit(Some("a"), &files).name, "src/a/");
        assert_eq!(areas.of_commit(Some("unknown"), &files).name, "src/b/");
        assert_eq!(areas.of_commit(None, &files[..2]).name, DOCS);
    }

    #[test]
    fn many_folders_are_capped() {
        let files: Vec<String> = (0..40).map(|i| format!("f{i}/x.py")).collect();
        let refs: Vec<&str> = files.iter().map(String::as_str).collect();
        let areas = detected(&refs);
        assert_eq!(areas.all().len(), MAX_CODE_AREAS + 6);
        assert!(
            refs.iter()
                .any(|f| areas.of_commit(None, &strings(&[f])).name == OTHER)
        );
    }

    #[test]
    fn configured_areas_use_the_most_specific_path() {
        let config: ContextConfig = toml::from_str(
            r#"
            [[areas]]
            name = "Core"
            paths = ["."]

            [[areas]]
            name = "Ingest"
            paths = ["src/ingest/", "src/load.py"]
            scopes = ["ingest"]

            [[areas]]
            name = "Docs"
            paths = ["docs"]
            background = true
            "#,
        )
        .unwrap();
        let areas = Areas::new(&config, &[], &[]);
        let of = |file: &str| areas.of_commit(None, &strings(&[file])).name;
        assert_eq!(of("src/ingest/a.py"), "Ingest");
        assert_eq!(of("src/load.py"), "Ingest");
        assert_eq!(of("src/ingest_old/a.py"), "Core");
        assert_eq!(of("docs/a.md"), "Docs");
        assert_eq!(
            areas.of_commit(Some("ingest"), &strings(&["x.py"])).name,
            "Ingest"
        );
        assert_eq!(
            areas
                .of_commit(None, &strings(&["docs/a.md", "docs/b.md", "x.py"]))
                .name,
            "Core"
        );
    }
}
