//! `espal mcp serve` — MCP server (JSON-RPC 2.0 over stdin/stdout).
//!
//! Lets coding agents do what the CLI does, through the same core functions:
//! find a template, create a project, bring in template changes, add a feature.
//!
//! Two rules keep the user in charge:
//! - Nothing here runs a project's commands. Tasks and template hooks are
//!   reported as text, so the agent has to run them in a shell, where its own
//!   permission prompt shows the user the real command.
//! - Nothing is overwritten by surprise: existing files, uncommitted changes and
//!   invalid values are errors that say how to proceed.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use espal_core::config::{load_project_config, load_standards, record_trait};
use espal_core::error::ConfigError;
use espal_core::template::answers::{
    AnswerSources, ResolvedAnswers, resolve_answers, slugify_project_name, toml_val_to_minijinja,
};
use espal_core::template::load_catalog;
use espal_core::template::variables::{VariableSpec, VariableType};
use espal_core::update::{
    StateManifest, UpdatePlan, apply_update, load_state_manifest, plan_update,
    resolve_new_template, save_recovered_baseline, uncommitted_changes,
};
use espal_core::{
    EspalError, apply_trait, create_project, existing_files, list_traits, load_trait, plan_trait,
    why,
};

use crate::commands::context::explain;
use crate::commands::init::{render_on_success, resolve_install_targets};
use crate::commands::skills::install_template_skills;

/// Protocol versions this server speaks, newest first.
const PROTOCOL_VERSIONS: [&str; 2] = ["2025-06-18", "2024-11-05"];

/// Longest diff text returned by `preview_update`. Clients cap tool output, and
/// a cut-off reply would lose the summary too.
const MAX_DIFF_CHARS: usize = 20_000;

const INSTRUCTIONS: &str = "Espalier creates projects from templates and keeps them up to date. \
Prefer a template over writing project files by hand: call list_templates, then \
get_template_variables, then scaffold_project. Ask the user about values you can't work out. \
In a project with an espal.toml, call get_project first. To bring in template changes, call \
preview_update, show the user, then apply_update. Before changing code that looks odd, call \
explain_code to find out why it is there.";

pub fn serve() -> Result<(), EspalError> {
    // Fetching a private template repo must fail, not wait for a password on a
    // terminal the client is using.
    // SAFETY: no other thread has been started yet.
    unsafe { std::env::set_var("GIT_TERMINAL_PROMPT", "0") };

    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle_message(&msg),
            Err(e) => Some(error_response(
                &Value::Null,
                -32700,
                &format!("Parse error: {e}"),
            )),
        };
        if let Some(response) = response {
            writeln!(out, "{response}").ok();
            out.flush().ok();
        }
    }

    Ok(())
}

