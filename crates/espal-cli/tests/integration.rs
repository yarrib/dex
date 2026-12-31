//! Integration tests for the `espal` CLI binary.
//!
//! These tests invoke the compiled binary via `assert_cmd` to verify that
//! commands parse correctly, produce the expected output, and exit with the
//! right status code.

use assert_cmd::Command;

fn espal() -> Command {
    Command::cargo_bin("espal").expect("espal binary not found — run `cargo build` first")
}

/// Send one or more newline-separated JSON-RPC lines to `espal mcp serve` via
/// stdin and return the collected stdout lines as a Vec<serde_json::Value>.
fn mcp_call(requests: &str) -> Vec<serde_json::Value> {
    let output = espal()
        .args(["mcp", "serve"])
        .write_stdin(requests.to_string())
        .output()
        .expect("failed to run espal mcp serve");

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("MCP response is not valid JSON"))
        .collect()
}

#[test]
fn version_flag_exits_success() {
    espal().arg("--version").assert().success();
}

#[test]
fn help_flag_exits_success() {
    espal().arg("--help").assert().success();
}

#[test]
fn init_help_exits_success() {
    espal().args(["init", "--help"]).assert().success();
}

#[test]
fn init_unknown_template_exits_failure() {
    let dir = tempfile::tempdir().unwrap();
    espal()
        .args([
            "init",
            "--template",
            "does-not-exist",
            "--no-prompt",
            "--dir",
        ])
        .arg(dir.path())
        .assert()
        .failure();
}

#[test]
fn init_with_preset_skips_prompts_and_applies_values() {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("presetproject");
    std::fs::create_dir(&project_dir).unwrap();

    // Write a temporary presets file with a known profile.
    let presets_file = base.path().join("presets.toml");
    std::fs::write(
        &presets_file,
        "[profiles.myprof]\npython_version = \"3.11\"\n",
    )
    .unwrap();

    espal()
        .args([
            "init",
            "--template",
            "default",
            "--no-prompt",
            "--preset",
            "myprof",
            "--presets-file",
        ])
        .arg(&presets_file)
        .arg("--dir")
        .arg(&project_dir)
        .assert()
        .success();

    // Scaffolded files should exist.
    let entries: Vec<_> = std::fs::read_dir(&project_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(!entries.is_empty(), "expected scaffolded files");
}

#[test]
fn init_with_unknown_preset_exits_failure() {
    let dir = tempfile::tempdir().unwrap();
    let presets_file = dir.path().join("presets.toml");
    std::fs::write(&presets_file, "[profiles.other]\nfoo = \"bar\"\n").unwrap();

    espal()
        .args([
            "init",
            "--template",
            "default",
            "--no-prompt",
            "--preset",
            "does-not-exist",
            "--presets-file",
        ])
        .arg(&presets_file)
        .arg("--dir")
        .arg(dir.path())
        .assert()
        .failure();
}

#[test]
fn init_default_template_no_prompt_creates_files() {
    // Use a directory name that satisfies the project_name regex: ^[a-z][a-z0-9_-]*$
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("myproject");
    std::fs::create_dir(&project_dir).unwrap();

    espal()
        .args(["init", "--template", "default", "--no-prompt", "--dir"])
        .arg(&project_dir)
        .assert()
        .success();

    // The default template should produce at least one file.
    let entries: Vec<_> = std::fs::read_dir(&project_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(
        !entries.is_empty(),
        "expected scaffolded files in {project_dir:?}"
    );
}

/// Recursively list files under `dir` (test helper, no extra deps).
fn walkdir_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap().filter_map(Result::ok) {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}

#[test]
fn init_writes_espal_update_state() {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("statefulproj");
    std::fs::create_dir(&project_dir).unwrap();

    espal()
        .args(["init", "--template", "default", "--no-prompt", "--dir"])
        .arg(&project_dir)
        .assert()
        .success();

    let espal_dir = project_dir.join(".espal");
    let manifest = espal_dir.join("manifest.toml");
    assert!(manifest.is_file(), "expected .espal/manifest.toml");
    assert!(
        espal_dir.join("history.toml").is_file(),
        "expected .espal/history.toml"
    );
    assert!(
        espal_dir.join("baseline.json").is_file(),
        "expected .espal/baseline.json rendered baseline"
    );
    // The baseline must not be materialized as source files inside the
    // project, or linters/test runners would process a duplicate copy.
    let stray: Vec<_> = walkdir_files(&espal_dir)
        .into_iter()
        .filter(|p| {
            !["manifest.toml", "history.toml", "baseline.json"]
                .contains(&p.file_name().and_then(|n| n.to_str()).unwrap_or(""))
        })
        .collect();
    assert!(
        stray.is_empty(),
        "unexpected files under .espal/: {stray:?}"
    );

    // Manifest records the embedded source and version-as-ref.
    let manifest_body = std::fs::read_to_string(&manifest).unwrap();
    assert!(
        manifest_body.contains("name = \"default\""),
        "manifest should record template name: {manifest_body}"
    );
    assert!(
        manifest_body.contains("source = \"embedded\""),
        "manifest should record embedded source: {manifest_body}"
    );
    assert!(
        manifest_body.contains("[answers]"),
        "manifest should have an [answers] section: {manifest_body}"
    );
}

// --- dabs-platform preset matrix tests ---

/// Path to the shipped `dabs-platform` presets file (guards the real presets).
fn dabs_platform_presets() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../templates/dabs-platform/presets.toml")
}

/// Scaffold `dabs-platform` with a preset into a fresh dir and return that dir.
///
/// `PATH` is cleared so the template's `[on_success] run = "uv sync"` hook is a
/// no-op (the hook is non-fatal when the command is missing), keeping the test
/// hermetic and fast — we only assert on the gated directory layout.
fn scaffold_dabs_preset(preset: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join(format!("proj_{preset}"));
    std::fs::create_dir(&project_dir).unwrap();

    espal()
        .env("PATH", "")
        .args([
            "init",
            "--template",
            "dabs-platform",
            "--no-prompt",
            "--preset",
            preset,
            "--presets-file",
        ])
        .arg(dabs_platform_presets())
        .arg("--dir")
        .arg(&project_dir)
        .assert()
        .success();

    (base, project_dir)
}

/// Assert the set of gated top-level directories present in a scaffolded project.
fn assert_gated_dirs(project_dir: &std::path::Path, expected_present: &[&str]) {
    let all_gated = [
        "pipeline",
        "ml",
        "serving_rt",
        "serving_batch",
        "observability",
        "agent",
        "app",
        "lakebase",
        "frontend",
    ];
    for dir in all_gated {
        let exists = project_dir.join(dir).is_dir();
        let should = expected_present.contains(&dir);
        assert_eq!(
            exists, should,
            "gated dir `{dir}` presence mismatch in {project_dir:?} (expected present={should})"
        );
    }
    // The always-on baseline must exist regardless of preset.
    assert!(project_dir.join("databricks.yml").is_file());
    assert!(project_dir.join("resources").is_dir());
    assert!(project_dir.join(".github/workflows/ci.yml").is_file());
}

#[test]
fn dabs_platform_data_eng_preset_matches_matrix() {
    let (_base, dir) = scaffold_dabs_preset("data_eng");
    assert_gated_dirs(&dir, &["pipeline", "observability"]);
}

#[test]
fn dabs_platform_presets_work_without_a_presets_file() {
    let base = tempfile::tempdir().unwrap();
    let dir = base.path().join("proj");
    espal()
        .env("PATH", "")
        .env("HOME", base.path())
        .env("XDG_CONFIG_HOME", base.path().join("config"))
        .args(["init", "-t", "dabs-platform", "--no-prompt"])
        .args(["--preset", "data_eng", "--dir"])
        .arg(&dir)
        .assert()
        .success();
    assert_gated_dirs(&dir, &["pipeline", "observability"]);
}

#[test]
fn dabs_platform_mlops_preset_matches_matrix() {
    let (_base, dir) = scaffold_dabs_preset("mlops");
    assert_gated_dirs(&dir, &["ml", "serving_rt", "observability"]);
}

#[test]
fn dabs_platform_agents_preset_matches_matrix() {
    let (_base, dir) = scaffold_dabs_preset("agents");
    assert_gated_dirs(&dir, &["ml", "serving_rt", "observability", "agent"]);
}

#[test]
fn dabs_platform_extraction_agents_preset_matches_matrix() {
    let (_base, dir) = scaffold_dabs_preset("extraction_agents");
    assert_gated_dirs(
        &dir,
        &[
            "ml",
            "serving_rt",
            "serving_batch",
            "observability",
            "agent",
        ],
    );

    // extraction_agents couples to a monorepo: the shared lib is a uv workspace source
    // and the agent wrapper imports it.
    let pyproject = std::fs::read_to_string(dir.join("pyproject.toml")).unwrap();
    assert!(
        pyproject.contains("[tool.uv.sources]")
            && pyproject.contains("shared = { workspace = true }"),
        "extraction_agents pyproject should declare `shared` as a uv workspace source"
    );
    let wrapper = std::fs::read_to_string(dir.join("agent/agent_wrapper.py")).unwrap();
    assert!(
        wrapper.contains("from shared import"),
        "extraction_agents agent wrapper should import the shared package"
    );
}

#[test]
fn dabs_platform_no_preset_has_baseline_only() {
    // With no preset and --no-prompt, all gating bools default to false.
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("proj_bare");
    std::fs::create_dir(&project_dir).unwrap();

    espal()
        .env("PATH", "")
        .args([
            "init",
            "--template",
            "dabs-platform",
            "--no-prompt",
            "--dir",
        ])
        .arg(&project_dir)
        .assert()
        .success();

    assert_gated_dirs(&project_dir, &[]);
}

#[test]
fn dabs_platform_preset_explicit_false_bool_gates_off() {
    // Regression for typed pre-fill coercion: a preset bool of "false" must gate its
    // dir OFF. Before the fix, "false" was inserted as a raw (truthy) string and the
    // gated dir was wrongly included.
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("proj_falsebool");
    std::fs::create_dir(&project_dir).unwrap();

    let presets_file = base.path().join("presets.toml");
    std::fs::write(
        &presets_file,
        "[profiles.mix]\ninclude_pipeline = \"true\"\ninclude_experiment = \"false\"\n",
    )
    .unwrap();

    espal()
        .env("PATH", "")
        .args([
            "init",
            "--template",
            "dabs-platform",
            "--no-prompt",
            "--preset",
            "mix",
            "--presets-file",
        ])
        .arg(&presets_file)
        .arg("--dir")
        .arg(&project_dir)
        .assert()
        .success();

    assert!(
        project_dir.join("pipeline").is_dir(),
        "include_pipeline=\"true\" should include pipeline/"
    );
    assert!(
        !project_dir.join("ml").is_dir(),
        "include_experiment=\"false\" should exclude ml/"
    );
}

// --- MCP server integration tests ---

#[test]
fn mcp_serve_help_exits_success() {
    espal().args(["mcp", "--help"]).assert().success();
}

#[test]
fn mcp_list_templates_returns_known_templates() {
    let req = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_templates","arguments":{}}}"#;
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let text = responses[0]["result"]["content"][0]["text"]
        .as_str()
        .expect("expected text content");

    assert!(
        text.contains("default"),
        "missing 'default' template in list"
    );
    assert!(
        text.contains("dabs-package"),
        "missing 'dabs-package' template in list"
    );
    assert!(
        text.contains("python-package"),
        "missing 'python-package' template in list"
    );
    assert!(
        text.contains("agent-dbos"),
        "missing 'agent-dbos' template in list"
    );
}

#[test]
fn mcp_get_template_variables_returns_agent_dbos_specs() {
    let req = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_template_variables","arguments":{"template":"agent-dbos"}}}"#;
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let text = responses[0]["result"]["content"][0]["text"]
        .as_str()
        .expect("expected text content");
    for var in [
        "project_name",
        "llm_sdk",
        "database",
        "include_hitl",
        "include_api",
        "deploy_target",
        "max_concurrent_runs",
    ] {
        assert!(text.contains(var), "missing variable {var} in:\n{text}");
    }
}

#[test]
fn mcp_get_template_variables_returns_specs() {
    let req = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_template_variables","arguments":{"template":"dabs-package"}}}"#;
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let text = responses[0]["result"]["content"][0]["text"]
        .as_str()
        .expect("expected text content");

    assert!(
        text.contains("project_name"),
        "missing project_name variable"
    );
    assert!(
        text.contains("python_version"),
        "missing python_version variable"
    );
    assert!(
        text.contains("include_notebook"),
        "missing include_notebook variable"
    );
}

#[test]
fn mcp_get_template_variables_exposes_validate_pattern() {
    // agent-anthropic has a validate regex on project_name.
    let req = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_template_variables","arguments":{"template":"agent-anthropic"}}}"#;
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let text = responses[0]["result"]["content"][0]["text"]
        .as_str()
        .expect("expected text content");

    assert!(
        text.contains("must match:"),
        "expected 'must match:' annotation for validated variables in agent-anthropic:\n{text}"
    );
}

#[test]
fn mcp_get_template_variables_unknown_template_returns_error() {
    let req = r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_template_variables","arguments":{"template":"does-not-exist"}}}"#;
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    // MCP returns errors as isError:true in the result (not a JSON-RPC error).
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(is_error, "expected isError:true for unknown template");
}

#[test]
fn mcp_scaffold_project_creates_files() {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("mcp-test-project");

    let req = format!(
        r#"{{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{{"name":"scaffold_project","arguments":{{"template":"default","dir":"{}","variables":{{"project_name":"mcptestproject"}}}}}}}}"#,
        project_dir.display()
    );
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(
        !is_error,
        "scaffold_project returned an error: {responses:?}"
    );

    let text = responses[0]["result"]["content"][0]["text"]
        .as_str()
        .expect("expected text content");
    assert!(
        text.contains("Scaffolded"),
        "expected 'Scaffolded' in response: {text}"
    );

    // Directory and at least one file should exist.
    assert!(project_dir.exists(), "project directory was not created");
    let entries: Vec<_> = std::fs::read_dir(&project_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(
        !entries.is_empty(),
        "expected scaffolded files in {project_dir:?}"
    );
}

#[test]
fn mcp_scaffold_project_missing_template_returns_error() {
    let base = tempfile::tempdir().unwrap();
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{{"name":"scaffold_project","arguments":{{"template":"no-such-template","dir":"{}"}}}}}}"#,
        base.path().display()
    );
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(is_error, "expected isError:true for unknown template");
}

