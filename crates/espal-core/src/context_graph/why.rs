//! Why is this code here? The recorded history behind a file or a few of its lines.
//!
//! Reads git directly, so it needs no synced graph and is never out of date.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::error::{ContextError, EspalError};
use crate::update::{load_baseline, load_state_manifest};

use super::git::{self, RawCommit};
use super::render::clean_body;

/// Commits read when looking for files that change together.
const MAX_RELATED_COMMITS: usize = 200;
/// Bigger commits, such as imports and reformatting, link unrelated files.
const MAX_COMMIT_FILES: usize = 25;
const MAX_RELATED_FILES: usize = 5;

/// What's known about a file, or some of its lines.
#[derive(Debug)]
pub struct Explanation {
    /// Path from the repository root.
    pub path: String,
    /// First and last line asked about.
    pub lines: Option<(usize, usize)>,
    /// The commits that shaped it, newest first.
    pub changes: Vec<Change>,
    /// How many commits were found, which can be more than `changes` holds.
    pub total_changes: usize,
    /// Some of it hasn't been committed yet.
    pub uncommitted: bool,
    /// The clone doesn't have the full history.
    pub shallow: bool,
    pub template: Option<TemplateOrigin>,
    /// Files that often change in the same commit, with how often. Only for whole files.
    pub related: Vec<(String, usize)>,
}

/// One commit that changed the code.
#[derive(Debug)]
pub struct Change {
    pub short_sha: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    /// The rest of the message, without tool footers.
    pub body: String,
    /// The project-memory note about this commit, if there is one.
    pub note: Option<String>,
}

/// How the code relates to the template the project came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateOrigin {
    /// Exactly what the named template wrote.
    Unchanged(String),
    /// The named template wrote the file, and the project has changed it.
    Edited(String),
}

/// Explain `path`, or lines `lines.0` to `lines.1` of it. `path` is absolute, or
/// relative to `dir`. `limit` caps how many commits are described; the first one,
/// which added the code, is always kept.
pub fn why(
    dir: &Path,
    path: &Path,
    lines: Option<(usize, usize)>,
    limit: usize,
) -> Result<Explanation, EspalError> {
    git::ensure_repo(dir)?;
    let root = git::toplevel(dir)?;
    let absolute = normalize(&absolute(dir)?.join(path));
    let relative = absolute
        .strip_prefix(&root)
        .map_err(|_| ContextError::OutsideRepo(path.display().to_string()))?
        .to_path_buf();
    let shown = relative.to_string_lossy().replace('\\', "/");
    if let Some((first, last)) = lines
        && (first == 0 || last < first)
    {
        return Err(ContextError::BadLines(first, last).into());
    }

    let diff = git::diff_from_head(&root, &shown)?;
    let mut uncommitted = !diff.is_empty();
    let commits = match lines {
        None => git::file_history(&root, &shown)?,
        Some(range) => {
            let (committed, all) = committed_lines(&diff, range);
            uncommitted = !all;
            match committed {
                Some((first, last)) => git::line_history(&root, &shown, first, last)?,
                None => Vec::new(),
            }
        }
    };
    if commits.is_empty() && !uncommitted {
        return Err(ContextError::NoHistory(shown).into());
    }

    let related = if lines.is_none() {
        related_files(&root, &shown, &commits)?
    } else {
        Vec::new()
    };
    let total_changes = commits.len();
    let notes = git_notes(&root);
    let limit = limit.max(1);
    let changes = commits
        .into_iter()
        .enumerate()
        .filter(|(i, _)| *i < limit - 1 || *i == total_changes - 1 || total_changes <= limit)
        .map(|(_, c)| describe(c, &notes))
        .collect();

    Ok(Explanation {
        template: template_origin(&root, &relative, lines),
        path: shown,
        lines,
        changes,
        total_changes,
        uncommitted,
        shallow: git::is_shallow(&root)?,
        related,
    })
}

fn describe(commit: RawCommit, notes: &BTreeMap<String, String>) -> Change {
    Change {
        note: notes.get(&commit.short_sha).cloned(),
        body: clean_body(&commit.body),
        short_sha: commit.short_sha,
        author: commit.author,
        date: commit.date,
        subject: commit.subject,
    }
}

/// Project-memory notes by commit, as paths from the repository root.
fn git_notes(root: &Path) -> BTreeMap<String, String> {
    let Ok(entries) = std::fs::read_dir(root.join(".context/wiki")) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (sha, _) = name.split_once('-')?;
            Some((sha.to_string(), format!(".context/wiki/{name}")))
        })
        .collect()
}

