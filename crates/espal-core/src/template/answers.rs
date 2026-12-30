//! Turning a template's variables into values without asking anyone.
//!
//! The CLI prompts for each variable; agents and scripts supply a set of answers
//! up front. Both use the same defaults, `when` rules and type conversions, so
//! they live here.

use std::collections::{BTreeMap, HashMap};

use crate::error::{EspalError, TemplateError};
use crate::template::variables::{VariableSpec, VariableType};

/// Where values come from, highest priority first.
#[derive(Default)]
pub struct AnswerSources<'a> {
    /// Answers already on record for a project. They can't be changed.
    pub recorded: Option<&'a BTreeMap<String, toml::Value>>,
    /// Values the caller supplied. These are checked against the variable's rules.
    pub provided: Option<&'a serde_json::Map<String, serde_json::Value>>,
    /// Values from a standards file.
    pub standards: Option<&'a HashMap<String, String>>,
    /// Default for `project_name`, usually derived from the folder name.
    pub project_name: Option<&'a str>,
}

/// Values for every variable, and which of them nobody chose.
#[derive(Debug, Default)]
pub struct ResolvedAnswers {
    pub values: HashMap<String, minijinja::Value>,
    /// `(name, value)` taken from the standards file.
    pub from_standards: Vec<(String, String)>,
    /// `(name, value)` taken from the template's defaults.
    pub defaulted: Vec<(String, String)>,
    /// Supplied values that had no effect, because the variable doesn't apply.
    pub unused: Vec<String>,
}

/// Resolve every variable, reporting all problems at once.
pub fn resolve_answers(
    specs: &[VariableSpec],
    sources: &AnswerSources<'_>,
) -> Result<ResolvedAnswers, EspalError> {
    let mut out = ResolvedAnswers::default();
    let mut problems = Vec::new();

    if let Some(provided) = sources.provided {
        for name in provided.keys() {
            if !specs.iter().any(|s| &s.name == name) {
                let known: Vec<&str> = specs.iter().map(|s| s.name.as_str()).collect();
                problems.push(format!(
                    "unknown variable '{name}' (expected one of: {})",
                    known.join(", ")
                ));
            }
        }
    }

    for spec in specs {
        let provided = sources.provided.and_then(|p| p.get(&spec.name));
        let default = effective_default(spec, sources.project_name);

        if let Some(when) = &spec.when
            && !evaluate_when(when, &out.values)
        {
            if provided.is_some() {
                out.unused.push(spec.name.clone());
            }
            out.values
                .insert(spec.name.clone(), skipped_default(spec, &default));
            continue;
        }

        if let Some(recorded) = sources.recorded.and_then(|r| r.get(&spec.name)) {
            if let Some(json) = provided
                && typed_value(spec, json).ok() != Some(toml_val_to_minijinja(recorded))
            {
                problems.push(format!(
                    "'{}' was already answered when the project was created and can't be changed here",
                    spec.name
                ));
            }
            out.values
                .insert(spec.name.clone(), toml_val_to_minijinja(recorded));
            continue;
        }

        if let Some(json) = provided {
            match typed_value(spec, json) {
                Ok(value) => {
                    if spec.required && value.as_str().is_some_and(|s| s.trim().is_empty()) {
                        problems.push(missing(spec));
                    }
                    out.values.insert(spec.name.clone(), value);
                }
                Err(message) => problems.push(message),
            }
            continue;
        }

        if let Some(raw) = sources.standards.and_then(|s| s.get(&spec.name)) {
            out.from_standards.push((spec.name.clone(), raw.clone()));
            out.values
                .insert(spec.name.clone(), prefill_to_value(&spec.var_type, raw));
            continue;
        }

        let value = default_value(spec, &default);
        if spec.required && value.as_str().is_some_and(str::is_empty) {
            problems.push(missing(spec));
        }
        out.defaulted.push((spec.name.clone(), value.to_string()));
        out.values.insert(spec.name.clone(), value);
    }

    if problems.is_empty() {
        Ok(out)
    } else {
        Err(EspalError::Template(TemplateError::InvalidAnswers(
            problems.join("; "),
        )))
    }
}

fn missing(spec: &VariableSpec) -> String {
    format!("'{}' is required ({})", spec.name, spec.prompt)
}