#[test]
fn mcp_initialize_returns_server_info() {
    let req = r#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#;
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    assert_eq!(
        responses[0]["result"]["serverInfo"]["name"].as_str(),
        Some("espal")
    );
    assert_eq!(
        responses[0]["result"]["protocolVersion"].as_str(),
        Some("2024-11-05")
    );
}

#[test]
fn mcp_tools_list_returns_all_tools() {
    let req = r#"{"jsonrpc":"2.0","id":8,"method":"tools/list","params":{}}"#;
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let tools = responses[0]["result"]["tools"]
        .as_array()
        .expect("expected tools array");

    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    for expected in [
        "list_templates",
        "get_template_variables",
        "scaffold_project",
        "scaffold_agent",
        "get_project",
        "preview_update",
        "apply_update",
        "list_traits",
        "add_trait",
        "explain_code",
    ] {
        assert!(names.contains(&expected), "missing tool: {expected}");
    }
}

#[test]
fn mcp_scaffold_agent_creates_files_and_installs_skills() {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("mcpagent");

    let req = format!(
        r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"scaffold_agent","arguments":{{"sdk":"anthropic","dir":"{}","variables":{{"project_name":"mcpagent","description":"test agent"}}}}}}}}"#,
        project_dir.display()
    );
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(!is_error, "scaffold_agent returned error: {responses:?}");

    // AGENTS.md and planner/reviewer stubs should exist.
    let agents_md = project_dir.join("AGENTS.md");
    assert!(agents_md.exists(), "missing AGENTS.md");
    assert!(project_dir.join(".mcp.json").exists(), "missing .mcp.json");
    assert!(
        project_dir.join("src/mcpagent/tools/planner.py").exists(),
        "missing planner.py"
    );
    assert!(
        project_dir.join("src/mcpagent/tools/reviewer.py").exists(),
        "missing reviewer.py"
    );

    // AGENTS.md must actually render — no raw Jinja tokens, project_name resolved.
    let agents_body = std::fs::read_to_string(&agents_md).unwrap();
    assert!(
        agents_body.contains("# AGENTS.md — mcpagent"),
        "AGENTS.md header not rendered: {agents_body}"
    );
    assert!(
        !agents_body.contains("{{"),
        "AGENTS.md contains unrendered Jinja tokens"
    );

    // Skills installed for all four targets when ai_tools is unset.
    assert!(
        project_dir.join(".claude/commands").is_dir(),
        "expected .claude/commands to be populated"
    );
    assert!(
        project_dir.join(".cursor/rules").is_dir(),
        "expected .cursor/rules to be populated"
    );
    assert!(
        project_dir.join(".github/copilot-instructions.md").exists(),
        "expected .github/copilot-instructions.md to be written"
    );
    assert!(
        project_dir.join(".ai-skills/commands").is_dir(),
        "expected .ai-skills/commands to be populated"
    );
}

#[test]
fn mcp_scaffold_agent_honors_ai_tools_variable() {
    // When ai_tools is narrowed, only named targets get skill packs.
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("cursoronly");

    let req = format!(
        r#"{{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{{"name":"scaffold_agent","arguments":{{"sdk":"anthropic","dir":"{}","variables":{{"project_name":"cursoronly","description":"test","ai_tools":"cursor"}}}}}}}}"#,
        project_dir.display()
    );
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(!is_error, "scaffold_agent returned error: {responses:?}");

    assert!(
        project_dir.join(".cursor/rules").is_dir(),
        "cursor target should have been installed"
    );
    assert!(
        !project_dir.join(".claude").exists(),
        "claude target should NOT have been installed when ai_tools=cursor"
    );
    assert!(
        !project_dir.join(".github/copilot-instructions.md").exists(),
        "copilot target should NOT have been installed when ai_tools=cursor"
    );
    assert!(
        !project_dir.join(".ai-skills").exists(),
        "generic target should NOT have been installed when ai_tools=cursor"
    );
}

#[test]
fn init_slugifies_hyphenated_dir_name_to_valid_python_module() {
    // `espal init --dir foo-bar` must produce `src/foo_bar/` — not `src/foo-bar/`
    // which would be an invalid Python import path.
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("my-hyphenated-agent");
    std::fs::create_dir(&project_dir).unwrap();

    espal()
        .args([
            "init",
            "--template",
            "agent-anthropic",
            "--no-prompt",
            "--dir",
        ])
        .arg(&project_dir)
        .assert()
        .success();

    assert!(
        project_dir.join("src/my_hyphenated_agent").is_dir(),
        "expected slugified module path; got entries: {:?}",
        std::fs::read_dir(project_dir.join("src"))
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name()))
            .collect::<Vec<_>>()
    );
    assert!(
        !project_dir.join("src/my-hyphenated-agent").exists(),
        "hyphenated path must not have been created"
    );
}

#[test]
fn skills_init_yes_without_packs_and_targets_exits_failure() {
    // --yes requires --packs and --targets so it never deadlocks on a prompt.
    let dir = tempfile::tempdir().unwrap();
    espal()
        .args(["skills", "init", "--yes", "--dir"])
        .arg(dir.path())
        .assert()
        .failure();
}

#[test]
fn mcp_scaffold_agent_invalid_sdk_returns_error() {
    let base = tempfile::tempdir().unwrap();
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{{"name":"scaffold_agent","arguments":{{"sdk":"haskell","dir":"{}"}}}}}}"#,
        base.path().display()
    );
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(is_error, "expected error for invalid sdk");
}

/// Call one MCP tool with user config and cache kept inside `home`. Returns the
/// reply's text, as `Err` when the tool reported an error.
fn mcp_tool(home: &std::path::Path, name: &str, args: serde_json::Value) -> Result<String, String> {
    let request = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": name, "arguments": args }
    });
    let output = espal()
        .args(["mcp", "serve"])
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .write_stdin(format!("{request}\n"))
        .output()
        .unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text in {reply}"))
        .to_string();
    if reply["result"]["isError"] == true {
        Err(text)
    } else {
        Ok(text)
    }
}

fn commit_all(dir: &std::path::Path, message: &str) {
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", message]);
}

#[test]
fn mcp_negotiates_the_protocol_version() {
    for (asked, expected) in [
        ("2025-11-25", "2025-06-18"),
        ("2025-06-18", "2025-06-18"),
        ("2025-03-26", "2024-11-05"),
        ("2024-11-05", "2024-11-05"),
    ] {
        let req = serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": asked }
        });
        let reply = &mcp_call(&format!("{req}\n"))[0]["result"];
        assert_eq!(reply["protocolVersion"], expected, "asked for {asked}");
        assert!(reply["instructions"].as_str().is_some());
    }
}

#[test]
fn mcp_and_init_create_the_same_project() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config/espal");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("standards.toml"), "author = \"Data Team\"\n").unwrap();

    // Same folder name, so both derive the same project name.
    let by_hand = home.path().join("a/my-lib");
    let by_agent = home.path().join("b/my-lib");
    std::fs::create_dir_all(&by_hand).unwrap();
    // An empty PATH keeps `init` from running the template's `uv sync`.
    espal()
        .args([
            "init",
            "--template",
            "python-package",
            "--no-prompt",
            "--dir",
        ])
        .arg(&by_hand)
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("PATH", "")
        .assert()
        .success();
    let text = mcp_tool(
        home.path(),
        "scaffold_project",
        serde_json::json!({"template": "python-package", "dir": by_agent}),
    )
    .unwrap();

    let tree = |root: &std::path::Path| {
        let mut files = std::collections::BTreeMap::new();
        let mut todo = vec![root.to_path_buf()];
        while let Some(dir) = todo.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    todo.push(path);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_path_buf();
                    files.insert(name, std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        files
    };
    let (hand, agent) = (tree(&by_hand), tree(&by_agent));
    assert!(hand.contains_key(std::path::Path::new("espal.toml")));
    assert_eq!(
        hand.keys().collect::<Vec<_>>(),
        agent.keys().collect::<Vec<_>>()
    );
    for (name, content) in &hand {
        if name.ends_with(".context-map.json") {
            continue; // holds the time it was written
        }
        assert_eq!(content, &agent[name], "{} differs", name.display());
    }

    assert!(text.contains("author: Data Team"), "{text}");
    assert!(text.contains("project_name: my_lib"), "{text}");
    assert!(text.contains("`uv sync`"), "{text}");
}