/// Files that changed in at least two of the same commits, most often first.
fn related_files(
    root: &Path,
    path: &str,
    commits: &[RawCommit],
) -> Result<Vec<(String, usize)>, EspalError> {
    let shas: Vec<&str> = commits
        .iter()
        .take(MAX_RELATED_COMMITS)
        .map(|c| c.sha.as_str())
        .collect();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for files in git::changed_files(root, &shas)? {
        if files.len() > MAX_COMMIT_FILES {
            continue;
        }
        for file in files {
            if file != path && !super::is_noise(&file) && root.join(&file).exists() {
                *counts.entry(file).or_default() += 1;
            }
        }
    }
    let mut related: Vec<(String, usize)> = counts.into_iter().filter(|(_, n)| *n > 1).collect();
    related.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    related.truncate(MAX_RELATED_FILES);
    Ok(related)
}

/// Compare the code with what the template wrote. `None` when the template had
/// nothing to do with it, or that can't be told.
fn template_origin(
    root: &Path,
    relative: &Path,
    lines: Option<(usize, usize)>,
) -> Option<TemplateOrigin> {
    let file = root.join(relative);
    let project = file
        .ancestors()
        .skip(1)
        .take_while(|d| d.starts_with(root))
        .find(|d| d.join(".espal").is_dir())?;
    let baseline = load_baseline(project).ok()??;
    let written = baseline.files.get(file.strip_prefix(project).ok()?)?;
    let name = load_state_manifest(project).ok()?.template.name;
    let current = std::fs::read_to_string(&file).ok()?;

    let Some((first, last)) = lines else {
        return Some(if current == *written {
            TemplateOrigin::Unchanged(name)
        } else {
            TemplateOrigin::Edited(name)
        });
    };
    let wanted: Vec<&str> = current
        .lines()
        .skip(first - 1)
        .take(last - first + 1)
        .collect();
    // Too little text, such as a lone bracket, would match by chance.
    let letters = wanted
        .concat()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .count();
    let template_lines: Vec<&str> = written.lines().collect();
    (letters >= 4
        && template_lines
            .windows(wanted.len())
            .any(|w| w == wanted.as_slice()))
    .then_some(TemplateOrigin::Unchanged(name))
}

/// Translate line numbers in the working file to the last commit. Returns the
/// committed lines among them, and whether that's all of them.
fn committed_lines(diff: &str, (first, last): (usize, usize)) -> (Option<(usize, usize)>, bool) {
    let hunks: Vec<[usize; 4]> = diff.lines().filter_map(parse_hunk).collect();
    let to_committed = |line: usize| {
        let mut shift = 0isize;
        for &[_, old_count, new_start, new_count] in &hunks {
            // With no new lines, the hunk sits after line `new_start`.
            let start = if new_count == 0 {
                new_start + 1
            } else {
                new_start
            };
            if line < start {
                break;
            }
            if line < start + new_count {
                return None;
            }
            shift += old_count.cast_signed() - new_count.cast_signed();
        }
        line.checked_add_signed(shift)
    };
    let committed: Vec<usize> = (first..=last).filter_map(to_committed).collect();
    let range = committed.first().copied().zip(committed.last().copied());
    (range, committed.len() == last - first + 1)
}

/// `@@ -old_start,old_count +new_start,new_count @@`
fn parse_hunk(line: &str) -> Option<[usize; 4]> {
    let mut parts = line.strip_prefix("@@ ")?.split(' ');
    let side = |part: &str, sign: char| {
        let part = part.strip_prefix(sign)?;
        let (start, count) = part.split_once(',').unwrap_or((part, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    let (old_start, old_count) = side(parts.next()?, '-')?;
    let (new_start, new_count) = side(parts.next()?, '+')?;
    Some([old_start, old_count, new_start, new_count])
}

fn absolute(dir: &Path) -> Result<PathBuf, EspalError> {
    dir.canonicalize().map_err(|source| EspalError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

/// Resolve `.` and `..` without touching the disk, so that deleted files work too.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_numbers_are_translated_past_local_edits() {
        // Two lines added after line 1, and old line 5 removed.
        let diff = "@@ -1,0 +2,2 @@\n+a\n+b\n@@ -5 +6,0 @@\n-c\n";
        assert_eq!(committed_lines(diff, (1, 1)), (Some((1, 1)), true));
        assert_eq!(committed_lines(diff, (2, 3)), (None, false));
        assert_eq!(committed_lines(diff, (3, 4)), (Some((2, 2)), false));
        assert_eq!(committed_lines(diff, (6, 6)), (Some((4, 4)), true));
        assert_eq!(committed_lines(diff, (7, 8)), (Some((6, 7)), true));
        assert_eq!(committed_lines("", (3, 9)), (Some((3, 9)), true));
    }

    #[test]
    fn paths_are_normalized_without_the_disk() {
        assert_eq!(normalize(Path::new("/a/./b/../c.py")), Path::new("/a/c.py"));
    }
}
