#!/usr/bin/env bash
# Fails when a chart under charts/ differs from <base-ref> without a higher
# `version` in its Chart.yaml. Compares against the working tree, so it also
# works before committing.
set -euo pipefail

base="${1:?usage: scripts/check-chart-versions.sh <base-ref>}"
cd "$(git rev-parse --show-toplevel)"

if ! git rev-parse --verify --quiet "${base}^{commit}" >/dev/null; then
  echo "error: '${base}' is not a commit" >&2
  exit 2
fi
merge_base="$(git merge-base "$base" HEAD)"

semver='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'

# Reads a Chart.yaml on stdin.
version_of() {
  sed -n 's/^version:[[:space:]]*//p' | tr -d "\"'" | head -n 1
}

# True when $1 is a higher MAJOR.MINOR.PATCH than $2.
is_greater() {
  local IFS=.
  local -a new=($1) old=($2)
  local i
  for i in 0 1 2; do
    if ((new[i] > old[i])); then return 0; fi
    if ((new[i] < old[i])); then return 1; fi
  done
  return 1
}

status=0
for chart_file in charts/*/Chart.yaml; do
  dir="$(dirname "$chart_file")"
  new="$(version_of <"$chart_file")"

  if [[ ! $new =~ $semver ]]; then
    echo "FAIL $dir: version '$new' is not MAJOR.MINOR.PATCH"
    status=1
    continue
  fi
  if ! git cat-file -e "${merge_base}:${chart_file}" 2>/dev/null; then
    echo "ok   $dir: new chart at $new"
    continue
  fi
  if git diff --quiet "$merge_base" -- "$dir" &&
    [[ -z "$(git ls-files --others --exclude-standard -- "$dir")" ]]; then
    echo "ok   $dir: unchanged at $new"
    continue
  fi

  old="$(git show "${merge_base}:${chart_file}" | version_of)"
  if is_greater "$new" "$old"; then
    echo "ok   $dir: $old -> $new"
  else
    echo "FAIL $dir: changed since $base, but version is $new (was $old). Raise version in $chart_file."
    status=1
  fi
done
exit "$status"