/// Handle one message. Notifications have no id and get no response.
fn handle_message(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?;
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_default();

    let result = match method {
        "initialize" => initialize(&params),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => match call_tool(&params) {
            Ok(result) => result,
            Err(message) => return Some(error_response(id, -32602, &message)),
        },
        "ping" => json!({}),
        _ => {
            return Some(error_response(
                id,
                -32601,
                &format!("Method not found: {method}"),
            ));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn error_response(id: &Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn initialize(params: &Value) -> Value {
    // Versions are dates, so the newest one the client can handle is the newest
    // that isn't later than the one it asked for.
    let asked = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let version = PROTOCOL_VERSIONS
        .into_iter()
        .find(|v| *v <= asked)
        .unwrap_or("2024-11-05");

    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "espal", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS
    })
}

// --- Tool list ---

fn tools() -> Value {
    let project_dir = json!({
        "type": "string",
        "description": "Project folder, the one with espal.toml. Use an absolute path."
    });
    let new_dir = json!({
        "type": "string",
        "description": "Folder to create the project in. Use an absolute path. Created if it does not exist."
    });
    let overwrite = json!({
        "type": "boolean",
        "description": "Replace files that already exist. Default false: the call fails and lists them. Ask the user first."
    });
    let git_ref = json!({
        "type": "string",
        "description": "Template tag or commit to update to. Default: the latest."
    });
    let update_variables = json!({
        "type": "object",
        "description": "Values for variables the template has added since the project was created."
    });
    // Reads only; writes new content; can change or replace the user's files.
    let reads = json!({ "readOnlyHint": true });
    let adds = json!({ "readOnlyHint": false, "destructiveHint": false });
    let changes = json!({ "readOnlyHint": false, "destructiveHint": true });

    json!([
        {
            "name": "list_templates",
            "description": "List the available project templates: the user's team templates and the built-in ones.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": reads
        },
        {
            "name": "get_template_variables",
            "description": "Show a template's variables: type, choices, default and which are required. Call this before scaffold_project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "template": { "type": "string", "description": "Template name from list_templates" }
                },
                "required": ["template"]
            },
            "annotations": reads
        },
        {
            "name": "scaffold_project",
            "description": "Create a new project from a template. The result lists the defaults that were used, so the user can check them, and any commands to run next.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "template": { "type": "string", "description": "Template name from list_templates" },
                    "dir": new_dir,
                    "variables": {
                        "type": "object",
                        "description": "Variable values by name, from get_template_variables. Anything left out uses the user's saved standards, then the template's default."
                    },
                    "overwrite": overwrite
                },
                "required": ["template", "dir"]
            },
            "annotations": changes
        },
        {
            "name": "scaffold_agent",
            "description": "Create a new AI agent project, with AGENTS.md, MCP config, planner and reviewer stubs, an eval suite, and skills for coding agents.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sdk": {
                        "type": "string",
                        "enum": ["anthropic", "openai", "baml", "pydantic-ai", "langgraph"],
                        "description": "SDK / framework for the agent. anthropic = Anthropic SDK (claude-*), openai = OpenAI SDK (gpt-* or any OpenAI-compatible endpoint), baml = BAML typed functions (provider-agnostic), pydantic-ai = Pydantic AI (provider-agnostic, typed outputs), langgraph = LangGraph on Databricks Agent Bricks (template agent-bricks; no decision layer)."
                    },
                    "runtime": {
                        "type": "string",
                        "enum": ["standard", "durable"],
                        "description": "Optional. 'durable' scaffolds agent-dbos (DBOS checkpointed model/tool steps, human-in-the-loop approval); requires sdk anthropic, openai or pydantic-ai. Default 'standard'."
                    },
                    "dir": new_dir,
                    "variables": {
                        "type": "object",
                        "description": "Variable values by name; description is required. Set decision_backend to 'jev' (TypeSafe Jev, escalating unsure answers to the LLM) or 'llm' (Jev-like, on the agent's own model) to add a typed decision layer; default 'none'. Call get_template_variables with template='agent-<sdk>' (or 'agent-dbos') to see the full list."
                    },
                    "overwrite": overwrite
                },
                "required": ["sdk", "dir"]
            },
            "annotations": changes
        },
        {
            "name": "get_project",
            "description": "Describe an Espalier project: its template and version, the features added to it, and its tasks with the commands they run.",
            "inputSchema": {
                "type": "object",
                "properties": { "dir": project_dir },
                "required": ["dir"]
            },
            "annotations": reads
        },
        {
            "name": "preview_update",
            "description": "Show what bringing in the latest template changes would do to a project, with diffs. Writes nothing to the project. Show the user before calling apply_update.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": project_dir,
                    "ref": git_ref,
                    "variables": update_variables
                },
                "required": ["dir"]
            },
            "annotations": reads
        },
        {
            "name": "apply_update",
            "description": "Bring template changes into a project, keeping local edits. Overlapping edits are written as git conflict markers and listed for you to resolve. Fails if the project has uncommitted changes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": project_dir,
                    "ref": git_ref,
                    "variables": update_variables,
                    "allow_uncommitted": {
                        "type": "boolean",
                        "description": "Update even though there are uncommitted changes, which makes the update hard to undo. Default false. Ask the user first."
                    }
                },
                "required": ["dir"]
            },
            "annotations": changes
        },
        {
            "name": "list_traits",
            "description": "List the features that can be added to an existing project, such as CI, Docker and scheduled updates, with their variables.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": reads
        },
        {
            "name": "add_trait",
            "description": "Add a feature from list_traits to an existing project. Set preview to see the files first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": project_dir,
                    "trait": { "type": "string", "description": "Name from list_traits" },
                    "variables": { "type": "object", "description": "Variable values by name. Anything left out uses its default." },
                    "preview": { "type": "boolean", "description": "Only show what would be written. Default false." }
                },
                "required": ["dir", "trait"]
            },
            "annotations": adds
        },
        {
            "name": "explain_code",
            "description": "Find out why a file, or lines of it, are the way they are: the commits behind them with their reasons, whether the project's template wrote them, and which files usually change with them. Works in any git repository. Call this before changing or removing code that looks odd or redundant.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Any folder in the repository. Use an absolute path." },
                    "path": { "type": "string", "description": "The file, relative to dir or absolute" },
                    "start_line": { "type": "integer", "minimum": 1, "description": "First line, in the file as it is now. Leave out for the whole file." },
                    "end_line": { "type": "integer", "minimum": 1, "description": "Last line. Default: start_line." }
                },
                "required": ["dir", "path"]
            },
            "annotations": reads
        }
    ])
}

