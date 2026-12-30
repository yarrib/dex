//! Shared interactive variable prompting for `espal init` and `espal update`.
//!
//! Both commands resolve a template's variables into a `minijinja` context the
//! same way: honor `when` conditions, take pre-filled/known answers verbatim,
//! and otherwise prompt (or fall back to defaults under `--no-prompt`). This
//! module owns the per-variable prompt so the two commands can't drift.

use dialoguer::{Confirm, Input, MultiSelect, Select};

use espal_core::EspalError;
use espal_core::template::answers::default_value;
use espal_core::template::variables::{VariableSpec, VariableType};

/// Produce a value for one variable, either by prompting or — under
/// `no_prompt` — from its effective default.
///
/// `effective_default` is the already-resolved default as a string (the caller
/// applies any special-casing, e.g. deriving `project_name` from the dir).
pub fn prompt_variable(
    spec: &VariableSpec,
    effective_default: &str,
    no_prompt: bool,
) -> Result<minijinja::Value, EspalError> {
    if no_prompt {
        return Ok(default_value(spec, effective_default));
    }

    let val = match spec.var_type {
        VariableType::Choice => {
            let choices = spec.choices.as_deref().unwrap_or(&[]);
            let default_idx = choices
                .iter()
                .position(|c| c == effective_default)
                .unwrap_or(0);
            let selection = Select::new()
                .with_prompt(&spec.prompt)
                .items(choices)
                .default(default_idx)
                .interact()
                .map_err(io_error)?;
            minijinja::Value::from(choices[selection].clone())
        }
        VariableType::Multi => {
            let choices = spec.choices.as_deref().unwrap_or(&[]);
            let preselected: Vec<&str> = effective_default
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let defaults: Vec<bool> = choices
                .iter()
                .map(|c| preselected.contains(&c.as_str()))
                .collect();
            let selections = MultiSelect::new()
                .with_prompt(&spec.prompt)
                .items(choices)
                .defaults(&defaults)
                .interact()
                .map_err(io_error)?;
            let picked: Vec<String> = selections.into_iter().map(|i| choices[i].clone()).collect();
            minijinja::Value::from(picked.join(","))
        }
        VariableType::Bool => {
            let default = effective_default.is_empty() || effective_default == "true";
            let answer = Confirm::new()
                .with_prompt(&spec.prompt)
                .default(default)
                .interact()
                .map_err(io_error)?;
            minijinja::Value::from(answer)
        }
        _ => {
            let mut input = Input::<String>::new().with_prompt(&spec.prompt);
            if !effective_default.is_empty() {
                input = input.default(effective_default.to_string());
            }

            if let Some(pattern) = &spec.validate {
                let re = regex::Regex::new(pattern).ok();
                let pattern_str = pattern.clone();
                input = input.validate_with(move |val: &String| -> Result<(), String> {
                    if let Some(ref re) = re {
                        if re.is_match(val) {
                            Ok(())
                        } else {
                            Err(format!(
                                "value '{val}' does not match pattern '{pattern_str}'"
                            ))
                        }
                    } else {
                        Ok(())
                    }
                });
            }

            let answer = input.interact_text().map_err(io_error)?;
            minijinja::Value::from(answer)
        }
    };
    Ok(val)
}

pub(crate) fn io_error(e: impl std::fmt::Display) -> EspalError {
    EspalError::Io {
        path: std::path::PathBuf::from("<stdin>"),
        source: std::io::Error::other(e.to_string()),
    }
}
