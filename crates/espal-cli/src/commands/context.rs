//! `espal context` — build and refresh the project-memory knowledge graph, and
//! explain code from its history.
//!
//! Wraps `espal_core::context_graph`: reads git history, classifies commits,
//! stitches `[[wikilink]]` edges, and writes `.context/wiki/` (per-commit nodes
//! plus INDEX.md) and `.context/USER_MANUAL.md`. The `/project-memory-engine`
//! skill drives this command and adds semantic enrichment on top.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use console::style;

use espal_core::context_graph::{
    Explanation, ExportOptions, SyncOptions, TemplateOrigin, export, sync, why,
};
use espal_core::error::EspalError;

use crate::output;

/// Longest commit message shown in full by `why`.
const MAX_BODY_LINES: usize = 20;

#[derive(Args)]
pub struct ContextArgs {
    #[command(subcommand)]
    pub cmd: ContextCommand,
}

#[derive(Subcommand)]
pub enum ContextCommand {
    /// Build or refresh the project-memory graph under `.context/wiki/`.
    Sync(SyncArgs),
    /// Explain why a file, or a line of it, is the way it is.
    Why(WhyArgs),
    /// Render the graph into mdBook-ready pages for the docs site.
    Export(ExportArgs),
}

#[derive(Args)]
pub struct SyncArgs {
    /// Repository root to analyze.
    #[arg(short, long, default_value = ".")]
    dir: String,

    /// Regenerate every node from scratch instead of only adding new commits.
    #[arg(long)]
    rebuild: bool,

    /// Only consider the most recent N commits (useful for a first run).
    #[arg(long, value_name = "N")]
    limit: Option<usize>,

    /// Include every commit. By default the [Dependency] class (releases,
    /// version bumps, CI tweaks, docs plumbing) is filtered out so the graph is
    /// code changes and major decisions only.
    #[arg(long)]
    all: bool,
}

#[derive(Args)]
pub struct WhyArgs {
    /// File to explain, with optional lines: `src/main.py`, `src/main.py:12` or
    /// `src/main.py:12-20`.
    target: String,

    /// Folder that the file path starts from.
    #[arg(short, long, default_value = ".")]
    dir: PathBuf,

    /// Most commits to show. The one that added the code is always included.
    #[arg(short = 'n', long, default_value_t = 10)]
    limit: usize,
}

#[derive(Args)]
pub struct ExportArgs {
    /// Repository root to analyze.
    #[arg(short, long, default_value = ".")]
    dir: String,

    /// Directory to write mdBook-ready pages into.
    #[arg(long, default_value = "docs/wiki")]
    out: String,

    /// SUMMARY.md to inject a navigation section into (pass "" to skip).
    #[arg(long, default_value = "docs/SUMMARY.md")]
    summary: String,

    /// Include every commit (default: [Dependency]-class filtered, matching `sync`).
    #[arg(long)]
    all: bool,
}

pub fn run(args: ContextArgs) -> Result<(), EspalError> {
    match args.cmd {
        ContextCommand::Sync(a) => run_sync(a),
        ContextCommand::Why(a) => run_why(&a),
        ContextCommand::Export(a) => run_export(a),
    }
}

fn run_why(args: &WhyArgs) -> Result<(), EspalError> {
    let (path, lines) = parse_target(&args.target);
    let found = why(&args.dir, Path::new(path), lines, args.limit)?;
    print!("{}", explain(&found));
    Ok(())
}

/// Split `file:12` or `file:12-20` into the file and its lines.
fn parse_target(target: &str) -> (&str, Option<(usize, usize)>) {
    let lines = target.rsplit_once(':').and_then(|(path, lines)| {
        let (first, last) = lines.split_once('-').unwrap_or((lines, lines));
        Some((path, (first.parse().ok()?, last.parse().ok()?)))
    });
    match lines {
        Some((path, range)) => (path, Some(range)),
        None => (target, None),
    }
}