/// Run a tool. `Err` means the request itself was malformed; a tool that fails
/// returns a result marked `isError`, which the agent can read and act on.
fn call_tool(params: &Value) -> Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("Missing required parameter: name")?;
    let empty = Map::new();
    let args = ToolArgs(
        params
            .get("arguments")
            .and_then(Value::as_object)
            .unwrap_or(&empty),
    );

    let result = match name {
        "list_templates" => tool_list_templates(),
        "get_template_variables" => tool_get_template_variables(args),
        "scaffold_project" => tool_scaffold_project(args),
        "scaffold_agent" => tool_scaffold_agent(args),
        "get_project" => tool_get_project(args),
        "preview_update" => tool_preview_update(args),
        "apply_update" => tool_apply_update(args),
        "list_traits" => tool_list_traits(),
        "add_trait" => tool_add_trait(args),
        "explain_code" => tool_explain_code(args),
        _ => return Err(format!("Unknown tool: {name}")),
    };

    Ok(match result {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
        Err(e) => json!({
            "isError": true,
            "content": [{ "type": "text", "text": format!("Error: {e}") }]
        }),
    })
}

// --- Arguments ---

#[derive(Clone, Copy)]
struct ToolArgs<'a>(&'a Map<String, Value>);

impl<'a> ToolArgs<'a> {
    fn text(self, name: &str) -> Option<&'a str> {
        self.0.get(name).and_then(Value::as_str)
    }

    fn required(self, name: &str) -> Result<&'a str, EspalError> {
        self.text(name)
            .ok_or_else(|| invalid(format!("missing required argument: {name}")))
    }

    fn line(self, name: &str) -> Result<Option<usize>, EspalError> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .map(Some)
                .ok_or_else(|| invalid(format!("{name} should be a line number"))),
        }
    }

    fn flag(self, name: &str) -> bool {
        self.0.get(name).and_then(Value::as_bool).unwrap_or(false)
    }

    fn variables(self) -> Result<Option<&'a Map<String, Value>>, EspalError> {
        match self.0.get("variables") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Object(map)) => Ok(Some(map)),
            Some(_) => Err(invalid(
                "variables should be an object of names and values".into(),
            )),
        }
    }

    /// The `dir` argument, with a leading `~/` expanded as a shell would.
    fn dir(self) -> Result<PathBuf, EspalError> {
        let raw = self.required("dir")?;
        match raw.strip_prefix("~/") {
            Some(rest) => Ok(espal_core::setup::setup_home_dir()?.join(rest)),
            None => Ok(PathBuf::from(raw)),
        }
    }

    /// The `dir` argument of a tool that works on an existing project.
    fn project_dir(self) -> Result<PathBuf, EspalError> {
        let dir = self.dir()?;
        dir.canonicalize()
            .map_err(|source| EspalError::Io { path: dir, source })
    }
}

fn invalid(message: String) -> EspalError {
    EspalError::Config(ConfigError::Invalid(message))
}

// --- Explaining code ---

fn tool_explain_code(args: ToolArgs) -> Result<String, EspalError> {
    let start = args.line("start_line")?;
    let end = args.line("end_line")?;
    if start.is_none() && end.is_some() {
        return Err(invalid("end_line needs a start_line".into()));
    }
    let lines = start.map(|first| (first, end.unwrap_or(first)));
    let path = Path::new(args.required("path")?);
    let found = why(&args.project_dir()?, path, lines, 10)?;
    Ok(explain(&found))
}

// --- Creating projects ---

