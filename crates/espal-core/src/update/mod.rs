//! `espal update` — re-apply template changes to an already-generated project.
//!
//! State lives in a project-local `.espal/` directory (analogous to `.git/`):
//!
//! ```text
//! .espal/                  # all of it is committed
//! ├── manifest.toml      # template source, ref, answers — update-critical state
//! ├── history.toml       # append-only log of past updates
//! └── baseline.json      # rendered tree at the recorded ref (merge base)
//! ```

pub mod baseline;
pub mod manifest;
pub mod merge;
pub mod plan;
pub mod remote;
pub mod report;

pub use baseline::{OldBaseline, ResolvedTemplate, load_old_baseline, resolve_new_template};
pub use merge::{FileAction, FileChange, merge_trees};
pub use plan::{
    UpdatePlan, apply_update, plan_update, save_recovered_baseline, uncommitted_changes,
};
pub use report::UpdateReport;

pub use manifest::{
    HistoryEntry, SCHEMA_VERSION, SourceKind, SourceRef, StateManifest, TemplateState, UpdateHooks,
    append_history, baseline_path, build_state_manifest, load_baseline, load_history,
    load_legacy_baseline, load_state_manifest, record_project_state, save_state_manifest,
    typed_answers, write_baseline, write_project_state,
};
