#!/usr/bin/env bash
# Works out which of the CI jobs a change needs, so that the ones it cannot
# affect do not run. The repository is private, so every job is paid for by
# the minute, and the Windows ones at a higher rate (docs/decisions.md,
# decision 14).
#
#   changed-areas.sh                 decide for the event this run is for, and
#                                    write `engine=` and `app=` to $GITHUB_OUTPUT
#   changed-areas.sh --classify      read paths on standard input, one a line,
#                                    and print the two answers
#   changed-areas.sh --self-test     check the rules below against examples
#
# The rules, which are the whole of what there is to maintain here:
#
# - The engine jobs check the Rust workspace's default members. They run when
#   a crate, the test data, a file a crate's tests read, or anything shared
#   changes.
# - The app jobs check the Tauri shell and its front end. They run when the
#   app, a crate the app is built from, or anything shared changes.
# - Shared: the workspace's manifests and build settings, and this workflow.
#
# When in doubt, everything runs: an event this script does not know, a
# comparison it cannot make, and a manual run all get both jobs.
set -euo pipefail

# Patterns are shell patterns matched against the whole path; `*` matches
# any run of characters, slashes included.
SHARED=('Cargo.toml' 'Cargo.lock' 'rust-toolchain.toml' 'rustfmt.toml' 'clippy.toml' '.cargo/*' '.gitattributes' '.github/*')
# docs/do-not-laser.md is here because a test in ember-core reads it. A test
# that reads a file outside these paths must add the file to this line.
ENGINE=('crates/*' 'testdata/*' 'docs/do-not-laser.md')
# Every workspace crate the app depends on, directly or through another,
# must be on this line; a test in app/src-tauri/src/lib.rs checks that it is.
# The app's tests also read docs/app-commands.md and the fixtures.
APP=('app/*' 'docs/app-commands.md' 'testdata/fixtures/*' 'crates/ember-core/*' 'crates/ember-export/*' 'crates/ember-geom/*' 'crates/ember-import/*' 'crates/ember-job/*' 'crates/ember-photo/*' 'crates/ember-sim/*' 'crates/ember-text/*' 'crates/ember-trace/*')

matches() {
  local path="$1" pattern
  shift
  for pattern in "$@"; do
    # Unquoted on purpose: the right-hand side is a pattern.
    # shellcheck disable=SC2053
    if [[ "$path" == $pattern ]]; then
      return 0
    fi
  done
  return 1
}

# Reads paths on standard input and prints `engine=true|false` and
# `app=true|false`.
classify() {
  local engine=false app=false path
  while IFS= read -r path || [ -n "$path" ]; do
    [ -z "$path" ] && continue
    if matches "$path" "${SHARED[@]}"; then
      engine=true
      app=true
    fi
    if matches "$path" "${ENGINE[@]}"; then
      engine=true
    fi
    if matches "$path" "${APP[@]}"; then
      app=true
    fi
  done
  echo "engine=$engine"
  echo "app=$app"
}

everything() {
  echo "engine=true"
  echo "app=true"
}