/// Convert a supplied JSON value to the variable's type, checking its rules.
fn typed_value(spec: &VariableSpec, json: &serde_json::Value) -> Result<minijinja::Value, String> {
    use serde_json::Value;

    let wrong = |expected: &str| format!("'{}' should be {expected}, got {json}", spec.name);

    match spec.var_type {
        VariableType::Bool => match json {
            Value::Bool(b) => Ok(minijinja::Value::from(*b)),
            Value::String(s) if s.eq_ignore_ascii_case("true") => Ok(minijinja::Value::from(true)),
            Value::String(s) if s.eq_ignore_ascii_case("false") => {
                Ok(minijinja::Value::from(false))
            }
            _ => Err(wrong("true or false")),
        },
        VariableType::Multi => {
            let items: Vec<String> = match json {
                Value::String(s) => s.split(',').map(|i| i.trim().to_string()).collect(),
                Value::Array(a) => a
                    .iter()
                    .map(|i| i.as_str().map(|s| s.trim().to_string()))
                    .collect::<Option<_>>()
                    .ok_or_else(|| wrong("a list of strings"))?,
                _ => return Err(wrong("a list of strings")),
            };
            let items: Vec<String> = items.into_iter().filter(|i| !i.is_empty()).collect();
            for item in &items {
                spec.validate_value(item).map_err(|e| e.to_string())?;
            }
            Ok(minijinja::Value::from(items.join(",")))
        }
        VariableType::String | VariableType::Choice => {
            let text = match json {
                Value::String(s) => s.clone(),
                Value::Number(_) | Value::Bool(_) => json.to_string(),
                _ => return Err(wrong("text")),
            };
            // An optional value may be left blank even when it has a pattern.
            if !text.is_empty() || spec.var_type == VariableType::Choice {
                spec.validate_value(&text).map_err(|e| e.to_string())?;
            }
            Ok(minijinja::Value::from(text))
        }
    }
}

fn effective_default(spec: &VariableSpec, project_name: Option<&str>) -> String {
    match project_name {
        Some(name) if spec.name == "project_name" => name.to_string(),
        _ => spec
            .default
            .as_ref()
            .map(toml_value_to_string)
            .unwrap_or_default(),
    }
}

/// The value a variable takes when nobody answers it. `effective_default` is the
/// default as text, after any special-casing by the caller.
#[must_use]
pub fn default_value(spec: &VariableSpec, effective_default: &str) -> minijinja::Value {
    match spec.var_type {
        VariableType::Bool => prefill_to_value(&spec.var_type, effective_default),
        VariableType::Choice if effective_default.is_empty() => minijinja::Value::from(
            spec.choices
                .as_ref()
                .and_then(|c| c.first().cloned())
                .unwrap_or_default(),
        ),
        _ => minijinja::Value::from(effective_default.to_string()),
    }
}

/// The value of a variable whose `when` condition is false.
#[must_use]
pub fn skipped_default(spec: &VariableSpec, effective_default: &str) -> minijinja::Value {
    prefill_to_value(&spec.var_type, effective_default)
}

/// Coerce a pre-fill string (from a preset or standards file) into a typed value.
///
/// Preset and standards values always arrive as strings. Without this coercion a
/// `bool` pre-filled as `"false"` becomes a non-empty — and therefore *truthy* —
/// string, silently enabling the `[[files]]` conditions and `{% if %}` blocks
/// that gate on it. Bools use the same empty-or-`"true"` convention as defaults;
/// other types stay strings.
#[must_use]
pub fn prefill_to_value(var_type: &VariableType, raw: &str) -> minijinja::Value {
    match var_type {
        VariableType::Bool => minijinja::Value::from(raw.is_empty() || raw == "true"),
        _ => minijinja::Value::from(raw.to_string()),
    }
}

/// Convert a typed TOML value (from a saved answer), preserving bool → bool and
/// string → string so template conditionals behave correctly on replay.
#[must_use]
pub fn toml_val_to_minijinja(v: &toml::Value) -> minijinja::Value {
    match v {
        toml::Value::Boolean(b) => minijinja::Value::from(*b),
        toml::Value::String(s) => minijinja::Value::from(s.clone()),
        toml::Value::Integer(i) => minijinja::Value::from(*i),
        toml::Value::Float(f) => minijinja::Value::from(*f),
        _ => minijinja::Value::from(v.to_string()),
    }
}

