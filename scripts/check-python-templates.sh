#!/usr/bin/env bash
# Scaffold every Python template except agent-* (see check-agent-templates.sh) with
# defaults, all options on, and all options off. Then check that each project installs,
# lints and passes its tests, and that its wheel has the entry points its jobs call.
#
# Usage: scripts/check-python-templates.sh [template ...]
#   ESPAL=path/to/espal    binary to use (default: target/debug/espal)
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
export repo_root espal="${ESPAL:-$repo_root/target/debug/espal}"
templates=("$@")
if [ ${#templates[@]} -eq 0 ]; then
  for f in "$repo_root"/templates/*/files/pyproject.toml.j2; do
    t="$(basename "$(dirname "$(dirname "$f")")")"
    [[ "$t" == agent-* ]] || templates+=("$t")
  done
fi
work="$(mktemp -d)"
export work
trap 'rm -rf "$work"' EXIT

check() {
  local template="$1" variant="$2" dir log b e
  dir="$work/$template-$variant/demo_project"
  mkdir -p "$(dirname "$dir")"
  log="$dir.log"
  fail() { echo "FAIL $template ($variant): $1"; cat "$log"; exit 1; }

  : > "$dir.toml"
  if [ "$variant" != defaults ]; then
    for b in $(awk '/^\[\[/{n=""} /^name = /{gsub(/"/,"",$3); n=$3} /^type = "bool"/{print n}' \
        "$repo_root/templates/$template/template.toml"); do
      if [ "$variant" = on ]; then echo "$b = true"; else echo "$b = false"; fi >> "$dir.toml"
    done
  fi
  # Empty PATH: skip on_success hooks; the same steps run below.
  PATH="" "$espal" init --template "$template" --no-prompt --standards "$dir.toml" \
    --dir "$dir" > "$log" 2>&1 || fail scaffold
  cd "$dir"
  uv sync > "$log" 2>&1 || fail "uv sync"
  ! grep -qi "unknown field" "$log" || fail "pyproject.toml has unknown settings"
  uv run ruff check . > "$log" 2>&1 || fail "ruff check"
  uv run pytest -q > "$log" 2>&1 || fail pytest
  if grep -rq python_wheel_task --include='*.yml' --exclude-dir=.venv .; then
    uv build --wheel > "$log" 2>&1 || fail "uv build"
    unzip -p dist/*.whl '*/entry_points.txt' > "$log" 2>&1 || fail "wheel has no entry points"
    for e in $(grep -rh 'entry_point:' --include='*.yml' --exclude-dir=.venv . | awk '{print $2}'); do
      grep -q "^$e = " "$log" || fail "no entry point named $e"
    done
  fi
  echo "ok   $template ($variant)"
}
export -f check

for t in "${templates[@]}"; do for v in defaults on off; do echo "$t $v"; done; done |
  xargs -P "${JOBS:-4}" -L1 bash -c 'set -uo pipefail; check "$@"' _ ||
  { echo "Some Python templates failed." >&2; exit 1; }
echo "All Python template variants passed."