/// An explanation as text, for people and for agents over MCP.
pub fn explain(found: &Explanation) -> String {
    let mut text = found.path.clone();
    match found.lines {
        Some((first, last)) if first == last => _ = write!(text, ", line {first}"),
        Some((first, last)) => _ = write!(text, ", lines {first}-{last}"),
        None => {}
    }
    text.push_str("\n\n");

    if found.uncommitted {
        text.push_str(if found.changes.is_empty() {
            "Not committed yet, so there is no history.\n"
        } else if found.lines.is_some() {
            "Some of these lines aren't committed yet. This is the history of the rest.\n\n"
        } else {
            "It has changes that aren't committed yet.\n\n"
        });
    }
    match &found.template {
        Some(TemplateOrigin::Unchanged(name)) => {
            let what = if found.lines.is_some() {
                "These lines are"
            } else {
                "This file is"
            };
            _ = writeln!(
                text,
                "{what} exactly what the {name} template wrote, so the reason may be in the \
                 template and not in this history.\n"
            );
        }
        Some(TemplateOrigin::Edited(name)) => {
            _ = writeln!(
                text,
                "The {name} template wrote this file, and the project has changed it since.\n"
            );
        }
        None => {}
    }

    let hidden = found.total_changes - found.changes.len();
    for (i, change) in found.changes.iter().enumerate() {
        if hidden > 0 && i + 1 == found.changes.len() {
            _ = writeln!(text, "... {hidden} more, use --limit to see them ...\n");
        }
        _ = writeln!(
            text,
            "{} {}  {}\n    {}",
            change.short_sha, change.date, change.subject, change.author
        );
        let body: Vec<&str> = change.body.lines().collect();
        for line in body.iter().take(MAX_BODY_LINES) {
            _ = writeln!(text, "{}", format!("    {line}").trim_end());
        }
        if body.len() > MAX_BODY_LINES {
            _ = writeln!(text, "    ... git show {} has the rest", change.short_sha);
        }
        if let Some(note) = &change.note {
            _ = writeln!(text, "    Note: {note}");
        }
        text.push('\n');
    }

    if !found.related.is_empty() {
        text.push_str("Often changes together with:\n");
        for (file, count) in &found.related {
            _ = writeln!(text, "  {file} ({count} commits)");
        }
        text.push('\n');
    }
    if found.shallow {
        text.push_str(
            "This clone has only part of the history. Run `git fetch --unshallow` for the rest.\n",
        );
    }
    text.truncate(text.trim_end().len());
    text.push('\n');
    text
}

fn run_export(args: ExportArgs) -> Result<(), EspalError> {
    let root = PathBuf::from(&args.dir);
    let summary_path = if args.summary.is_empty() {
        None
    } else {
        Some(root.join(&args.summary))
    };
    let opts = ExportOptions {
        out_dir: root.join(&args.out),
        summary_path,
        include_all: args.all,
    };

    println!("\n{}\n", style("espal context export").bold());

    let report = export(&root, &opts)?;

    println!(
        "{} {} page{} → {}",
        style("✓").green().bold(),
        report.pages_written,
        if report.pages_written == 1 { "" } else { "s" },
        style(report.out_dir.display()).cyan()
    );
    if report.summary_updated {
        output::print_dim(&format!("  updated {}", args.summary));
    }
    Ok(())
}

fn run_sync(args: SyncArgs) -> Result<(), EspalError> {
    let root = PathBuf::from(&args.dir);
    let opts = SyncOptions {
        rebuild: args.rebuild,
        limit: args.limit,
        include_all: args.all,
    };

    println!(
        "\n{} {}\n",
        style("espal context sync").bold(),
        style(if args.rebuild {
            "(full rebuild)"
        } else {
            "(incremental)"
        })
        .dim()
    );

    let report = sync(&root, &opts)?;

    // Per-area breakdown.
    for (area, count) in &report.area_counts {
        println!(
            "  {} {} {}",
            style("•").cyan(),
            style(format!("{count:>3}")).bold(),
            area.name
        );
    }

    println!(
        "\n{} {} node{} ({} new), index at {}",
        style("✓").green().bold(),
        report.nodes_total,
        if report.nodes_total == 1 { "" } else { "s" },
        report.nodes_written,
        style(report.index_path.display()).cyan()
    );

    if report.manual_written {
        output::print_dim(&format!("  wrote {}", report.manual_path.display()));
    }
    if report.nodes_total == 0 {
        output::print_warning(
            "No commits found. Is this a git repository with history? Try without --limit.",
        );
    } else {
        output::print_dim(
            "  Open .context/wiki/ in Obsidian/Logseq/VS Code-Foam to explore the graph.",
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_can_name_lines() {
        assert_eq!(parse_target("a/b.py"), ("a/b.py", None));
        assert_eq!(parse_target("a/b.py:3"), ("a/b.py", Some((3, 3))));
        assert_eq!(parse_target("a/b.py:3-9"), ("a/b.py", Some((3, 9))));
        assert_eq!(parse_target(r"C:\x\b.py"), (r"C:\x\b.py", None));
    }
}
