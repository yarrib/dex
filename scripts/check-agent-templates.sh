#!/usr/bin/env bash
# Scaffold agent-* template variants and run each generated project's own checks:
# uv sync, ruff check, ruff format --check, pytest (all offline — no API keys).
#
# Usage: scripts/check-agent-templates.sh [template ...]
#   ESPAL=path/to/espal    binary to use (default: target/debug/espal)
#   KEEP=1             keep the scaffolded projects for inspection
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
espal="${ESPAL:-$repo_root/target/debug/espal}"
templates=("$@")
if [ ${#templates[@]} -eq 0 ]; then
  templates=(agent-anthropic agent-openai agent-baml agent-pydantic-ai agent-dbos agent-bricks)
fi
work="$(mktemp -d)"
if [ "${KEEP:-0}" = 1 ]; then echo "work dir: $work"; else trap 'rm -rf "$work"' EXIT; fi

failed=()
for template in "${templates[@]}"; do
  manifest="$repo_root/templates/$template/template.toml"
  # One variant per value of each choice that changes generated code.
  variants=(default)
  if grep -q '^name = "llm_sdk"' "$manifest"; then
    variants=(sdk=openai sdk=anthropic sdk=pydantic_ai)
  fi
  if grep -q '^name = "decision_backend"' "$manifest"; then
    expanded=()
    for v in "${variants[@]}"; do
      for b in none jev llm; do expanded+=("${v#default}${v:+,}decisions=$b"); done
    done
    variants=("${expanded[@]}")
  fi
  for variant in "${variants[@]}"; do
    variant="${variant#,}"
    name="${template//-/_}_$(echo "$variant" | tr -c 'a-z0-9\n' '_')"
    name="${name%_}"
    dir="$work/$name"
    mkdir -p "$dir"
    # Non-default answers exercise the conditional files and escaping.
    {
      # A long package name catches lines that only fit for short names.
      echo 'project_name = "a_deliberately_long_package_name_for_lint"'
      echo 'autonomous = false'
      echo 'deploy_target = "serving_endpoint"'
      echo "description = \"Answers questions about the team's data\""
      echo 'bad_output = "a \"leaked\" secret"'
      echo 'writes = "the orders table"'
      echo 'genie_space_id = "0123456789abcdef0123456789abcdef"'
      echo 'keep_history = true'
      case "$variant" in *sdk=*) sdk="${variant#*sdk=}"; echo "llm_sdk = \"${sdk%%,*}\"" ;; esac
      case "$variant" in *decisions=*) echo "decision_backend = \"${variant#*decisions=}\"" ;; esac
    } > "$work/$name.toml"
    echo "==> $template ($variant)"
    if ! (
      "$espal" init --template "$template" --dir "$dir" --no-prompt --standards "$work/$name.toml" >/dev/null &&
      cd "$dir" &&
      uv sync --quiet &&
      { [ ! -d baml_src ] || uv run --quiet baml-cli generate >/dev/null; } &&
      uv run --quiet ruff check . &&
      uv run --quiet ruff format --check . &&
      uv run --quiet pytest -q &&
      { [ ! -f agent.toml ] || uv run --quiet agentbricks doctor >/dev/null; }
    ); then
      failed+=("$template/$variant")
    fi
  done
done

if [ ${#failed[@]} -gt 0 ]; then
  echo "FAILED: ${failed[*]}" >&2
  exit 1
fi
echo "All agent template variants passed."