#[test]
fn mcp_scaffold_refuses_bad_values_and_existing_files() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("proj");

    let err = mcp_tool(
        home.path(),
        "scaffold_project",
        serde_json::json!({
            "template": "python-package", "dir": dir,
            "variables": {"project_name": "Not Valid", "nope": 1}
        }),
    )
    .unwrap_err();
    assert!(
        err.contains("Not Valid") && err.contains("unknown variable 'nope'"),
        "{err}"
    );
    assert!(!dir.exists(), "nothing should be written");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("README.md"), "mine\n").unwrap();
    let mut args = serde_json::json!({"template": "python-package", "dir": dir});
    let err = mcp_tool(home.path(), "scaffold_project", args.clone()).unwrap_err();
    assert!(err.contains("README.md"), "{err}");
    assert!(!dir.join("pyproject.toml").exists());
    assert_eq!(
        std::fs::read_to_string(dir.join("README.md")).unwrap(),
        "mine\n"
    );

    args["overwrite"] = true.into();
    mcp_tool(home.path(), "scaffold_project", args).unwrap();
    assert!(dir.join("pyproject.toml").exists());
}

#[test]
fn mcp_team_template_can_be_created_previewed_and_updated() {
    let home = tempfile::tempdir().unwrap();
    let origin = home.path().join("origin");
    let project = home.path().join("proj");
    std::fs::create_dir_all(&origin).unwrap();
    std::fs::create_dir_all(home.path().join("config/espal")).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    write_remote_template(
        &origin,
        "0.1.0",
        &[("config.yml", "a: 1\nb: 1\n"), ("shared.txt", "one\n")],
    );
    commit_all(&origin, "v0.1.0");
    std::fs::write(
        home.path().join("config/espal/config.toml"),
        format!(
            "[templates]\nremotes = [{{ name = \"team\", url = \"{}\" }}]\n",
            origin.display()
        ),
    )
    .unwrap();

    let list = mcp_tool(home.path(), "list_templates", serde_json::json!({})).unwrap();
    assert!(list.contains("**demo**: demo (from team)"), "{list}");
    assert!(list.contains("**dabs-package**"), "{list}");

    mcp_tool(
        home.path(),
        "scaffold_project",
        serde_json::json!({"template": "demo", "dir": project}),
    )
    .unwrap();
    git(&project, &["init", "-q", "-b", "main"]);
    commit_all(&project, "start");

    let args = serde_json::json!({"dir": project});
    let text = mcp_tool(home.path(), "preview_update", args.clone()).unwrap();
    assert!(text.contains("Already up to date"), "{text}");

    // The team changes both files; the project has its own edit to one of them.
    write_remote_template(
        &origin,
        "0.2.0",
        &[("config.yml", "a: 1\nb: 2\n"), ("shared.txt", "team\n")],
    );
    commit_all(&origin, "v0.2.0");
    std::fs::write(project.join("shared.txt"), "mine\n").unwrap();

    let text = mcp_tool(home.path(), "preview_update", args.clone()).unwrap();
    assert!(text.contains("+b: 2"), "{text}");
    assert!(text.contains("Conflicts:\n  shared.txt"), "{text}");
    assert!(text.contains("uncommitted changes"), "{text}");

    let err = mcp_tool(home.path(), "apply_update", args.clone()).unwrap_err();
    assert!(err.contains("uncommitted changes"), "{err}");
    assert_eq!(
        std::fs::read_to_string(project.join("config.yml")).unwrap(),
        "a: 1\nb: 1\n",
        "neither a preview nor a refused update may write"
    );

    commit_all(&project, "mine");
    let text = mcp_tool(home.path(), "apply_update", args.clone()).unwrap();
    assert!(text.contains("Resolve the conflicts"), "{text}");
    assert_eq!(
        std::fs::read_to_string(project.join("config.yml")).unwrap(),
        "a: 1\nb: 2\n"
    );
    let shared = std::fs::read_to_string(project.join("shared.txt")).unwrap();
    assert!(shared.contains("<<<<<<<") && shared.contains("mine") && shared.contains("team"));

    let text = mcp_tool(home.path(), "get_project", args).unwrap();
    assert!(text.contains("Template: demo"), "{text}");
}

#[test]
fn mcp_reports_template_hooks_without_running_them() {
    let (home, project, templates) = init_demo_project(&[("a.txt", "one\n")]);
    let manifest = templates.join("demo/template.toml");
    let mut toml = std::fs::read_to_string(&manifest).unwrap();
    toml.push_str("\n[hooks]\npost_update = \"touch ran-hook\"\n");
    std::fs::write(&manifest, toml).unwrap();
    std::fs::write(templates.join("demo/files/a.txt"), "two\n").unwrap();

    let text = mcp_tool(
        home.path(),
        "apply_update",
        serde_json::json!({"dir": project}),
    )
    .unwrap();
    assert!(text.contains("`touch ran-hook`"), "{text}");
    assert!(text.contains("isn't in git"), "{text}");
    assert_eq!(
        std::fs::read_to_string(project.join("a.txt")).unwrap(),
        "two\n"
    );
    assert!(!project.join("ran-hook").exists());
}

#[test]
fn mcp_add_trait_previews_then_adds() {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("espal.toml"),
        "# our project\n[project]\nname = \"proj\"\n",
    )
    .unwrap();

    let list = mcp_tool(home.path(), "list_traits", serde_json::json!({})).unwrap();
    assert!(
        list.contains("**docker**") && list.contains("base_image"),
        "{list}"
    );

    let mut args = serde_json::json!({
        "dir": project, "trait": "docker", "preview": true,
        "variables": {"base_image": "python:3.13-slim"}
    });
    let text = mcp_tool(home.path(), "add_trait", args.clone()).unwrap();
    assert!(text.contains("\n  Dockerfile"), "{text}");
    assert!(!text.contains(".j2"), "{text}");
    assert!(!project.join("Dockerfile").exists());

    args["preview"] = false.into();
    mcp_tool(home.path(), "add_trait", args.clone()).unwrap();
    let dockerfile = std::fs::read_to_string(project.join("Dockerfile")).unwrap();
    assert!(dockerfile.contains("python:3.13-slim"), "{dockerfile}");
    let config = std::fs::read_to_string(project.join("espal.toml")).unwrap();
    assert!(config.starts_with("# our project\n"), "{config}");

    let text = mcp_tool(
        home.path(),
        "get_project",
        serde_json::json!({"dir": project}),
    )
    .unwrap();
    assert!(text.contains("Features added: docker"), "{text}");
    assert!(text.contains("docker build"), "{text}");

    let err = mcp_tool(home.path(), "add_trait", args).unwrap_err();
    assert!(err.contains("already"), "{err}");
}

#[test]
fn add_dry_run_shows_the_files_that_will_be_written() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("espal.toml"), "[project]\nname = \"p\"\n").unwrap();
    let out = espal()
        .args(["add", "docker", "--dry-run", "--dir"])
        .arg(dir.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success());
    assert!(
        text.contains("Dockerfile") && !text.contains(".j2"),
        "{text}"
    );
    assert!(!dir.path().join("Dockerfile").exists());
}

// --- mcp install integration tests ---

#[test]
fn mcp_install_help_exits_success() {
    espal()
        .args(["mcp", "install", "--help"])
        .assert()
        .success();
}

#[test]
fn mcp_install_unknown_client_exits_failure() {
    espal()
        .args(["mcp", "install", "--client", "notaneditor"])
        .assert()
        .failure();
}

#[test]
fn mcp_install_writes_project_scoped_configs() {
    let base = tempfile::tempdir().unwrap();

    espal()
        .args([
            "mcp",
            "install",
            "--client",
            "claude-code",
            "--client",
            "vscode",
            "--dir",
        ])
        .arg(base.path())
        .assert()
        .success();

    // Claude Code: .mcp.json with mcpServers.espal
    let mcp_json = base.path().join(".mcp.json");
    assert!(mcp_json.exists(), "expected {mcp_json:?} to be created");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&mcp_json).unwrap()).unwrap();
    assert_eq!(v["mcpServers"]["espal"]["command"], "espal");

    // VS Code: .vscode/mcp.json with servers.espal (type stdio)
    let vscode_json = base.path().join(".vscode").join("mcp.json");
    assert!(
        vscode_json.exists(),
        "expected {vscode_json:?} to be created"
    );
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&vscode_json).unwrap()).unwrap();
    assert_eq!(v["servers"]["espal"]["type"], "stdio");
}

#[test]
fn mcp_install_dry_run_writes_nothing() {
    let base = tempfile::tempdir().unwrap();

    espal()
        .args([
            "mcp",
            "install",
            "--client",
            "claude-code",
            "--dry-run",
            "--dir",
        ])
        .arg(base.path())
        .assert()
        .success();

    assert!(
        !base.path().join(".mcp.json").exists(),
        "dry-run must not write any files"
    );
}

// --- espal context sync -------------------------------------------------------

/// Run a git command in `dir`, panicking on failure. Uses inline identity and
/// disables commit signing so the test doesn't depend on global git config.
fn git(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .status()
        .expect("failed to run git");
    assert!(status.success(), "git {args:?} failed");
}

fn commit_file(dir: &std::path::Path, path: &str, contents: &str, message: &str) {
    let full = dir.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&full, contents).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", message]);
}

#[test]
fn context_sync_builds_graph_in_git_repo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    commit_file(
        root,
        "crates/espal-cli/src/main.rs",
        "fn main() {}",
        "feat(cli): add main",
    );
    commit_file(
        root,
        "crates/espal-cli/src/main.rs",
        "fn main() { /* fix */ }",
        "fix(cli): handle edge case (#7)",
    );

    espal()
        .args(["context", "sync", "--dir"])
        .arg(root)
        .assert()
        .success();

    let wiki = root.join(".context").join("wiki");
    assert!(wiki.join("INDEX.md").exists(), "INDEX.md should be written");
    assert!(
        root.join(".context").join("USER_MANUAL.md").exists(),
        "USER_MANUAL.md should be written"
    );

    // Two non-merge commits → two node files (plus INDEX.md).
    let nodes: Vec<_> = std::fs::read_dir(&wiki)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.ends_with(".md") && n != "INDEX.md"
        })
        .collect();
    assert_eq!(nodes.len(), 2, "expected one node per commit");

    let index = std::fs::read_to_string(wiki.join("INDEX.md")).unwrap();
    assert!(index.contains("Project Memory"));
    assert!(index.contains("crates/espal-cli/"));
}

#[test]
fn context_sync_is_incremental() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    commit_file(root, "a.rs", "// a", "feat: first");

    espal()
        .args(["context", "sync", "--dir"])
        .arg(root)
        .assert()
        .success();
    commit_file(root, "b.rs", "// b", "feat: second");
    // Second sync should add the new node without erroring on the existing one.
    espal()
        .args(["context", "sync", "--dir"])
        .arg(root)
        .assert()
        .success();

    let wiki = root.join(".context").join("wiki");
    let count = std::fs::read_dir(&wiki)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.ends_with(".md") && n != "INDEX.md"
        })
        .count();
    assert_eq!(count, 2, "incremental run should leave two nodes");
}

#[test]
fn context_sync_outside_git_repo_fails() {
    let dir = tempfile::tempdir().unwrap();
    espal()
        .args(["context", "sync", "--dir"])
        .arg(dir.path())
        .assert()
        .failure();
}

// --- espal agent-env init ------------------------------------------------------