fn tool_list_templates() -> Result<String, EspalError> {
    let catalog = load_catalog(true)?;
    let mut text = String::from("Available espal templates:\n");
    for (name, entry) in &catalog.entries {
        let _ = write!(text, "\n- **{name}**: {}", entry.meta.description);
        if !matches!(entry.origin, espal_core::template::TemplateOrigin::Embedded) {
            let _ = write!(text, " (from {})", entry.origin);
        }
    }
    push_notes(&mut text, "Warnings", &catalog.warnings);
    Ok(text)
}

fn tool_get_template_variables(args: ToolArgs) -> Result<String, EspalError> {
    let name = args.required("template")?;
    let template = load_catalog(false)?.get(name)?.load()?;
    if template.variables.is_empty() {
        return Ok(format!("Template '{name}' has no variables."));
    }
    Ok(format!(
        "Variables for template '{name}':\n{}",
        describe_variables(&template.variables, "")
    ))
}

fn describe_variables(specs: &[VariableSpec], indent: &str) -> String {
    let mut text = String::new();
    for v in specs {
        let kind = match v.var_type {
            VariableType::String => "string",
            VariableType::Bool => "bool",
            VariableType::Choice => "choice",
            VariableType::Multi => "multi",
        };
        let _ = write!(text, "\n{indent}- **{}** ({kind})", v.name);
        if v.required {
            text.push_str(" *required*");
        }
        let _ = write!(text, ": {}", v.prompt);
        if let Some(choices) = &v.choices {
            let _ = write!(text, " [{}]", choices.join(", "));
        }
        if let Some(default) = &v.default {
            let _ = write!(text, " (default: {default})");
        }
        if let Some(pattern) = &v.validate {
            let _ = write!(text, " (must match: {pattern})");
        }
        if let Some(condition) = &v.when {
            let _ = write!(text, " (only when: {condition})");
        }
    }
    text
}

fn tool_scaffold_project(args: ToolArgs) -> Result<String, EspalError> {
    scaffold_from(
        args.required("template")?,
        args,
        args.variables()?.cloned().unwrap_or_default(),
        &[],
    )
}

/// Create a project the way `espal init --no-prompt` does, except that nothing
/// is run and existing files are not replaced unless the caller says so.
fn scaffold_from(
    template_name: &str,
    args: ToolArgs,
    provided: Map<String, Value>,
    extra_skills: &[&str],
) -> Result<String, EspalError> {
    let dir = args.dir()?;
    let catalog = load_catalog(true)?;
    let entry = catalog.get(template_name)?;
    let template = entry.load()?;

    let full_dir = std::path::absolute(&dir).unwrap_or_else(|_| dir.clone());
    let folder_name = full_dir.file_name().and_then(|n| n.to_str());
    let standards = load_standards(None)?;
    let answers = resolve_answers(
        &template.variables,
        &AnswerSources {
            provided: Some(&provided),
            standards: Some(&standards),
            project_name: Some(&slugify_project_name(folder_name.unwrap_or("my_project"))),
            ..Default::default()
        },
    )?;

    if !args.flag("overwrite") {
        let clashes = existing_files(&template, &dir, &answers.values)?;
        if !clashes.is_empty() {
            return Err(invalid(format!(
                "nothing was written, because these files already exist in '{}': {}. Use another \
                 folder, or ask the user whether to replace them and set overwrite to true",
                dir.display(),
                join_paths(&clashes)
            )));
        }
    }

    let created = create_project(
        &template,
        &entry.source_ref(),
        &dir,
        &answers.values,
        env!("CARGO_PKG_VERSION"),
    )?;
    let mut warnings = catalog.warnings.clone();
    warnings.extend(created.warnings);

    let mut text = format!(
        "Scaffolded {} files in '{}':",
        created.scaffold.files_created.len(),
        full_dir.display()
    );
    push_paths(&mut text, "", &created.scaffold.files_created);

    let mut packs: Vec<String> = extra_skills.iter().map(ToString::to_string).collect();
    for pack in &template.suggested_skills {
        if !packs.contains(pack) {
            packs.push(pack.clone());
        }
    }
    if !packs.is_empty() {
        let targets = resolve_install_targets(&answers.values);
        match install_template_skills(&dir, &packs, &targets) {
            Ok(installed) => {
                let names: Vec<&str> = targets.iter().map(|t| t.as_str()).collect();
                let _ = write!(
                    text,
                    "\n\nInstalled {} skill files for: {}.",
                    installed.files,
                    names.join(", ")
                );
                warnings.extend(installed.warnings);
            }
            Err(e) => warnings.push(format!("could not install skills: {e}")),
        }
    }

    push_answers(&mut text, &answers);

    if let Some(next) = &created.scaffold.on_success {
        let next = render_on_success(next, &answers.values);
        if let Some(command) = next.run {
            let _ = write!(
                text,
                "\n\nTo finish setting up, run this in the project folder: `{command}`"
            );
        }
        if let Some(message) = next.message {
            let _ = write!(text, "\n\n{}", message.trim_end());
        }
    }
    push_notes(&mut text, "Warnings", &warnings);
    Ok(text)
}