self_test() {
  local failures=0
  expect() {
    local wanted="$1" found
    shift
    found="$(printf '%s\n' "$@" | classify | tr '\n' ' ')"
    if [ "$found" != "$wanted " ]; then
      echo "FAIL: [$*] gave [$found], expected [$wanted]" >&2
      failures=$((failures + 1))
    fi
  }
  # Documents alone need neither job.
  expect "engine=false app=false" "PLAN.md" "CLAUDE.md" "README.md" "docs/decisions.md" "docs/xtool-facts.md"
  expect "engine=false app=false" "docs/brief.md"
  expect "engine=false app=false" ""
  # The command line, the fixture generator and golden files are the
  # engine's alone.
  expect "engine=true app=false" "crates/emberline-cli/src/commands/photo.rs" "PLAN.md"
  expect "engine=true app=false" "testdata/golden/ember-job/wood/photo/report.json"
  expect "engine=true app=false" "crates/ember-fixtures/src/catalog.rs"
  # Every crate the app is built from, since Phase 2 wired it to the engine.
  expect "engine=true app=true" "crates/ember-photo/src/lib.rs"
  expect "engine=true app=true" "crates/ember-trace/README.md"
  expect "engine=true app=true" "crates/ember-export/src/svg.rs"
  expect "engine=true app=true" "crates/ember-job/src/check.rs"
  # The fixtures, which the app's tests read too.
  expect "engine=true app=true" "testdata/fixtures/shapes/badge.png"
  # The one document a crate's tests read.
  expect "engine=true app=false" "docs/do-not-laser.md"
  # The app workstream.
  expect "engine=false app=true" "app/src/App.tsx" "app/package-lock.json" "docs/app-commands.md"
  expect "engine=false app=true" "app/src-tauri/src/lib.rs"
  expect "engine=false app=true" "docs/app-commands.md"
  # The crate both are built from.
  expect "engine=true app=true" "crates/ember-core/src/units.rs"
  # Anything shared.
  expect "engine=true app=true" "Cargo.lock"
  expect "engine=true app=true" "Cargo.toml"
  expect "engine=true app=true" "rust-toolchain.toml"
  expect "engine=true app=true" "clippy.toml"
  expect "engine=true app=true" ".cargo/config.toml"
  expect "engine=true app=true" ".github/workflows/ci.yml"
  expect "engine=true app=true" ".github/scripts/changed-areas.sh"
  expect "engine=true app=true" ".gitattributes"
  # A mixture is the union.
  expect "engine=true app=true" "app/src/App.tsx" "crates/ember-sim/src/lib.rs" "PLAN.md"
  # Names that only look like the ones above.
  expect "engine=false app=false" "docs/Cargo.toml.md" "notes/crates.txt" "application/readme.md"
  expect "engine=false app=false" "docs/app/notes.md" "docs/crates/notes.md"
  if [ "$failures" -ne 0 ]; then
    echo "$failures of the examples failed" >&2
    return 1
  fi
  echo "the rules give the expected answer for every example"
}

decide() {
  local event="${GITHUB_EVENT_NAME:-}" base="" head="HEAD"
  case "$event" in
    pull_request)
      # The checkout is the merge of the pull request into its base; its
      # first parent is the base, so this is exactly what the pull request
      # would change.
      base="HEAD^1"
      ;;
    push)
      base="${BEFORE_SHA:-}"
      if [ -z "$base" ] || [ -z "${base//0/}" ]; then
        echo "no earlier commit to compare with: everything runs" >&2
        everything
        return
      fi
      # The clone is shallow; fetch the commit that was there before if it
      # is not already here.
      git cat-file -e "$base^{commit}" 2>/dev/null ||
        git fetch --quiet --depth=1 origin "$base" 2>/dev/null || true
      ;;
    *)
      echo "event '$event': everything runs" >&2
      everything
      return
      ;;
  esac

  # --no-renames: a file that was moved is listed under its old path as well
  # as its new one, so moving a file out of a crate still counts as a change
  # to the crate. quotePath off: a name with letters outside ASCII is listed
  # as it is, not in quotes with escapes that no pattern would match.
  local changed
  if ! changed="$(git -c core.quotePath=false diff --name-only --no-renames "$base" "$head" 2>/dev/null)"; then
    echo "the change could not be compared with $base: everything runs" >&2
    everything
    return
  fi
  echo "changed files:" >&2
  printf '%s\n' "$changed" | sed 's/^/  /' >&2
  printf '%s\n' "$changed" | classify
}

case "${1:-}" in
  --self-test) self_test ;;
  --classify) classify ;;
  "")
    answer="$(decide)"
    echo "$answer"
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
      echo "$answer" >>"$GITHUB_OUTPUT"
    fi
    ;;
  *)
    echo "usage: changed-areas.sh [--classify | --self-test]" >&2
    exit 2
    ;;
esac