fn write_agent_env_manifest(dir: &std::path::Path, image: &str) {
    std::fs::write(
        dir.join("espal.agent-env.toml"),
        format!(
            r#"
version = 1

[base]
image = "{image}"
extra_packages = ["ripgrep", "jq"]
repos = ["self", "my-org/shared-libs"]

[auth]
provider = "databricks-oauth-m2m"
workspace = "dev"
workspace_host = "https://adb-123.4.azuredatabricks.net"

[auth.service_principal_env]
client_id = "DATABRICKS_CLIENT_ID"
client_secret = "DATABRICKS_CLIENT_SECRET"

[auth.scope]
catalog = "main"
schema = "agent_dev"

[[verify.steps]]
name = "test"
run = "pytest -q"

[[verify.steps]]
name = "cleanup"
run = "rm -rf /tmp/agent-scratch"
always = true

[refresh]
schedule = "nightly"
"#
        ),
    )
    .unwrap();
}

#[test]
fn agent_env_init_missing_manifest_exits_failure() {
    let dir = tempfile::tempdir().unwrap();
    let output = espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("espal.agent-env.toml"));
}

#[test]
fn agent_env_init_creates_devcontainer_files() {
    let dir = tempfile::tempdir().unwrap();
    write_agent_env_manifest(dir.path(), "mcr.microsoft.com/devcontainers/python:3.12");

    espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .assert()
        .success();

    let devcontainer_json = dir.path().join(".devcontainer").join("devcontainer.json");
    let dockerfile = dir.path().join(".devcontainer").join("Dockerfile");
    assert!(devcontainer_json.exists());
    assert!(dockerfile.exists());

    let devcontainer_content = std::fs::read_to_string(&devcontainer_json).unwrap();
    assert!(devcontainer_content.contains("DATABRICKS_CLIENT_ID"));
    assert!(devcontainer_content.contains("my-org/shared-libs"));

    let dockerfile_content = std::fs::read_to_string(&dockerfile).unwrap();
    assert!(dockerfile_content.contains("FROM mcr.microsoft.com/devcontainers/python:3.12"));
    assert!(dockerfile_content.contains("ripgrep"));
}

#[test]
fn agent_env_init_creates_all_five_files() {
    let dir = tempfile::tempdir().unwrap();
    write_agent_env_manifest(dir.path(), "mcr.microsoft.com/devcontainers/python:3.12");

    espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .assert()
        .success();

    let auth_bootstrap = dir.path().join(".devcontainer").join("auth-bootstrap.sh");
    let verify = dir.path().join(".devcontainer").join("verify.sh");
    let ci_workflow = dir
        .path()
        .join(".github")
        .join("workflows")
        .join("agent-env.yml");
    assert!(auth_bootstrap.exists());
    assert!(verify.exists());
    assert!(ci_workflow.exists());

    let auth_content = std::fs::read_to_string(&auth_bootstrap).unwrap();
    assert!(auth_content.contains("DATABRICKS_CLIENT_ID"));
    assert!(auth_content.contains("adb-123.4.azuredatabricks.net"));

    let verify_content = std::fs::read_to_string(&verify).unwrap();
    assert!(verify_content.contains("trap run_always_steps EXIT"));
    assert!(verify_content.contains("pytest -q"));

    let ci_content = std::fs::read_to_string(&ci_workflow).unwrap();
    assert!(ci_content.contains("cron: \"0 7 * * *\""));
    assert!(ci_content.contains("DATABRICKS_CLIENT_ID: ${{ secrets.DATABRICKS_CLIENT_ID }}"));
}

#[test]
fn agent_env_init_verify_sh_runs_always_step_and_reports_failure() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("espal.agent-env.toml"),
        r#"
version = 1

[base]
image = "mcr.microsoft.com/devcontainers/base:ubuntu"

[auth]
provider = "databricks-oauth-m2m"
workspace = "dev"
workspace_host = "https://adb-123.4.azuredatabricks.net"

[auth.service_principal_env]
client_id = "DATABRICKS_CLIENT_ID"
client_secret = "DATABRICKS_CLIENT_SECRET"

[auth.scope]
catalog = "main"
schema = "agent_dev"

[[verify.steps]]
name = "ok-step"
run = "echo ok-step ran"

[[verify.steps]]
name = "failing-step"
run = "exit 7"

[[verify.steps]]
name = "should-not-run"
run = "touch should-not-run-marker"

[[verify.steps]]
name = "teardown"
run = "touch teardown-marker"
always = true
"#,
    )
    .unwrap();

    espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .assert()
        .success();

    let output = std::process::Command::new("bash")
        .arg(".devcontainer/verify.sh")
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(7));
    assert!(
        dir.path().join("teardown-marker").exists(),
        "the always step must still run after an earlier step failed"
    );
    assert!(
        !dir.path().join("should-not-run-marker").exists(),
        "a non-always step after a failure must not run"
    );
}

#[test]
fn agent_env_init_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    write_agent_env_manifest(dir.path(), "mcr.microsoft.com/devcontainers/python:3.12");

    espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .assert()
        .success();

    let output = espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("0 created, 0 updated, 5 unchanged"));
}

#[test]
fn agent_env_init_dry_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_agent_env_manifest(dir.path(), "mcr.microsoft.com/devcontainers/python:3.12");

    espal()
        .args(["agent-env", "init", "--dry-run", "--dir"])
        .arg(dir.path())
        .assert()
        .success();

    assert!(
        !dir.path()
            .join(".devcontainer")
            .join("devcontainer.json")
            .exists(),
        "dry-run must not write any files"
    );
}

#[test]
fn agent_env_init_reports_updated_after_manifest_change() {
    let dir = tempfile::tempdir().unwrap();
    write_agent_env_manifest(dir.path(), "mcr.microsoft.com/devcontainers/python:3.12");

    espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .assert()
        .success();

    write_agent_env_manifest(dir.path(), "mcr.microsoft.com/devcontainers/python:3.13");

    let output = espal()
        .args(["agent-env", "init", "--dir"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("0 created, 1 updated, 4 unchanged"));
}

// --- agent-dbos (durable agent template) ---

/// Scaffold `agent-dbos` into `<tmp>/demo_agent` using an answers file; returns the project dir.
fn scaffold_agent_dbos(answers: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("demo_agent");
    std::fs::create_dir(&project_dir).unwrap();
    let answers_file = base.path().join("answers.toml");
    std::fs::write(&answers_file, format!("[values]\n{answers}\n")).unwrap();

    espal()
        .args([
            "init",
            "--template",
            "agent-dbos",
            "--no-prompt",
            "--answers",
        ])
        .arg(&answers_file)
        .arg("--dir")
        .arg(&project_dir)
        .assert()
        .success();
    (base, project_dir)
}

/// Every rendered text file under `dir` (skipping installed skill/tool dirs) must be free of
/// unrendered Jinja markers.
fn assert_no_jinja_leftovers(dir: &std::path::Path) {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if ![".claude", ".cursor", ".github", ".ai-skills", ".agents"]
                    .contains(&name.as_str())
                {
                    walk(&path, out);
                }
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    for f in files {
        if f.extension().is_some_and(|e| e == "json")
            && f.file_name().unwrap() == ".context-map.json"
        {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(
            !text.contains("{{") && !text.contains("{%"),
            "unrendered Jinja in {}",
            f.display()
        );
    }
}

#[test]
fn init_agent_dbos_renders_every_database_and_sdk_combination() {
    for database in ["postgres", "lakebase"] {
        for llm_sdk in ["openai", "anthropic"] {
            let (_base, p) = scaffold_agent_dbos(&format!(
                "database = \"{database}\"\nllm_sdk = \"{llm_sdk}\""
            ));
            let ctx = format!("{database}/{llm_sdk}");

            for f in [
                "pyproject.toml",
                "espal.toml",
                "dbos-config.yaml",
                ".env.example",
                "AGENTS.md",
                "README.md",
                "databricks.yml",
                "app.yaml",
                "resources/app.yml",
                "src/demo_agent/cli.py",
                "src/demo_agent/config.py",
                "src/demo_agent/api.py",
                "src/demo_agent/streaming.py",
                "src/demo_agent/tracing.py",
                "src/demo_agent/workflows/agent_run.py",
                "src/demo_agent/workflows/queue.py",
                "src/demo_agent/steps/llm.py",
                "src/demo_agent/steps/tools.py",
                "src/demo_agent/steps/approval.py",
                "src/demo_agent/agent/schemas.py",
                "src/demo_agent/agent/prompts/system.md",
                "src/demo_agent/agent/tools/example_tool.py",
                "tests/test_workflow.py",
                "tests/test_resume.py",
                "tests/test_idempotency.py",
                "tests/test_hitl.py",
                "tests/test_api.py",
                "evals/runner.py",
                "evals/cases/example.json",
                ".claude/skills/durable-workflows/SKILL.md",
            ] {
                assert!(p.join(f).is_file(), "[{ctx}] missing {f}");
            }

            // `database` toggles the compose file and the config code.
            assert_eq!(
                p.join("docker-compose.yml").exists(),
                database == "postgres",
                "[{ctx}] docker-compose.yml presence"
            );
            let config = std::fs::read_to_string(p.join("src/demo_agent/config.py")).unwrap();
            assert_eq!(
                config.contains("_lakebase_engine"),
                database == "lakebase",
                "[{ctx}]"
            );

            // `llm_sdk` toggles the client used inside the model step, and the dependency.
            let llm = std::fs::read_to_string(p.join("src/demo_agent/steps/llm.py")).unwrap();
            let pyproject = std::fs::read_to_string(p.join("pyproject.toml")).unwrap();
            assert!(llm.contains(&format!("_{llm_sdk}_backend")), "[{ctx}]");
            assert!(pyproject.contains(&format!("\"{llm_sdk}>=")), "[{ctx}]");
            let other = if llm_sdk == "openai" {
                "anthropic"
            } else {
                "openai"
            };
            assert!(!pyproject.contains(&format!("\"{other}>=")), "[{ctx}]");

            let app = std::fs::read_to_string(p.join("resources/app.yml")).unwrap();
            assert_eq!(
                app.contains("instance_name"),
                database == "lakebase",
                "[{ctx}]"
            );

            assert_no_jinja_leftovers(&p);
        }
    }
}

#[test]
fn init_agent_dbos_optional_files_follow_their_flags() {
    let (_b, p) = scaffold_agent_dbos("include_hitl = false");
    assert!(!p.join("src/demo_agent/steps/approval.py").exists());
    assert!(!p.join("tests/test_hitl.py").exists());
    assert!(p.join("src/demo_agent/api.py").exists());
    let api = std::fs::read_to_string(p.join("src/demo_agent/api.py")).unwrap();
    assert!(!api.contains("/approve"), "HITL endpoints must be dropped");
    let cli = std::fs::read_to_string(p.join("src/demo_agent/cli.py")).unwrap();
    assert!(
        !cli.contains("\"approve\""),
        "approve command must be dropped"
    );
    assert_no_jinja_leftovers(&p);

    let (_b, p) = scaffold_agent_dbos("include_api = false");
    assert!(!p.join("src/demo_agent/api.py").exists());
    assert!(!p.join("src/demo_agent/static").exists());
    assert!(!p.join("tests/test_api.py").exists());
    assert!(p.join("src/demo_agent/steps/approval.py").exists());
    let pyproject = std::fs::read_to_string(p.join("pyproject.toml")).unwrap();
    assert!(!pyproject.contains("fastapi"));
    assert_no_jinja_leftovers(&p);

    let (_b, p) = scaffold_agent_dbos("deploy_target = \"none\"\ninclude_mcp = false");
    for f in [
        "databricks.yml",
        "app.yaml",
        "resources/app.yml",
        ".mcp.json",
    ] {
        assert!(!p.join(f).exists(), "{f} should be absent");
    }
    assert!(p.join("docker-compose.yml").exists());
    assert_no_jinja_leftovers(&p);
}

#[test]
fn agent_new_runtime_durable_resolves_to_agent_dbos_with_llm_sdk() {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("durable_agent");
    std::fs::create_dir(&project_dir).unwrap();

    espal()
        .args([
            "agent",
            "new",
            "--runtime",
            "durable",
            "--sdk",
            "anthropic",
            "--no-prompt",
            "--dir",
        ])
        .arg(&project_dir)
        .assert()
        .success();

    let pyproject = std::fs::read_to_string(project_dir.join("pyproject.toml")).unwrap();
    assert!(
        pyproject.contains("dbos"),
        "expected the agent-dbos template"
    );
    assert!(pyproject.contains("\"anthropic>="));
    assert!(!pyproject.contains("\"openai>="));
    assert!(
        project_dir
            .join("src/durable_agent/workflows/agent_run.py")
            .is_file()
    );
}

#[test]
fn agent_new_runtime_durable_rejects_baml() {
    let base = tempfile::tempdir().unwrap();
    espal()
        .args([
            "agent",
            "new",
            "--runtime",
            "durable",
            "--sdk",
            "baml",
            "--no-prompt",
            "--dir",
        ])
        .arg(base.path())
        .assert()
        .failure();
}

#[test]
fn mcp_scaffold_agent_runtime_durable_uses_agent_dbos() {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("mcp_durable");
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{{"name":"scaffold_agent","arguments":{{"sdk":"openai","runtime":"durable","dir":"{}","variables":{{"project_name":"mcp_durable","description":"test"}}}}}}}}"#,
        project_dir.display()
    );
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(!is_error, "scaffold_agent returned error: {responses:?}");
    assert!(
        project_dir
            .join("src/mcp_durable/workflows/agent_run.py")
            .is_file()
    );
    let pyproject = std::fs::read_to_string(project_dir.join("pyproject.toml")).unwrap();
    assert!(pyproject.contains("\"openai>="));
}