fn tool_scaffold_agent(args: ToolArgs) -> Result<String, EspalError> {
    let sdk = args.required("sdk")?;
    let runtime = args.text("runtime").unwrap_or("standard");

    let template = match (runtime, sdk) {
        ("standard", "anthropic") => "agent-anthropic",
        ("standard", "openai") => "agent-openai",
        ("standard", "baml") => "agent-baml",
        ("standard", "pydantic-ai" | "pydantic_ai") => "agent-pydantic-ai",
        ("durable", "anthropic" | "openai" | "pydantic-ai" | "pydantic_ai") => "agent-dbos",
        ("standard", "langgraph") => "agent-bricks",
        ("durable", "baml" | "langgraph") => {
            return Err(invalid(
                "runtime 'durable' supports sdk anthropic, openai or pydantic-ai".into(),
            ));
        }
        ("standard" | "durable", other) => {
            return Err(invalid(format!(
                "invalid sdk '{other}': expected one of anthropic, openai, baml, pydantic-ai, langgraph"
            )));
        }
        (other, _) => {
            return Err(invalid(format!(
                "invalid runtime '{other}': expected 'standard' or 'durable'"
            )));
        }
    };

    let mut variables = args.variables()?.cloned().unwrap_or_default();
    if template == "agent-dbos" {
        // The durable template picks its model client with a variable.
        variables.insert("llm_sdk".into(), json!(sdk.replace('-', "_")));
    }
    scaffold_from(template, args, variables, &["default", "agent-dev"])
}

// --- Working on projects ---

fn tool_get_project(args: ToolArgs) -> Result<String, EspalError> {
    let dir = args.project_dir()?;
    let config = load_project_config(&espal_core::project_config_path(&dir))?;

    let mut text = format!("Project '{}' in '{}'", config.project.name, dir.display());
    match load_state_manifest(&dir) {
        Ok(state) => {
            let t = &state.template;
            let from = t.location.as_deref().unwrap_or("built-in");
            let _ = write!(
                text,
                "\n\nTemplate: {} ({from}, at {}). Call preview_update to check for changes.",
                t.name, t.git_ref
            );
        }
        Err(e) => {
            let _ = write!(text, "\n\nTemplate updates aren't available: {e}");
        }
    }

    if !config.project.traits.is_empty() {
        let _ = write!(
            text,
            "\n\nFeatures added: {}",
            config.project.traits.join(", ")
        );
    }

    if config.tasks.is_empty() {
        text.push_str("\n\nNo tasks are defined in espal.toml.");
    } else {
        text.push_str(
            "\n\nTasks. Run one in the project folder with `espal run <task>`. \
             Ask the user before running one that deploys.",
        );
        let mut tasks: Vec<_> = config.tasks.iter().collect();
        tasks.sort_by_key(|(name, _)| *name);
        for (name, task) in tasks {
            let _ = write!(text, "\n- **{name}**: `{}`", task.command);
            if let Some(description) = &task.description {
                let _ = write!(text, " ({description})");
            }
            if !task.depends_on.is_empty() {
                let _ = write!(text, " (runs first: {})", task.depends_on.join(", "));
            }
        }
    }
    Ok(text)
}

struct PlannedUpdate {
    dir: PathBuf,
    state: StateManifest,
    plan: UpdatePlan,
    answers: ResolvedAnswers,
}

