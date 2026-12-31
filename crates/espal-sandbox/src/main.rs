//! The program behind the docs sandbox, run in the browser as WebAssembly (WASI).
//!
//! It creates projects with the same `espal-core` code as `espal init`. In the
//! browser the target folder is in memory, and the page reads the files from there.
//! Results are JSON on stdout. A problem with the input goes to stderr.
//!
//! ```text
//! espal-sandbox templates
//! espal-sandbox variables <template>
//! espal-sandbox new <template> <answers as JSON> <folder>
//! espal-sandbox render <template text> <values as TOML>
//! ```

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use espal_core::skills::{install_template_skills, resolve_install_targets};
use espal_core::template::answers::{
    AnswerSources, evaluate_when, resolve_answers, toml_value_to_string,
};
use espal_core::template::registry::{list_templates, load_template};
use espal_core::template::{TemplateEngine, TemplateSource, VariableType};
use espal_core::update::{SourceKind, SourceRef};
use espal_core::{EspalError, create_project};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["templates"] => templates().map_err(message),
        ["variables", name] => variables(name).map_err(message),
        ["new", name, answers, folder] => new(name, answers, Path::new(folder)),
        ["render", text, values] => render(text, values),
        _ => Err("unknown command".to_string()),
    };
    match result {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // for `map_err`
fn message(error: EspalError) -> String {
    error.to_string()
}

fn templates() -> Result<Value, EspalError> {
    let mut all = list_templates(&TemplateSource::Embedded)?;
    all.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(all
        .iter()
        .map(|t| json!({"name": t.name, "description": t.description}))
        .collect())
}

fn variables(name: &str) -> Result<Value, EspalError> {
    let template = load_template(&TemplateSource::Embedded, name)?;
    Ok(template
        .variables
        .iter()
        .map(|v| {
            json!({
                "name": v.name,
                "prompt": v.prompt,
                "type": match v.var_type {
                    VariableType::String => "string",
                    VariableType::Bool => "bool",
                    VariableType::Choice => "choice",
                    VariableType::Multi => "multi",
                },
                "required": v.required,
                "default": v.default.as_ref().map(toml_value_to_string),
                "choices": v.choices,
            })
        })
        .collect())
}

/// Create a project, and list the questions that don't apply to these answers.
fn new(name: &str, answers: &str, folder: &Path) -> Result<Value, String> {
    let template = load_template(&TemplateSource::Embedded, name).map_err(message)?;
    let answers: Value = serde_json::from_str(answers).map_err(|e| e.to_string())?;
    let sources = AnswerSources {
        provided: answers.as_object(),
        ..Default::default()
    };
    let values = resolve_answers(&template.variables, &sources)
        .map_err(message)?
        .values;

    let source = SourceRef {
        kind: SourceKind::Embedded,
        location: None,
        remote_name: None,
        git_ref: template.meta.version.clone(),
    };
    let created = create_project(&template, &source, folder, &values, espal_core::VERSION)
        .map_err(message)?;
    let mut warnings = created.warnings;
    if !template.suggested_skills.is_empty() {
        let targets = resolve_install_targets(&values);
        let skills = install_template_skills(folder, &template.suggested_skills, &targets)
            .map_err(message)?;
        warnings.extend(skills.warnings);
    }

    let skipped: Vec<&str> = template
        .variables
        .iter()
        .filter(|v| {
            v.when
                .as_ref()
                .is_some_and(|when| !evaluate_when(when, &values))
        })
        .map(|v| v.name.as_str())
        .collect();
    Ok(json!({"skipped": skipped, "warnings": warnings}))
}

fn render(text: &str, values: &str) -> Result<Value, String> {
    let values: toml::Table = toml::from_str(values).map_err(|e| e.message().to_string())?;
    TemplateEngine::new()
        .render_string(text, &minijinja::Value::from_serialize(&values))
        .map(Value::from)
        .map_err(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_every_template_ready_to_update() {
        for template in templates().unwrap().as_array().unwrap() {
            let name = template["name"].as_str().unwrap();
            let mut answers = json!({});
            for v in variables(name).unwrap().as_array().unwrap() {
                if v["required"] == true && v["default"].is_null() {
                    answers[v["name"].as_str().unwrap()] = "demo".into();
                }
            }
            let folder = tempfile::tempdir().unwrap();
            let out = new(name, &answers.to_string(), folder.path()).unwrap();
            assert_eq!(out["warnings"], json!([]), "{name}");
            for file in ["espal.toml", ".espal/manifest.toml", ".espal/baseline.json"] {
                assert!(folder.path().join(file).is_file(), "{name}: {file}");
            }
        }
    }

    #[test]
    fn bad_answers_say_what_is_wrong() {
        let folder = tempfile::tempdir().unwrap();
        let error = new("default", r#"{"project_name": "Not Valid"}"#, folder.path()).unwrap_err();
        assert!(error.contains("project_name"), "{error}");
    }

    #[test]
    fn renders_text_with_toml_values() {
        let text = "{% if ci %}CI for {{ name }}{% endif %}";
        let out = render(text, "name = \"demo\"\nci = true").unwrap();
        assert_eq!(out, "CI for demo");
        assert!(render("{{ name", "").is_err());
        assert!(render("", "name =").is_err());
    }
}
