//! `dex update` — re-apply template changes to an already-generated project.
//!
//! State lives in a project-local `.dex/` directory (analogous to `.git/`):
//!
//! ```text
//! .dex/                  # all of it is committed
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
pub use plan::{UpdatePlan, apply_update, plan_update, save_recovered_baseline};
pub use report::UpdateReport;

pub use manifest::{
    HistoryEntry, SCHEMA_VERSION, SourceKind, SourceRef, StateManifest, TemplateState, UpdateHooks,
    append_history, build_state_manifest, load_baseline, load_history, load_legacy_baseline,
    load_state_manifest, record_project_state, save_state_manifest, typed_answers, write_baseline,
    write_project_state,
};