fn plan(args: ToolArgs) -> Result<PlannedUpdate, EspalError> {
    let dir = args.project_dir()?;
    let state = load_state_manifest(&dir)?;
    let resolved = resolve_new_template(&state, args.text("ref"))?;
    let answers = resolve_answers(
        &resolved.template.variables,
        &AnswerSources {
            recorded: Some(&state.answers),
            provided: args.variables()?,
            ..Default::default()
        },
    )?;
    let plan = plan_update(&dir, &state, &resolved, &answers.values)?;
    Ok(PlannedUpdate {
        dir,
        state,
        plan,
        answers,
    })
}

fn tool_preview_update(args: ToolArgs) -> Result<String, EspalError> {
    let u = plan(args)?;
    if u.plan.is_noop() {
        return Ok(format!(
            "Already up to date with template '{}' ({}).",
            u.state.template.name, u.state.template.git_ref
        ));
    }

    let mut text = format!(
        "Updating template '{}' from {} to {} would make these changes. Nothing has been written.",
        u.state.template.name, u.plan.report.old_ref, u.plan.report.new_ref
    );
    push_report(&mut text, &u.plan);
    push_answers(&mut text, &u.answers);
    push_hook(
        &mut text,
        "Before applying it, the template asks for this command to be run in the project folder",
        u.state.hooks.pre_update.as_deref(),
        &recorded_values(&u.state),
    );
    if uncommitted_changes(&u.dir) == Some(true) {
        text.push_str(
            "\n\nThe project has uncommitted changes. Commit or stash them before apply_update.",
        );
    }

    let mut left_out = Vec::new();
    let mut diffs = String::new();
    for (path, diff) in u.plan.diffs(&u.dir) {
        if diffs.len() + diff.len() > MAX_DIFF_CHARS {
            left_out.push(path);
        } else {
            let _ = write!(diffs, "\n{}\n{diff}", path.display());
        }
    }
    if !diffs.is_empty() {
        let _ = write!(text, "\n\nDiffs:\n{diffs}");
    }
    if !left_out.is_empty() {
        let _ = write!(
            text,
            "\n\nDiffs too long to show: {}",
            join_paths(&left_out)
        );
    }
    Ok(text)
}

fn tool_apply_update(args: ToolArgs) -> Result<String, EspalError> {
    let u = plan(args)?;
    if u.plan.is_noop() {
        let mut text = format!(
            "Already up to date with template '{}' ({}).",
            u.state.template.name, u.state.template.git_ref
        );
        if save_recovered_baseline(&u.dir, &u.plan)? {
            text.push_str(" Wrote .espal/baseline.json; commit it so every clone can update.");
        }
        return Ok(text);
    }

    let tracked = uncommitted_changes(&u.dir);
    if tracked == Some(true) && !args.flag("allow_uncommitted") {
        return Err(invalid(
            "nothing was written, because the project has uncommitted changes. Commit or stash \
             them so the update can be undone, or ask the user whether to go ahead and set \
             allow_uncommitted to true"
                .into(),
        ));
    }

    apply_update(&u.dir, &u.state, &u.plan, env!("CARGO_PKG_VERSION"))?;

    let mut text = format!(
        "Updated template '{}' from {} to {}.",
        u.state.template.name, u.plan.report.old_ref, u.plan.report.new_ref
    );
    push_report(&mut text, &u.plan);
    push_answers(&mut text, &u.answers);
    if u.plan.report.has_conflicts() {
        text.push_str(
            "\n\nResolve the conflicts now: open each file, find the `<<<<<<<` markers and keep \
             the intent of both sides. Ask the user if they disagree.",
        );
    }
    push_hook(
        &mut text,
        "The template asks for this command to be run in the project folder",
        u.plan.new_hooks.post_update.as_deref(),
        &u.answers.values,
    );
    text.push_str("\n\nThen run the project's tests and commit, including the .espal folder.");
    if tracked.is_none() {
        text.push_str(" The project isn't in git, so this update can't be undone.");
    }
    Ok(text)
}

fn tool_list_traits() -> Result<String, EspalError> {
    let mut text = String::from("Features that can be added to a project with add_trait:\n");
    for meta in list_traits(None)? {
        let _ = write!(text, "\n- **{}**: {}", meta.name, meta.description);
        text.push_str(&describe_variables(
            &load_trait(&meta.name, None)?.variables,
            "  ",
        ));
    }
    Ok(text)
}