#[test]
fn mcp_scaffold_agent_durable_baml_returns_error() {
    let base = tempfile::tempdir().unwrap();
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{{"name":"scaffold_agent","arguments":{{"sdk":"baml","runtime":"durable","dir":"{}"}}}}}}"#,
        base.path().display()
    );
    let responses = mcp_call(&format!("{req}\n"));

    assert_eq!(responses.len(), 1);
    assert!(responses[0]["result"]["isError"].as_bool().unwrap_or(false));
}

// --- standard agent templates ---

const STANDARD_AGENT_SDKS: [(&str, &str); 4] = [
    ("anthropic", "agent-anthropic"),
    ("openai", "agent-openai"),
    ("baml", "agent-baml"),
    ("pydantic-ai", "agent-pydantic-ai"),
];

/// Run `espal agent new --no-prompt` into a fresh `<base>/<name>` and return its path.
fn agent_new(base: &std::path::Path, name: &str, extra: &[&str]) -> std::path::PathBuf {
    let dir = base.join(name);
    espal()
        .args(["agent", "new", "--no-prompt", "--dir"])
        .arg(&dir)
        .args(extra)
        .assert()
        .success();
    dir
}

#[test]
fn agent_new_standard_sdks_scaffold_runnable_projects() {
    let base = tempfile::tempdir().unwrap();
    for (sdk, _) in STANDARD_AGENT_SDKS {
        let name = format!("agent_{}", sdk.replace('-', "_"));
        let dir = agent_new(base.path(), &name, &["--sdk", sdk]);
        let pkg = dir.join("src").join(&name);
        for file in ["agent.py", "llm.py", "config.py", "tools/__init__.py"] {
            assert!(pkg.join(file).is_file(), "{sdk}: missing {file}");
        }
        // deploy_target defaults to job: no serving endpoint without a model to serve.
        assert!(
            dir.join(format!("resources/{name}_job.yml")).is_file(),
            "{sdk}"
        );
        assert!(
            !dir.join(format!("resources/{name}_serving.yml")).exists(),
            "{sdk}"
        );
        let pyproject = std::fs::read_to_string(dir.join("pyproject.toml")).unwrap();
        assert!(
            pyproject.contains("[project.scripts]"),
            "{sdk}: job entry point"
        );
        assert!(
            pyproject.ends_with('\n'),
            "{sdk}: rendered files keep their final newline"
        );
    }
}

/// The standard agent templates are copies by design (no template inheritance), so
/// their SDK-neutral files must not drift apart. Only llm.py, config.py, the SDK's
/// tests, and docs/manifests may differ.
#[test]
fn standard_agent_templates_share_identical_sdk_neutral_files() {
    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    let shared = [
        "src/{{ project_name }}/agent.py.j2",
        "src/{{ project_name }}/tools/__init__.py.j2",
        "src/{{ project_name }}/tools/planner.py.j2",
        "src/{{ project_name }}/tools/example_tool.py.j2",
        "src/{{ project_name }}/prompts/system.md.j2",
        "src/{{ project_name }}/prompts/planning.md.j2",
        "src/{{ project_name }}/prompts/review.md.j2",
        "evals/runner.py.j2",
        "evals/cases/example.json.j2",
        "evals/cases/guardrail.json.j2",
        "resources/{{ project_name }}_job.yml.j2",
        "resources/{{ project_name }}_serving.yml.j2",
    ];
    let reference = templates.join("agent-anthropic/files");
    for (_, template) in STANDARD_AGENT_SDKS.iter().skip(1) {
        let files = templates.join(template).join("files");
        for rel in shared {
            let expected = std::fs::read_to_string(reference.join(rel)).unwrap();
            let actual = std::fs::read_to_string(files.join(rel))
                .unwrap_or_else(|e| panic!("{template}/{rel}: {e}"));
            assert!(
                expected == actual,
                "{template}/{rel} has drifted from agent-anthropic"
            );
        }
    }
}

// --- decision layer ---

#[test]
fn agent_new_decisions_flag_adds_the_decision_layer_to_every_agent_template() {
    let base = tempfile::tempdir().unwrap();
    let runs: [(&str, &[&str]); 4] = [
        ("anthropic", &["--sdk", "anthropic"]),
        ("openai", &["--sdk", "openai"]),
        ("baml", &["--sdk", "baml"]),
        ("dbos", &["--sdk", "openai", "--runtime", "durable"]),
    ];
    for (label, flags) in runs {
        for (backend, needs_typesafe) in [("jev", true), ("llm", false)] {
            let name = format!("{label}_{backend}");
            let mut args = flags.to_vec();
            args.extend(["--decisions", backend]);
            let dir = agent_new(base.path(), &name, &args);
            let decisions = dir.join("src").join(&name).join("decisions");
            for file in ["__init__.py", "jev.py", "llm.py", "questions.toml"] {
                assert!(decisions.join(file).is_file(), "{name}: missing {file}");
            }
            let questions = std::fs::read_to_string(decisions.join("questions.toml")).unwrap();
            assert!(
                questions.contains(&format!("backend = \"{backend}\"")),
                "{name}"
            );
            let pyproject = std::fs::read_to_string(dir.join("pyproject.toml")).unwrap();
            assert_eq!(pyproject.contains("typesafe-sdk"), needs_typesafe, "{name}");
            assert!(dir.join("tests/test_decisions.py").is_file(), "{name}");
        }
        // Off by default.
        let name = format!("{label}_default");
        let dir = agent_new(base.path(), &name, flags);
        assert!(
            !dir.join("src").join(&name).join("decisions").exists(),
            "{name}"
        );
    }
}

#[test]
fn mcp_scaffold_agent_passes_decision_backend_through() {
    let base = tempfile::tempdir().unwrap();
    let project_dir = base.path().join("dbosdecide");
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{{"name":"scaffold_agent","arguments":{{"sdk":"anthropic","runtime":"durable","dir":"{}","variables":{{"project_name":"dbosdecide","description":"test","decision_backend":"jev","ai_tools":"generic"}}}}}}}}"#,
        project_dir.display()
    );
    let responses = mcp_call(&format!("{req}\n"));
    let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
    assert!(!is_error, "scaffold_agent returned error: {responses:?}");
    assert!(project_dir.join("src/dbosdecide/steps/triage.py").is_file());
}

/// The decision layer is shared verbatim across every agent template; only the
/// LLM backend's wiring differs (and BAML answers through its own `Decide`).
#[test]
fn agent_templates_share_identical_decision_layer_files() {
    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    let read = |template: &str, rel: &str| {
        std::fs::read_to_string(templates.join(template).join("files").join(rel))
            .unwrap_or_else(|e| panic!("{template}/{rel}: {e}"))
    };
    let all = [
        "agent-openai",
        "agent-baml",
        "agent-pydantic-ai",
        "agent-dbos",
    ];
    for rel in [
        "src/{{ project_name }}/decisions/__init__.py.j2",
        "src/{{ project_name }}/decisions/jev.py.j2",
        "src/{{ project_name }}/decisions/questions.toml.j2",
    ] {
        let expected = read("agent-anthropic", rel);
        for template in all {
            assert!(
                read(template, rel) == expected,
                "{template}/{rel} has drifted"
            );
        }
    }
    let rel = "src/{{ project_name }}/decisions/llm.py.j2";
    assert!(read("agent-openai", rel) == read("agent-anthropic", rel));
    assert!(read("agent-pydantic-ai", rel) == read("agent-anthropic", rel));
    assert!(read("agent-openai", "src/{{ project_name }}/agent.py.j2").contains("_triage_gate"));
}

#[test]
fn agent_new_pydantic_ai_scaffolds_standard_and_durable_projects() {
    let base = tempfile::tempdir().unwrap();
    let dir = agent_new(base.path(), "pyd", &["--sdk", "pydantic-ai"]);
    let pyproject = std::fs::read_to_string(dir.join("pyproject.toml")).unwrap();
    assert!(pyproject.contains("pydantic-ai-slim"));

    let dir = agent_new(
        base.path(),
        "pyd_durable",
        &["--sdk", "pydantic-ai", "--runtime", "durable"],
    );
    let llm = std::fs::read_to_string(dir.join("src/pyd_durable/steps/llm.py")).unwrap();
    assert!(llm.contains("def _pydantic_ai_backend("));
    assert!(llm.contains("return _pydantic_ai_backend"));
}

#[test]
fn mcp_scaffold_agent_supports_pydantic_ai() {
    let base = tempfile::tempdir().unwrap();
    for (runtime, name) in [("standard", "pydstd"), ("durable", "pyddur")] {
        let project_dir = base.path().join(name);
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":14,"method":"tools/call","params":{{"name":"scaffold_agent","arguments":{{"sdk":"pydantic-ai","runtime":"{runtime}","dir":"{}","variables":{{"project_name":"{name}","description":"test","ai_tools":"generic"}}}}}}}}"#,
            project_dir.display()
        );
        let responses = mcp_call(&format!("{req}\n"));
        let is_error = responses[0]["result"]["isError"].as_bool().unwrap_or(false);
        assert!(!is_error, "{runtime}: {responses:?}");
        let pyproject = std::fs::read_to_string(project_dir.join("pyproject.toml")).unwrap();
        assert!(pyproject.contains("pydantic-ai-slim"), "{runtime}");
    }
}

