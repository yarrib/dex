#!/usr/bin/env bash
# Scaffold agent-* template variants and run each generated project's own checks:
# uv sync, ruff check, ruff format --check, pytest (all offline — no API keys).
#
# Usage: scripts/check-agent-templates.sh [template ...]
#   DEX=path/to/dex    binary to use (default: target/debug/dex)
#   KEEP=1             keep the scaffolded projects for inspection
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
dex="${DEX:-$repo_root/target/debug/dex}"
templates=("$@")
if [ ${#templates[@]} -eq 0 ]; then
  templates=(agent-anthropic agent-openai agent-baml)
fi
work="$(mktemp -d)"
if [ "${KEEP:-0}" = 1 ]; then echo "work dir: $work"; else trap 'rm -rf "$work"' EXIT; fi

failed=()
for template in "${templates[@]}"; do
  backends=(default)
  if grep -q '^name = "decision_backend"' "$repo_root/templates/$template/template.toml"; then
    backends=(none jev llm)
  fi
  for backend in "${backends[@]}"; do
    name="${template//-/_}_${backend}"
    dir="$work/$name"
    mkdir -p "$dir"
    # Non-default answers exercise the conditional files and escaping.
    {
      echo 'autonomous = false'
      echo 'deploy_target = "serving_endpoint"'
      echo "description = \"Answers questions about the team's data\""
      echo 'bad_output = "a \"leaked\" secret"'
      echo 'writes = "the orders table"'
      [ "$backend" = default ] || echo "decision_backend = \"$backend\""
    } > "$work/$name.toml"
    echo "==> $template ($backend)"
    if ! (
      "$dex" init --template "$template" --dir "$dir" --no-prompt --standards "$work/$name.toml" >/dev/null &&
      cd "$dir" &&
      uv sync --quiet &&
      { [ ! -d baml_src ] || uv run --quiet baml-cli generate >/dev/null; } &&
      uv run --quiet ruff check . &&
      uv run --quiet ruff format --check . &&
      uv run --quiet pytest -q
    ); then
      failed+=("$template/$backend")
    fi
  done
done

if [ ${#failed[@]} -gt 0 ]; then
  echo "FAILED: ${failed[*]}" >&2
  exit 1
fi
echo "All agent template variants passed."
