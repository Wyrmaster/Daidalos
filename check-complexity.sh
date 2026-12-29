#!/usr/bin/env bash
# Fails when a function has a cyclomatic complexity above 11 (cognitive complexity is enforced by clippy).
set -euo pipefail
cd "$(dirname "$0")"
MAX=11

if ! command -v rust-code-analysis-cli >/dev/null 2>&1; then
  echo "rust-code-analysis-cli is not installed. Install it with: cargo install rust-code-analysis-cli" >&2
  exit 2
fi
if ! command -v jq >/dev/null 2>&1; then
  echo "jq is required (Fedora: sudo dnf install jq)" >&2
  exit 2
fi

report=$(rust-code-analysis-cli -m -O json -p crates -I '*.rs' 2>/dev/null)
if [ -z "$report" ] || [ "$(printf '%s\n' "$report" | jq -s 'length')" -eq 0 ]; then
  echo "rust-code-analysis produced no report; no files analysed" >&2
  exit 3
fi
violations=$(printf '%s\n' "$report" | jq -r --argjson max "$MAX" '
  def walk_spaces: ., (.spaces[]? | walk_spaces);
  . as $file
  | [walk_spaces]
  | .[]
  | select(.kind == "function" and .metrics.cyclomatic.sum > $max)
  | "\($file.name):\(.start_line) \(.name) cyclomatic=\(.metrics.cyclomatic.sum)"')

if [ -n "$violations" ]; then
  echo "Cyclomatic complexity above $MAX:" >&2
  echo "$violations" >&2
  exit 1
fi
echo "Complexity OK (cyclomatic <= $MAX)"