// --- espal update -------------------------------------------------------------

/// Write a `demo` directory template at `<templates>/demo` with the given
/// version and `files/` contents (relative path → contents).
fn write_demo_template(templates: &std::path::Path, version: &str, files: &[(&str, &str)]) {
    let demo = templates.join("demo");
    let files_dir = demo.join("files");
    // Rewrite the files/ dir from scratch so removed files really disappear.
    if files_dir.exists() {
        std::fs::remove_dir_all(&files_dir).unwrap();
    }
    std::fs::create_dir_all(&files_dir).unwrap();
    std::fs::write(
        demo.join("template.toml"),
        format!(
            "[template]\nname = \"demo\"\ndescription = \"demo\"\nversion = \"{version}\"\n\n\
             [variables]\nproject_name = {{ prompt = \"Name\", default = \"demo\" }}\n"
        ),
    )
    .unwrap();
    for (rel, contents) in files {
        let full = files_dir.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, contents).unwrap();
    }
}

/// Scaffold a `demo` project from a v0.1.0 directory template. Returns the
/// tempdir guard (keep alive), the project dir, and the templates dir.
fn init_demo_project(
    files: &[(&str, &str)],
) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let base = tempfile::tempdir().unwrap();
    let templates = base.path().join("templates");
    let xdg = base.path().join("xdg");
    let project = base.path().join("proj");
    std::fs::create_dir_all(templates.join("demo")).unwrap();
    std::fs::create_dir_all(xdg.join("espal")).unwrap();
    std::fs::create_dir_all(&project).unwrap();

    write_demo_template(&templates, "0.1.0", files);
    std::fs::write(
        xdg.join("espal").join("config.toml"),
        format!("[templates]\ndir = \"{}\"\n", templates.display()),
    )
    .unwrap();

    espal()
        .args(["init", "--template", "demo", "--no-prompt", "--dir"])
        .arg(&project)
        .env("XDG_CONFIG_HOME", &xdg)
        .assert()
        .success();

    (base, project, templates)
}

#[test]
fn update_applies_template_changes() {
    let (_base, project, templates) =
        init_demo_project(&[("config.yml", "version: 1\n"), ("keep.txt", "keep\n")]);

    // Bump to v0.2.0: edit config, add a file, delete keep.txt.
    write_demo_template(
        &templates,
        "0.2.0",
        &[("config.yml", "version: 2\n"), ("NEW.txt", "new\n")],
    );

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();

    assert_eq!(
        std::fs::read_to_string(project.join("config.yml")).unwrap(),
        "version: 2\n"
    );
    assert!(project.join("NEW.txt").is_file(), "new file not created");
    assert!(!project.join("keep.txt").exists(), "deleted file survived");
    assert!(
        std::fs::read_to_string(project.join(".espal/manifest.toml"))
            .unwrap()
            .contains("ref = \"0.2.0\""),
        "manifest ref not bumped"
    );
}

#[test]
fn update_preserves_unrelated_local_edits() {
    let (_base, project, templates) = init_demo_project(&[
        ("config.yml", "version: 1\n"),
        ("README.md", "# demo\n\nintro\n"),
    ]);

    // User edits README (which the template does NOT change) and adds an
    // untracked file.
    std::fs::write(project.join("README.md"), "# demo\n\nMY OWN NOTES\n").unwrap();
    std::fs::write(project.join("untracked.txt"), "mine\n").unwrap();

    // Template only bumps config.yml.
    write_demo_template(
        &templates,
        "0.2.0",
        &[
            ("config.yml", "version: 2\n"),
            ("README.md", "# demo\n\nintro\n"),
        ],
    );

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();

    // Local edits are byte-identical, no conflict markers introduced.
    assert_eq!(
        std::fs::read_to_string(project.join("README.md")).unwrap(),
        "# demo\n\nMY OWN NOTES\n"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("untracked.txt")).unwrap(),
        "mine\n"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("config.yml")).unwrap(),
        "version: 2\n"
    );
}

#[test]
fn update_same_line_conflict_writes_markers() {
    let (_base, project, templates) = init_demo_project(&[("config.yml", "shared: original\n")]);

    // User edits the same line the template will change.
    std::fs::write(project.join("config.yml"), "shared: mine\n").unwrap();

    write_demo_template(&templates, "0.2.0", &[("config.yml", "shared: upstream\n")]);

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success(); // conflicts are a normal outcome, exit 0

    let body = std::fs::read_to_string(project.join("config.yml")).unwrap();
    assert!(body.contains("<<<<<<<"), "missing conflict markers: {body}");
    assert!(body.contains("======="), "missing separator: {body}");
    assert!(body.contains(">>>>>>>"), "missing closing marker: {body}");
    assert!(body.contains("shared: mine"), "local edit lost: {body}");
    assert!(body.contains("shared: upstream"), "upstream lost: {body}");
}

#[test]
fn update_respects_local_deletion_of_upstream_changed_file() {
    let (_base, project, templates) =
        init_demo_project(&[("config.yml", "version: 1\n"), ("opt.txt", "orig\n")]);

    // User deletes opt.txt locally.
    std::fs::remove_file(project.join("opt.txt")).unwrap();

    // Template changes opt.txt.
    write_demo_template(
        &templates,
        "0.2.0",
        &[("config.yml", "version: 1\n"), ("opt.txt", "changed\n")],
    );

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();

    // Deletion is respected — the file is not resurrected.
    assert!(
        !project.join("opt.txt").exists(),
        "locally-deleted file was resurrected"
    );
}