/// Render a TOML default value as text.
#[must_use]
pub fn toml_value_to_string(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Evaluate a Jinja2 boolean expression against already-resolved variables.
///
/// Evaluation errors count as `false`, so a bad `when` expression skips the
/// variable rather than failing the whole command.
#[must_use]
pub fn evaluate_when(expr: &str, vars: &HashMap<String, minijinja::Value>) -> bool {
    let env = minijinja::Environment::new();
    let source = format!("{{% if {expr} %}}true{{% else %}}false{{% endif %}}");
    env.render_str(&source, vars)
        .is_ok_and(|r| r.trim() == "true")
}

/// Normalize a folder name into a valid Python module name.
///
/// Templates use `project_name` as a module path, so `my-agent` has to become
/// `my_agent`: `src/my-agent/` would be a `SyntaxError` at import time.
#[must_use]
pub fn slugify_project_name(name: &str) -> String {
    let lowered: String = name
        .chars()
        .map(|c| match c {
            'A'..='Z' => c.to_ascii_lowercase(),
            'a'..='z' | '0'..='9' | '_' => c,
            _ => '_',
        })
        .collect();

    match lowered.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => lowered,
        _ => format!("p_{lowered}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn specs() -> Vec<VariableSpec> {
        #[derive(serde::Deserialize)]
        struct Doc {
            variables: Vec<VariableSpec>,
        }
        toml::from_str::<Doc>(
            r#"
            [[variables]]
            name = "project_name"
            prompt = "Name"
            required = true
            validate = "^[a-z][a-z0-9_]*$"
            [[variables]]
            name = "cloud"
            prompt = "Cloud"
            type = "choice"
            choices = ["azure", "aws"]
            [[variables]]
            name = "serving"
            prompt = "Serving?"
            type = "bool"
            default = false
            [[variables]]
            name = "endpoint"
            prompt = "Endpoint"
            when = "serving"
            default = "main"
            [[variables]]
            name = "tools"
            prompt = "Tools"
            type = "multi"
            choices = ["claude", "cursor"]
            default = "claude"
            "#,
        )
        .unwrap()
        .variables
    }

    fn resolve(provided: serde_json::Value) -> Result<ResolvedAnswers, EspalError> {
        resolve_answers(
            &specs(),
            &AnswerSources {
                provided: provided.as_object(),
                project_name: Some("demo"),
                ..Default::default()
            },
        )
    }

    #[test]
    fn defaults_are_used_and_reported() {
        let r = resolve(json!({"cloud": "aws"})).unwrap();
        assert_eq!(r.values["project_name"].as_str(), Some("demo"));
        assert_eq!(r.values["cloud"].as_str(), Some("aws"));
        assert!(!r.values["serving"].is_true());
        let names: Vec<&str> = r.defaulted.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["project_name", "serving", "tools"]);
    }

    #[test]
    fn values_are_converted_to_the_declared_type() {
        let r = resolve(json!({"serving": "true", "tools": ["claude", "cursor"]})).unwrap();
        assert!(r.values["serving"].is_true());
        assert_eq!(r.values["tools"].as_str(), Some("claude,cursor"));
        assert!(!resolve(json!({"serving": "false"})).unwrap().values["serving"].is_true());
    }

    #[test]
    fn every_problem_is_reported_at_once() {
        let err = resolve(json!({
            "project_name": "My App", "cloud": "gcp", "serving": 3,
            "tools": ["vim"], "clod": "aws"
        }))
        .unwrap_err()
        .to_string();
        for part in [
            "My App",
            "gcp",
            "'serving'",
            "vim",
            "unknown variable 'clod'",
        ] {
            assert!(err.contains(part), "missing {part}: {err}");
        }
    }

    #[test]
    fn required_value_without_a_default_is_an_error() {
        let err = resolve_answers(&specs(), &AnswerSources::default())
            .unwrap_err()
            .to_string();
        assert!(err.contains("'project_name' is required"), "{err}");
        assert!(resolve(json!({"project_name": ""})).is_err());
    }

    #[test]
    fn value_for_a_variable_that_does_not_apply_is_reported() {
        let r = resolve(json!({"endpoint": "other"})).unwrap();
        assert_eq!(r.unused, ["endpoint"]);
        assert_eq!(r.values["endpoint"].as_str(), Some("main"));
    }

    #[test]
    fn standards_fill_gaps_but_lose_to_supplied_values() {
        let standards = HashMap::from([
            ("cloud".to_string(), "aws".to_string()),
            ("serving".to_string(), "false".to_string()),
        ]);
        let provided = json!({"cloud": "azure"});
        let r = resolve_answers(
            &specs(),
            &AnswerSources {
                provided: provided.as_object(),
                standards: Some(&standards),
                project_name: Some("demo"),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(r.values["cloud"].as_str(), Some("azure"));
        assert!(!r.values["serving"].is_true());
        assert_eq!(r.from_standards.len(), 1);
    }

    #[test]
    fn recorded_answers_cannot_be_changed() {
        let recorded = BTreeMap::from([(
            "cloud".to_string(),
            toml::Value::String("azure".to_string()),
        )]);
        let run = |provided: serde_json::Value| {
            resolve_answers(
                &specs(),
                &AnswerSources {
                    recorded: Some(&recorded),
                    provided: provided.as_object(),
                    project_name: Some("demo"),
                    ..Default::default()
                },
            )
        };
        assert_eq!(
            run(json!({"cloud": "azure"})).unwrap().values["cloud"].as_str(),
            Some("azure")
        );
        let err = run(json!({"cloud": "aws"})).unwrap_err().to_string();
        assert!(err.contains("already answered"), "{err}");
    }

    #[test]
    fn prefilled_false_is_not_truthy() {
        assert!(!prefill_to_value(&VariableType::Bool, "false").is_true());
        assert!(!prefill_to_value(&VariableType::Bool, "nope").is_true());
        assert!(prefill_to_value(&VariableType::Bool, "true").is_true());
        assert!(prefill_to_value(&VariableType::Bool, "").is_true());
        let v = prefill_to_value(&VariableType::Choice, "workspace");
        assert_eq!(v.as_str(), Some("workspace"));
    }
}