fn tool_add_trait(args: ToolArgs) -> Result<String, EspalError> {
    let name = args.required("trait")?;
    let dir = args.project_dir()?;
    let config = load_project_config(&espal_core::project_config_path(&dir))?;
    if config.project.traits.iter().any(|t| t == name) {
        return Err(invalid(format!("'{name}' is already in this project")));
    }

    let feature = load_trait(name, None)?;
    let mut answers = resolve_answers(
        &feature.variables,
        &AnswerSources {
            provided: args.variables()?,
            ..Default::default()
        },
    )?;
    // Traits can refer to the project they're added to.
    answers
        .values
        .entry("project_name".into())
        .or_insert_with(|| config.project.name.clone().into());

    let mut text;
    if args.flag("preview") {
        let plan = plan_trait(&feature, &dir, &answers.values)?;
        text = format!("Adding '{name}' would do this. Nothing has been written.");
        let created: Vec<PathBuf> = plan.files.into_keys().collect();
        push_paths(&mut text, "Create", &created);
        push_paths(&mut text, "Leave alone (already exists)", &plan.skipped);
        for (path, append) in &plan.patches {
            let _ = write!(
                text,
                "\n\nAdd to {}:\n{}",
                path.display(),
                append.trim_end()
            );
        }
    } else {
        let result = apply_trait(&feature, &dir, &answers.values)?;
        record_trait(&dir, name)?;
        text = format!("Added '{name}'.");
        push_paths(&mut text, "Created", &result.files_created);
        push_paths(&mut text, "Changed", &result.files_patched);
        push_paths(
            &mut text,
            "Left alone (already existed)",
            &result.files_skipped,
        );
    }
    push_answers(&mut text, &answers);
    Ok(text)
}

// --- Output ---

fn join_paths(paths: &[PathBuf]) -> String {
    let names: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
    names.join(", ")
}

fn push_paths(text: &mut String, title: &str, paths: &[impl AsRef<Path>]) {
    if paths.is_empty() {
        return;
    }
    if !title.is_empty() {
        let _ = write!(text, "\n\n{title}:");
    }
    for path in paths {
        let _ = write!(text, "\n  {}", path.as_ref().display());
    }
}

fn push_notes(text: &mut String, title: &str, notes: &[String]) {
    if notes.is_empty() {
        return;
    }
    let _ = write!(text, "\n\n{title}:");
    for note in notes {
        let _ = write!(text, "\n- {note}");
    }
}

/// List the values nobody chose, so the user gets a chance to correct them.
fn push_answers(text: &mut String, answers: &ResolvedAnswers) {
    let show = |pairs: &[(String, String)]| -> Vec<String> {
        pairs
            .iter()
            .map(|(name, value)| match value.as_str() {
                "" => format!("{name}: (blank)"),
                value => format!("{name}: {value}"),
            })
            .collect()
    };
    push_notes(
        text,
        "Values from the user's standards file",
        &show(&answers.from_standards),
    );
    push_notes(
        text,
        "Defaults used. Tell the user about any that matter",
        &show(&answers.defaulted),
    );
    push_notes(
        text,
        "Ignored, because they don't apply with the other values",
        &answers.unused,
    );
}

fn push_report(text: &mut String, plan: &UpdatePlan) {
    let r = &plan.report;
    push_paths(text, "Added", &r.added);
    push_paths(text, "Updated", &r.updated);
    push_paths(text, "Merged with local edits", &r.merged);
    push_paths(text, "Deleted", &r.deleted);
    push_paths(text, "Conflicts", &r.conflicts);
    push_notes(text, "Notes", &r.notices);
}

fn recorded_values(state: &StateManifest) -> HashMap<String, minijinja::Value> {
    state
        .answers
        .iter()
        .map(|(name, value)| (name.clone(), toml_val_to_minijinja(value)))
        .collect()
}

fn push_hook(
    text: &mut String,
    label: &str,
    command: Option<&str>,
    values: &HashMap<String, minijinja::Value>,
) {
    if let Some(raw) = command.filter(|c| !c.trim().is_empty()) {
        let command = minijinja::Environment::new()
            .render_str(raw, values)
            .unwrap_or_else(|_| raw.to_string());
        let _ = write!(text, "\n\n{label}: `{command}`");
    }
}