#[test]
fn update_keeps_your_files_when_the_template_adds_its_own() {
    let (_home, project, templates) = init_demo_project(&[("a.txt", "one\n")]);
    std::fs::write(project.join("CLAUDE.md"), "my notes\n").unwrap();
    let config = project.join("espal.toml");
    let mut mine = std::fs::read_to_string(&config).unwrap();
    mine.push_str("\n# mine\n[tasks.test]\ncommand = \"make test\"\n");
    std::fs::write(&config, mine).unwrap();

    let demo = templates.join("demo");
    let manifest = std::fs::read_to_string(demo.join("template.toml")).unwrap();
    std::fs::write(
        demo.join("template.toml"),
        manifest + "\n[[files]]\nsrc = \"CLAUDE.md\"\noverwrite = false\n",
    )
    .unwrap();
    std::fs::write(demo.join("files/CLAUDE.md"), "@AGENTS.md\n").unwrap();
    std::fs::write(
        demo.join("files/espal.toml"),
        "[project]\nname = \"x\"\n\n[tasks.test]\ncommand = \"pytest\"\n\n[tasks.lint]\ncommand = \"ruff\"\n",
    )
    .unwrap();

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();
    assert_eq!(
        std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(),
        "my notes\n"
    );
    let merged = std::fs::read_to_string(&config).unwrap();
    assert!(!merged.contains("<<<<"), "{merged}");
    assert!(
        merged.contains("# mine") && merged.contains("make test"),
        "{merged}"
    );
    assert!(
        merged.contains("[tasks.lint]") && !merged.contains("pytest"),
        "{merged}"
    );
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

/// Coding agents follow these files literally, so everything they say to run
/// has to exist in the project.
#[test]
fn every_template_has_agent_instructions_that_work() {
    let base = tempfile::tempdir().unwrap();
    let all = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    let task = regex::Regex::new(r"espal run ([a-z][a-z-]*)").unwrap();
    let skill_row = regex::Regex::new(
        r"(?m)^\| `(ship-change|first-deploy|update-from-template|explain-history)`",
    )
    .unwrap();
    let resource = regex::Regex::new(r"databricks bundle run ([a-z]\w*)").unwrap();

    for entry in std::fs::read_dir(all).unwrap() {
        let template = entry.unwrap().file_name().into_string().unwrap();
        let dir = base.path().join(&template);
        // An empty PATH skips setup commands such as `uv sync`.
        let out = espal()
            .args(["init", "--no-prompt", "--template", &template, "--dir"])
            .arg(&dir)
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(out.status.success(), "{template}");

        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        let agents = read("AGENTS.md");
        assert!(!agents.is_empty(), "{template} has no AGENTS.md");
        assert!(
            !agents.contains("{{") && !agents.contains("{%"),
            "{template}"
        );
        assert!(read("CLAUDE.md").contains("AGENTS.md"), "{template}");

        // Both packages install a `pyspark` folder, so the last one installed
        // overwrites the other and imports fail some of the time.
        let deps = read("pyproject.toml");
        assert!(
            !(deps.contains("\"pyspark") && deps.contains("\"databricks-connect")),
            "{template} depends on both pyspark and databricks-connect"
        );

        // A template file without `.j2` is copied as is, placeholders included.
        for file in walk(&dir) {
            let body = std::fs::read_to_string(&file).unwrap_or_default();
            assert!(
                !body.contains("{{ project_name") && !body.contains("{% "),
                "{} has an unfilled placeholder",
                file.display()
            );
        }

        let listed: Vec<_> = skill_row.captures_iter(&agents).collect();
        assert!(listed.len() >= 3, "{template} doesn't list its skills");
        for c in listed {
            for folder in [".agents", ".claude"] {
                let path = format!("{folder}/skills/{}/SKILL.md", &c[1]);
                assert!(dir.join(&path).is_file(), "{template} lacks {path}");
            }
        }

        let config = read("espal.toml");
        let text = [
            agents,
            read("README.md"),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        ]
        .join("\n");
        for c in task.captures_iter(&text) {
            assert!(
                config.contains(&format!("[tasks.{}]", &c[1])),
                "{template} mentions `{}`, which is not a task",
                &c[0]
            );
        }

        // `bundle run` takes a job, pipeline or app; not a serving endpoint.
        let mut runnable = Vec::new();
        for sub in ["databricks.yml", "resources"] {
            let path = dir.join(sub);
            let files: Vec<_> = if path.is_dir() {
                std::fs::read_dir(&path)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .collect()
            } else {
                vec![path]
            };
            for file in files {
                let yml = std::fs::read_to_string(file).unwrap_or_default();
                let mut kind = "";
                for line in yml.lines() {
                    if let Some(key) = line.trim().strip_suffix(':') {
                        match line.len() - line.trim_start().len() {
                            2 => kind = key,
                            4 if ["jobs", "pipelines", "apps"].contains(&kind) => {
                                runnable.push(key.to_string());
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        for c in resource.captures_iter(&format!("{text}\n{config}")) {
            assert!(
                runnable.contains(&c[1].to_string()),
                "{template} says `{}`, but can only run {runnable:?}",
                &c[0]
            );
        }
    }
}

#[test]
fn update_dry_run_writes_nothing() {
    let (_base, project, templates) = init_demo_project(&[("config.yml", "version: 1\n")]);

    write_demo_template(
        &templates,
        "0.2.0",
        &[("config.yml", "version: 2\n"), ("NEW.txt", "new\n")],
    );

    espal()
        .args(["update", "--dry-run", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();

    // Nothing changed on disk.
    assert_eq!(
        std::fs::read_to_string(project.join("config.yml")).unwrap(),
        "version: 1\n"
    );
    assert!(!project.join("NEW.txt").exists(), "dry-run created a file");
    assert!(
        std::fs::read_to_string(project.join(".espal/manifest.toml"))
            .unwrap()
            .contains("ref = \"0.1.0\""),
        "dry-run bumped the manifest ref"
    );
}

#[test]
fn update_without_manifest_errors() {
    let dir = tempfile::tempdir().unwrap();
    // A plain directory with no .espal/ state.
    std::fs::write(dir.path().join("file.txt"), "hi").unwrap();

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(dir.path())
        .assert()
        .failure();
}

/// `git -C <dir> <args>` returning trimmed stdout (test helper).
fn git_stdout(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git failed");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write_remote_template(origin: &std::path::Path, version: &str, files: &[(&str, &str)]) {
    let demo = origin.join("demo");
    let files_dir = demo.join("files");
    if files_dir.exists() {
        std::fs::remove_dir_all(&files_dir).unwrap();
    }
    std::fs::create_dir_all(&files_dir).unwrap();
    std::fs::write(
        demo.join("template.toml"),
        format!(
            "[template]\nname = \"demo\"\ndescription = \"demo\"\nversion = \"{version}\"\n\n\
             [variables]\nproject_name = {{ prompt = \"Name\", default = \"demo\" }}\n"
        ),
    )
    .unwrap();
    for (rel, contents) in files {
        std::fs::write(files_dir.join(rel), contents).unwrap();
    }
}

#[test]
fn update_resolves_latest_remote_tag_and_cleans_worktrees() {
    let base = tempfile::tempdir().unwrap();
    let origin = base.path().join("origin");
    let xdg = base.path().join("xdg");
    let cache = base.path().join("cache");
    let project = base.path().join("proj");
    std::fs::create_dir_all(origin.join("demo")).unwrap();
    std::fs::create_dir_all(xdg.join("espal")).unwrap();
    std::fs::create_dir_all(&project).unwrap();

    // Remote templates repo at v0.1.0.
    git(&origin, &["init", "-q", "-b", "main"]);
    write_remote_template(
        &origin,
        "0.1.0",
        &[("config.yml", "version: 1\n"), ("keep.txt", "keep\n")],
    );
    git(&origin, &["add", "."]);
    git(&origin, &["commit", "-q", "-m", "v0.1.0"]);
    git(&origin, &["tag", "v0.1.0"]);

    std::fs::write(
        xdg.join("espal").join("config.toml"),
        format!(
            "[templates]\nremotes = [{{ name = \"demo-remote\", url = \"{}\" }}]\n",
            origin.display()
        ),
    )
    .unwrap();

    espal()
        .args(["init", "--template", "demo", "--no-prompt", "--dir"])
        .arg(&project)
        .env("XDG_CONFIG_HOME", &xdg)
        .env("XDG_CACHE_HOME", &cache)
        .assert()
        .success();

    let manifest = project.join(".espal/manifest.toml");
    let ref_v1 = read_ref(&manifest);
    assert_eq!(ref_v1.len(), 40, "init should pin a full commit SHA");

    // Publish v0.2.0: change config, add a file, delete keep.txt.
    write_remote_template(
        &origin,
        "0.2.0",
        &[("config.yml", "version: 2\n"), ("NEW.txt", "new\n")],
    );
    git(&origin, &["add", "."]);
    git(&origin, &["commit", "-q", "-m", "v0.2.0"]);
    git(&origin, &["tag", "v0.2.0"]);
    let sha_v2 = git_stdout(&origin, &["rev-parse", "v0.2.0"]);

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .env("XDG_CONFIG_HOME", &xdg)
        .env("XDG_CACHE_HOME", &cache)
        .assert()
        .success();

    assert_eq!(
        std::fs::read_to_string(project.join("config.yml")).unwrap(),
        "version: 2\n"
    );
    assert!(project.join("NEW.txt").is_file());
    assert!(!project.join("keep.txt").exists());
    assert_eq!(
        read_ref(&manifest),
        sha_v2,
        "update should pin the v0.2.0 SHA"
    );

    // The scratch worktree used to render the new ref must be cleaned up:
    // only the cache clone's own (main) worktree remains.
    let cache_repo = cache.join("espal/templates/demo-remote");
    let worktrees = git_stdout(&cache_repo, &["worktree", "list"]);
    assert_eq!(
        worktrees.lines().count(),
        1,
        "leftover worktree(s): {worktrees}"
    );

    // Offline re-run: with the origin gone, resolve from the local cache and
    // report up-to-date rather than erroring.
    std::fs::remove_dir_all(&origin).unwrap();
    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .env("XDG_CONFIG_HOME", &xdg)
        .env("XDG_CACHE_HOME", &cache)
        .assert()
        .success();
}

/// Clone `project` the way a teammate would: only committed files come along.
fn commit_and_clone(project: &std::path::Path, dest: &std::path::Path) {
    git(project, &["init", "-q", "-b", "main"]);
    git(project, &["add", "."]);
    git(project, &["commit", "-q", "-m", "init"]);
    git(
        project,
        &["clone", "-q", ".", dest.to_str().expect("utf-8 path")],
    );
}

/// Rewrite a project's state to the v0.8.0 layout: git-ignored baseline cache.
fn downgrade_to_cached_baseline(project: &std::path::Path) {
    let state = project.join(".espal");
    std::fs::create_dir_all(state.join("cache")).unwrap();
    std::fs::rename(
        state.join("baseline.json"),
        state.join("cache/baseline.json"),
    )
    .unwrap();
    std::fs::write(state.join(".gitignore"), "cache/\n").unwrap();
}

#[test]
fn update_works_from_a_fresh_clone() {
    let (base, project, templates) =
        init_demo_project(&[("config.yml", "version: 1\n"), ("mine.txt", "original\n")]);
    std::fs::write(project.join("mine.txt"), "edited\n").unwrap();
    let clone = base.path().join("teammate");
    commit_and_clone(&project, &clone);

    write_demo_template(
        &templates,
        "0.2.0",
        &[("config.yml", "version: 2\n"), ("mine.txt", "original\n")],
    );
    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&clone)
        .assert()
        .success();

    let read = |f: &str| std::fs::read_to_string(clone.join(f)).unwrap();
    assert_eq!(read("config.yml"), "version: 2\n");
    assert_eq!(read("mine.txt"), "edited\n");
}

#[test]
fn update_migrates_cached_baseline_even_when_up_to_date() {
    let (_base, project, _templates) = init_demo_project(&[("config.yml", "version: 1\n")]);
    downgrade_to_cached_baseline(&project);

    espal()
        .args(["update", "--dry-run", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();
    assert!(
        !project.join(".espal/baseline.json").exists(),
        "dry run wrote"
    );

    let out = espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("commit it"));
    assert!(project.join(".espal/baseline.json").is_file());
    assert!(!project.join(".espal/cache").exists());
}

#[test]
fn update_without_any_baseline_explains_recovery() {
    let (base, project, templates) = init_demo_project(&[("config.yml", "version: 1\n")]);
    downgrade_to_cached_baseline(&project);
    let clone = base.path().join("teammate");
    commit_and_clone(&project, &clone);
    write_demo_template(&templates, "0.2.0", &[("config.yml", "version: 2\n")]);

    let out = espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&clone)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("commit that file"));
    assert_eq!(
        std::fs::read_to_string(clone.join("config.yml")).unwrap(),
        "version: 1\n"
    );
}

/// Projects generated when the tool was named `dex` keep working in place, and
/// a template that renamed its config carries the user's tasks across.
#[test]
fn legacy_dex_project_runs_and_updates() {
    let (_base, project, templates) = init_demo_project(&[
        ("espal.toml", "[project]\nname = \"demo\"\n"),
        ("a.txt", "1\n"),
    ]);
    // Rewind to the old layout: dex.toml, .dex/, and `dex.toml` in the baseline.
    std::fs::rename(project.join("espal.toml"), project.join("dex.toml")).unwrap();
    std::fs::rename(project.join(".espal"), project.join(".dex")).unwrap();
    let baseline = project.join(".dex/baseline.json");
    let body = std::fs::read_to_string(&baseline).unwrap();
    std::fs::write(&baseline, body.replace("espal.toml", "dex.toml")).unwrap();
    let config = "[project]\nname = \"demo\"\n\n[tasks.hi]\ncommand = \"echo custom\"\n";
    std::fs::write(project.join("dex.toml"), config).unwrap();

    let run_task = || {
        let out = espal()
            .args(["run", "hi"])
            .current_dir(&project)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).contains("custom")
    };
    assert!(run_task(), "task in dex.toml not found");

    write_demo_template(
        &templates,
        "0.2.0",
        &[
            ("espal.toml", "# v2\n[project]\nname = \"demo\"\n"),
            ("a.txt", "2\n"),
        ],
    );
    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();

    assert_eq!(
        std::fs::read_to_string(project.join("espal.toml")).unwrap(),
        format!("# v2\n{config}")
    );
    assert!(!project.join("dex.toml").exists());
    assert_eq!(
        std::fs::read_to_string(project.join("a.txt")).unwrap(),
        "2\n"
    );
    assert!(run_task(), "task lost in the rename");
}

/// A teammate on a new machine: no committed baseline, no template cache, and
/// the recorded commit is older than what a shallow clone brings down.
#[test]
fn update_rebuilds_missing_baseline_from_recorded_commit() {
    let base = tempfile::tempdir().unwrap();
    let origin = base.path().join("origin");
    let xdg = base.path().join("xdg");
    let project = base.path().join("proj");
    std::fs::create_dir_all(origin.join("demo")).unwrap();
    std::fs::create_dir_all(xdg.join("espal")).unwrap();
    std::fs::create_dir_all(&project).unwrap();

    let publish = |version: &str, files: &[(&str, &str)]| {
        write_remote_template(&origin, version, files);
        git(&origin, &["add", "."]);
        git(&origin, &["commit", "-q", "-m", version]);
    };
    git(&origin, &["init", "-q", "-b", "main"]);
    publish(
        "0.1.0",
        &[("config.yml", "version: 1\n"), ("mine.txt", "a\n")],
    );
    // file:// so that git honors --depth, as it does for real remotes.
    std::fs::write(
        xdg.join("espal/config.toml"),
        format!(
            "[templates]\nremotes = [{{ name = \"demo-remote\", url = \"file://{}\" }}]\n",
            origin.display()
        ),
    )
    .unwrap();
    espal()
        .args(["init", "--template", "demo", "--no-prompt", "--dir"])
        .arg(&project)
        .env("XDG_CONFIG_HOME", &xdg)
        .env("XDG_CACHE_HOME", base.path().join("cache"))
        .assert()
        .success();

    std::fs::write(project.join("mine.txt"), "edited\n").unwrap();
    downgrade_to_cached_baseline(&project);
    let clone = base.path().join("teammate");
    commit_and_clone(&project, &clone);
    assert!(!clone.join(".espal/cache").exists());

    publish(
        "0.2.0",
        &[("config.yml", "version: 2\n"), ("mine.txt", "a\n")],
    );
    publish(
        "0.3.0",
        &[("config.yml", "version: 3\n"), ("mine.txt", "a\n")],
    );

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&clone)
        .env("XDG_CONFIG_HOME", base.path().join("empty"))
        .env("XDG_CACHE_HOME", base.path().join("teammate-cache"))
        .assert()
        .success();

    let read = |f: &str| std::fs::read_to_string(clone.join(f)).unwrap();
    assert_eq!(read("config.yml"), "version: 3\n");
    assert_eq!(read("mine.txt"), "edited\n");
    assert!(clone.join(".espal/baseline.json").is_file());
}

fn read_ref(manifest: &std::path::Path) -> String {
    std::fs::read_to_string(manifest)
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("ref = "))
        .map(|v| v.trim().trim_matches('"').to_string())
        .expect("manifest has no ref")
}

#[test]
fn update_runs_post_update_hook() {
    // Template carries a post_update hook that renders against the answers.
    let base = tempfile::tempdir().unwrap();
    let templates = base.path().join("templates");
    let xdg = base.path().join("xdg");
    let project = base.path().join("proj");
    std::fs::create_dir_all(templates.join("demo").join("files")).unwrap();
    std::fs::create_dir_all(xdg.join("espal")).unwrap();
    std::fs::create_dir_all(&project).unwrap();

    let demo = templates.join("demo");
    std::fs::write(
        demo.join("template.toml"),
        "[template]\nname = \"demo\"\ndescription = \"demo\"\nversion = \"0.1.0\"\n\n\
         [variables]\nproject_name = { prompt = \"Name\", default = \"demo\" }\n\n\
         [hooks]\npost_update = \"touch HOOK_RAN_{{ project_name }}\"\n",
    )
    .unwrap();
    std::fs::write(demo.join("files").join("config.yml"), "version: 1\n").unwrap();
    std::fs::write(
        xdg.join("espal").join("config.toml"),
        format!("[templates]\ndir = \"{}\"\n", templates.display()),
    )
    .unwrap();

    espal()
        .args(["init", "--template", "demo", "--no-prompt", "--dir"])
        .arg(&project)
        .env("XDG_CONFIG_HOME", &xdg)
        .assert()
        .success();

    // The hook is recorded in the manifest.
    assert!(
        std::fs::read_to_string(project.join(".espal/manifest.toml"))
            .unwrap()
            .contains("post_update"),
        "manifest should record the post_update hook"
    );

    // Bump the template so the update is non-empty and the hook fires.
    std::fs::write(
        demo.join("template.toml"),
        "[template]\nname = \"demo\"\ndescription = \"demo\"\nversion = \"0.2.0\"\n\n\
         [variables]\nproject_name = { prompt = \"Name\", default = \"demo\" }\n\n\
         [hooks]\npost_update = \"touch HOOK_RAN_{{ project_name }}\"\n",
    )
    .unwrap();
    std::fs::write(demo.join("files").join("config.yml"), "version: 2\n").unwrap();

    espal()
        .args(["update", "--no-prompt", "--dir"])
        .arg(&project)
        .assert()
        .success();

    // The hook ran with `{{ project_name }}` rendered from the answers.
    assert!(
        project.join("HOOK_RAN_proj").exists(),
        "post_update hook did not run (or wasn't rendered)"
    );
}

#[test]
fn setup_connects_all_agents_and_keeps_other_servers() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join(".mcp.json");
    std::fs::write(&config, r#"{"mcpServers":{"other":{"command":"x"}}}"#).unwrap();
    espal()
        .args(["setup", "--all", "--dir"])
        .arg(dir.path())
        .assert()
        .success();
    let config = std::fs::read_to_string(config).unwrap();
    assert!(config.contains("other") && config.contains("espal"));
    for file in [
        ".claude/skills/espal/SKILL.md",
        ".agents/skills/espal/SKILL.md",
        ".vscode/mcp.json",
        ".cursor/mcp.json",
        ".codex/config.toml",
    ] {
        assert!(dir.path().join(file).exists(), "{file}");
    }
}

#[test]
fn setup_dry_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    espal()
        .args(["setup", "claude", "--dry-run", "--dir"])
        .arg(dir.path())
        .assert()
        .success();
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
}

#[test]
fn setup_without_a_terminal_needs_an_agent() {
    let dir = tempfile::tempdir().unwrap();
    espal()
        .args(["setup", "--dir"])
        .arg(dir.path())
        .write_stdin("")
        .assert()
        .failure();
}

// --- espal context ---

/// A repository where `src/load.py` has two commits, the second one with a reason.
fn repo_with_history() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    git(dir.path(), &["init", "-q"]);
    write("src/load.py", "read()\nwrite()\n");
    write("resources/job.yml", "a: 1\n");
    commit_all(dir.path(), "feat: load events");
    write("src/load.py", "read()\ndedupe()\nwrite()\n");
    write("resources/job.yml", "a: 2\n");
    commit_all(
        dir.path(),
        "fix: drop repeats\n\nThe source resends events after a timeout.",
    );
    dir
}

#[test]
fn context_why_gives_the_reason_for_a_line() {
    let repo = repo_with_history();
    // An uncommitted line above must not shift the answer.
    std::fs::write(
        repo.path().join("src/load.py"),
        "import x\nread()\ndedupe()\nwrite()\n",
    )
    .unwrap();
    let why = |target: &str| {
        let out = espal()
            .current_dir(repo.path())
            .args(["context", "why", target])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    let line = why("src/load.py:3");
    assert!(line.contains("fix: drop repeats"), "{line}");
    assert!(line.contains("resends events after a timeout"), "{line}");
    assert!(!line.contains("feat: load events"), "{line}");
    assert!(why("src/load.py:1").contains("Not committed yet"));

    let file = why("src/load.py");
    assert!(file.contains("feat: load events"), "{file}");
    assert!(file.contains("resources/job.yml (2 commits)"), "{file}");
    assert!(file.contains("aren't committed yet"), "{file}");
}

#[test]
fn context_why_refuses_what_it_cannot_explain() {
    let repo = repo_with_history();
    for (target, message) in [
        ("missing.py", "no history for missing.py"),
        ("../elsewhere.py", "outside this repository"),
        ("src/load.py:3-1", "aren't a valid range"),
        ("src/load.py:90", "git command failed"),
    ] {
        let out = espal()
            .current_dir(repo.path())
            .args(["context", "why", target])
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && error.contains(message), "{error}");
    }
}

#[test]
fn explain_code_says_when_the_template_wrote_it() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("proj");
    let args = serde_json::json!({
        "template": "dabs-package", "dir": dir,
        "variables": { "project_name": "proj" }
    });
    mcp_tool(home.path(), "scaffold_project", args).unwrap();
    git(&dir, &["init", "-q"]);
    commit_all(&dir, "feat: start");

    let explain = |extra: serde_json::Value| {
        let mut args = serde_json::json!({ "dir": dir, "path": "pyproject.toml" });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        mcp_tool(home.path(), "explain_code", args)
    };
    let whole = explain(serde_json::json!({})).unwrap();
    assert!(
        whole.contains("exactly what the dabs-package template wrote"),
        "{whole}"
    );

    let mut text = std::fs::read_to_string(dir.join("pyproject.toml")).unwrap();
    text.push_str("# our own addition\n");
    std::fs::write(dir.join("pyproject.toml"), &text).unwrap();
    commit_all(&dir, "chore: note");
    assert!(
        explain(serde_json::json!({}))
            .unwrap()
            .contains("changed it since")
    );
    let last = text.lines().count();
    let ours = explain(serde_json::json!({ "start_line": last })).unwrap();
    assert!(!ours.contains("template"), "{ours}");
    assert!(ours.contains("chore: note"), "{ours}");

    assert!(explain(serde_json::json!({ "end_line": 2 })).is_err());
}

#[test]
fn context_sync_groups_by_the_projects_own_areas() {
    let repo = repo_with_history();
    let index = || {
        espal()
            .args(["context", "sync", "--dir"])
            .arg(repo.path())
            .assert()
            .success();
        std::fs::read_to_string(repo.path().join(".context/wiki/INDEX.md")).unwrap()
    };
    let detected = index();
    assert!(detected.contains("### 1. resources/"), "{detected}");
    assert!(!detected.contains("Template Engine"), "{detected}");

    std::fs::write(
        repo.path().join("espal.toml"),
        "[project]\nname = \"p\"\n[[context.areas]]\nname = \"Ingestion\"\npaths = [\"src\", \"resources\"]\n",
    )
    .unwrap();
    assert!(index().contains("### 1. Ingestion"));
}

/// Stand-ins for `databricks` and `ug`, which only print or record what they're given.
#[cfg(unix)]
fn fake_databricks_tools(summary: &str) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let bin = tempfile::tempdir().unwrap();
    let write = |name: &str, body: &str| {
        let path = bin.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    write(
        "databricks",
        &format!(
            "case \"$1\" in\nbundle) echo '{summary}' ;;\nauth) echo '{{\"details\":{{\"host\":\"https://w\"}}}}' ;;\nesac"
        ),
    );
    write("ug", "echo \"$@\" > \"$(dirname \"$0\")/ug.log\"");
    bin
}

#[cfg(unix)]
#[test]
fn setup_data_connects_the_projects_own_genie_agent() {
    let run = |summary: &str, extra: &[&str]| {
        let bin = fake_databricks_tools(summary);
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("databricks.yml"), "").unwrap();
        let out = espal()
            .args(["setup", "claude", "--data", "--dir"])
            .arg(project.path())
            .args(extra)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.path().display()))
            .output()
            .unwrap();
        let asked = std::fs::read_to_string(bin.path().join("ug.log")).unwrap_or_default();
        (out, asked)
    };

    let deployed = r#"{"resources":{"genie_agents":{"a":{"display_name":"sales","id":"01f0"}}}}"#;
    let (out, asked) = run(deployed, &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        asked.trim(),
        "mcp add --agents claude --names genie-space:01f0 --workspace https://w"
    );
    let (_, asked) = run(deployed, &["--dry-run"]);
    assert_eq!(asked, "", "a dry run must not connect anything");

    let (_, asked) = run(r#"{"resources":{}}"#, &[]);
    assert!(asked.contains("system.ai.genie_one_mcp"), "{asked}");

    let (out, asked) = run(r#"{"resources":{"genie_agents":{"a":{}}}}"#, &[]);
    assert!(!out.status.success(), "an undeployed agent can't be used");
    assert_eq!(asked, "");
}

#[test]
fn agent_new_langgraph_scaffolds_agent_bricks() {
    let tmp = tempfile::tempdir().unwrap();
    let answers = tmp.path().join("answers.toml");
    std::fs::write(
        &answers,
        "[values]\nproject_name = \"quarterly_sales_helper\"\ndescription = \"Answers \\\"sales\\\" questions\"\n\
         genie_space_id = \"0123456789abcdef0123456789abcdef\"\nkeep_history = true\n",
    )
    .unwrap();
    let dir = tmp.path().join("sales");
    espal()
        .args(["agent", "new", "--sdk", "langgraph", "--no-prompt", "--dir"])
        .arg(&dir)
        .arg("--answers")
        .arg(&answers)
        .assert()
        .success();

    let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap();
    let agent: toml::Table = toml::from_str(&read("agent.toml")).unwrap();
    // Agent Bricks allows 17 characters, and none may be a trailing hyphen.
    assert_eq!(
        agent["agent"]["deployment_name"].as_str(),
        Some("quarterly-sales-h")
    );
    assert_eq!(
        agent["tools"][0]["source"]["space_id"].as_str(),
        Some("0123456789abcdef0123456789abcdef")
    );
    assert!(agent.contains_key("session_store") && agent.contains_key("memory_store"));
    let pyproject: toml::Table = toml::from_str(&read("pyproject.toml")).unwrap();
    assert_eq!(
        pyproject["project"]["description"].as_str(),
        Some("Answers \"sales\" questions")
    );
    assert!(dir.join(".agentbricks/project.toml").exists());

    let output = espal()
        .args(["agent", "new", "--sdk", "langgraph", "--decisions", "llm"])
        .args(["--no-prompt", "--dir"])
        .arg(tmp.path().join("other"))
        .assert()
        .failure()
        .get_output()
        .clone();
    assert!(String::from_utf8_lossy(&output.stderr).contains("--decisions isn't available"));
}
