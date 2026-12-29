#!/usr/bin/env bash
# Scaffold every Databricks template, with every option on and off, and run
# `databricks bundle validate` on each target. Warnings (such as unknown fields) fail
# the check. Uses a local fake workspace, so no account is needed.
#
# Usage: scripts/check-bundle-templates.sh [template ...]
#   ESPAL=path/to/espal       binary to use (default: target/debug/espal)
#   DATABRICKS=path/to/cli    Databricks CLI (default: databricks on PATH)
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
export espal="${ESPAL:-$repo_root/target/debug/espal}"
export databricks="${DATABRICKS:-databricks}"
templates=("$@")
if [ ${#templates[@]} -eq 0 ]; then
  for f in "$repo_root"/templates/*/files/databricks.yml.j2; do
    templates+=("$(basename "$(dirname "$(dirname "$f")")")")
  done
fi

work="$(mktemp -d)"
export work
port="${PORT:-8765}"
python3 "$repo_root/scripts/fake-databricks.py" "$port" &
server=$!
trap 'kill $server 2>/dev/null; rm -rf "$work"' EXIT
for _ in $(seq 50); do (: < "/dev/tcp/127.0.0.1/$port") 2>/dev/null && break; sleep 0.1; done

export HOME="$work" NO_PROXY=127.0.0.1 no_proxy=127.0.0.1
export DATABRICKS_HOST="http://127.0.0.1:$port" DATABRICKS_TOKEN=fake
export BUNDLE_VAR_warehouse_id=0123456789abcdef BUNDLE_VAR_lakebase_instance=demo
export BUNDLE_VAR_service_principal_id=00000000-0000-0000-0000-000000000000

# One line per variant: template|label|answers (";"-separated TOML)
variants() {
  local manifest="$repo_root/templates/$1/template.toml" bools
  bools="$(awk '/^\[\[/{n=""} /^name = /{gsub(/"/,"",$3); n=$3} /^type = "bool"/{print n}' "$manifest")"
  echo "$1|defaults|"
  local on="" off=""
  for b in $bools; do on+="$b = true;"; off+="$b = false;"; done
  if [ -n "$bools" ]; then echo "$1|all on|$on"; echo "$1|all off|$off"; fi
  echo "$1|python 3.11|python_version = \"3.11\""
  # Each value of every other choice, one at a time.
  awk '/^\[\[/{n=""} /^name = /{gsub(/"/,"",$3); n=$3}
       /^choices = /{sub(/^choices = \[/,""); sub(/\].*/,""); k=split($0,a,/, */);
         if (n!="" && n!="python_version") for(i=1;i<=k;i++) print n" = "a[i]}' "$manifest" |
    while read -r line; do echo "$1|$line|$line"; done
}

check() {
  IFS='|' read -r template label answers <<< "$1"
  local dir log target ok=1
  dir="$(mktemp -d "$work/p.XXXXXX")"
  log="$dir.log"
  tr ';' '\n' <<< "project_name = \"demo_project\";$answers" > "$dir.toml"
  # Empty PATH: skip on_success hooks (uv sync) that validation doesn't need.
  if ! PATH="" "$espal" init --template "$template" --dir "$dir" --no-prompt \
      --standards "$dir.toml" > "$log" 2>&1; then
    echo "FAIL $template ($label): scaffold"; cat "$log"; return 1
  fi
  # Point pinned targets at the fake workspace.
  sed -i -E "s#^( +host: )https://.*#\1$DATABRICKS_HOST#" "$dir/databricks.yml"
  for target in $(awk '/^targets:/{t=1;next} /^[a-z]/{t=0} t&&/^  [a-z]+:/{sub(/:.*/,"");print $1}' "$dir/databricks.yml"); do
    (cd "$dir" && "$databricks" bundle validate --target "$target") > "$log" 2>&1 || ok=0
    if [ $ok = 0 ] || grep -qE '^(Warning|Error)' "$log"; then
      echo "FAIL $template ($label), target $target"; cat "$log"; return 1
    fi
  done
  echo "ok   $template ($label)"
}
export -f check

for t in "${templates[@]}"; do variants "$t"; done |
  xargs -d '\n' -P "${JOBS:-4}" -I{} bash -c 'check "$1"' _ {} || { echo "Some bundle templates failed." >&2; exit 1; }
echo "All bundle template variants passed."
