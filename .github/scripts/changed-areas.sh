#!/usr/bin/env bash
# Works out which of the CI jobs a change needs, so that the ones it cannot
# affect do not run. The repository is private, so every job is paid for by
# the minute, and the Windows ones at a higher rate (docs/decisions.md,
# decision 14).
#
#   changed-areas.sh                 decide for the event this run is for, and
#                                    write `engine=`, `app=` and `wasm=` to
#                                    $GITHUB_OUTPUT
#   changed-areas.sh --classify      read paths on standard input, one a line,
#                                    and print the three answers
#   changed-areas.sh --self-test     check the rules below against examples
#   changed-areas.sh --wasm-packages print the crates the browser build
#                                    builds, as cargo's `-p` arguments
#   changed-areas.sh --wasm-built    read cargo's JSON messages from that
#                                    build on standard input, and fail if it
#                                    compiled a workspace crate the wasm rule
#                                    does not name
#
# The rules, which are the whole of what there is to maintain here:
#
# - The engine jobs check the Rust workspace's default members. They run when
#   a crate, the test data, a file a crate's tests read, or anything shared
#   changes.
# - The app jobs check the Tauri shell and its front end. They run when the
#   app, a crate the app is built from, or anything shared changes.
# - The wasm job builds the engine crates for wasm32-unknown-unknown, so that
#   the engine stays able to run in a browser (docs/web-spike.md, decision
#   36). It runs when an engine crate or anything shared changes; the test
#   data, the command line, the fixture generator and the fonts finder are
#   not part of that build.
# - Shared: the workspace's manifests and build settings, and this workflow.
#
# When in doubt, everything runs: an event this script does not know, a
# comparison it cannot make, and a manual run all get every job.
set -euo pipefail

# Patterns are shell patterns matched against the whole path; `*` matches
# any run of characters, slashes included.
SHARED=('Cargo.toml' 'Cargo.lock' 'rust-toolchain.toml' 'rustfmt.toml' 'clippy.toml' '.cargo/*' '.gitattributes' '.github/*')
# docs/do-not-laser.md is here because a test in ember-core reads it. A test
# that reads a file outside these paths must add the file to this line.
ENGINE=('crates/*' 'testdata/*' 'docs/do-not-laser.md')
# The engine crates, which the wasm job builds: --wasm-packages makes its
# command from this line, and --wasm-built fails the job if the build
# compiled a workspace crate that is not on it. Nothing outside these
# folders is compiled into them (a test's include_str! is not built there).
WASM=('crates/ember-core/*' 'crates/ember-export/*' 'crates/ember-geom/*' 'crates/ember-import/*' 'crates/ember-job/*' 'crates/ember-photo/*' 'crates/ember-sim/*' 'crates/ember-text/*' 'crates/ember-trace/*')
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

# Reads paths on standard input and prints `engine=true|false`,
# `app=true|false` and `wasm=true|false`.
classify() {
  local engine=false app=false wasm=false path
  while IFS= read -r path || [ -n "$path" ]; do
    [ -z "$path" ] && continue
    if matches "$path" "${SHARED[@]}"; then
      engine=true
      app=true
      wasm=true
    fi
    if matches "$path" "${ENGINE[@]}"; then
      engine=true
    fi
    if matches "$path" "${APP[@]}"; then
      app=true
    fi
    if matches "$path" "${WASM[@]}"; then
      wasm=true
    fi
  done
  echo "engine=$engine"
  echo "app=$app"
  echo "wasm=$wasm"
}

everything() {
  echo "engine=true"
  echo "app=true"
  echo "wasm=true"
}

# The crate named by each pattern on the wasm line: 'crates/ember-core/*'
# is ember-core.
wasm_crates() {
  local pattern
  for pattern in "${WASM[@]}"; do
    pattern="${pattern#crates/}"
    echo "${pattern%/\*}"
  done
}

wasm_packages() {
  local crate arguments=()
  while IFS= read -r crate; do
    arguments+=(-p "$crate")
  done < <(wasm_crates)
  echo "${arguments[*]}"
}

# Reads cargo's `--message-format=json` output and fails if any crate of
# this workspace it compiled (a manifest under crates/) is not on the wasm
# line: one the engine crates came to depend on, whose own changes would
# then not run the job.
wasm_built() {
  local built named missing=0 crate
  named="$(wasm_crates)"
  # A manifest path is ".../crates/<name>/Cargo.toml", with forward or (on
  # Windows, escaped) backward slashes.
  built="$(grep '"reason":"compiler-artifact"' |
    grep -o '"manifest_path":"[^"]*[/\\]crates[/\\]\+[^/\\"]*[/\\]\+Cargo\.toml"' |
    sed 's/.*crates[/\\]\+\([^/\\"]*\)[/\\]\+Cargo\.toml"$/\1/' |
    sort -u || true)"
  if [ -z "$built" ]; then
    echo "::error::the build compiled none of the workspace's crates; is this cargo's JSON output?" >&2
    return 1
  fi
  while IFS= read -r crate; do
    if ! grep -qx "$crate" <<<"$named"; then
      echo "::error::the browser build compiled $crate, which the wasm rule in changed-areas.sh does not name; add 'crates/$crate/*' to it" >&2
      missing=1
    fi
  done <<<"$built"
  echo "workspace crates built for the browser: $(echo "$built" | tr '\n' ' ')"
  return "$missing"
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
  # Documents alone need no job.
  expect "engine=false app=false wasm=false" "PLAN.md" "CLAUDE.md" "README.md" "docs/decisions.md" "docs/xtool-facts.md"
  expect "engine=false app=false wasm=false" "docs/brief.md"
  expect "engine=false app=false wasm=false" ""
  # The command line, the fixture generator and golden files are the
  # engine's alone, and not part of the browser build.
  expect "engine=true app=false wasm=false" "crates/emberline-cli/src/commands/photo.rs" "PLAN.md"
  expect "engine=true app=false wasm=false" "testdata/golden/ember-job/wood/photo/report.json"
  expect "engine=true app=false wasm=false" "crates/ember-fixtures/src/catalog.rs"
  expect "engine=true app=false wasm=false" "crates/emberline-fonts/src/lib.rs"
  # Every crate the app is built from, since Phase 2 wired it to the engine;
  # they are the engine crates the browser build builds.
  expect "engine=true app=true wasm=true" "crates/ember-photo/src/lib.rs"
  expect "engine=true app=true wasm=true" "crates/ember-trace/README.md"
  expect "engine=true app=true wasm=true" "crates/ember-export/src/svg.rs"
  expect "engine=true app=true wasm=true" "crates/ember-job/src/check.rs"
  expect "engine=true app=true wasm=true" "crates/ember-import/Cargo.toml"
  expect "engine=true app=true wasm=true" "crates/ember-text/fonts/README.md"
  expect "engine=true app=true wasm=true" "crates/ember-geom/src/lib.rs"
  expect "engine=true app=true wasm=true" "crates/ember-sim/src/lib.rs"
  # The fixtures, which the app's tests read too.
  expect "engine=true app=true wasm=false" "testdata/fixtures/shapes/badge.png"
  # The one document a crate's tests read; a test is not built for the
  # browser.
  expect "engine=true app=false wasm=false" "docs/do-not-laser.md"
  # The app workstream.
  expect "engine=false app=true wasm=false" "app/src/App.tsx" "app/package-lock.json" "docs/app-commands.md"
  expect "engine=false app=true wasm=false" "app/src-tauri/src/lib.rs"
  expect "engine=false app=true wasm=false" "docs/app-commands.md"
  # The crate everything is built from.
  expect "engine=true app=true wasm=true" "crates/ember-core/src/units.rs"
  # Anything shared.
  expect "engine=true app=true wasm=true" "Cargo.lock"
  expect "engine=true app=true wasm=true" "Cargo.toml"
  expect "engine=true app=true wasm=true" "rust-toolchain.toml"
  expect "engine=true app=true wasm=true" "clippy.toml"
  expect "engine=true app=true wasm=true" ".cargo/config.toml"
  expect "engine=true app=true wasm=true" ".github/workflows/ci.yml"
  expect "engine=true app=true wasm=true" ".github/scripts/changed-areas.sh"
  expect "engine=true app=true wasm=true" ".gitattributes"
  # A mixture is the union.
  expect "engine=true app=true wasm=true" "app/src/App.tsx" "crates/ember-sim/src/lib.rs" "PLAN.md"
  # The web spike is a workspace of its own, and runs nothing.
  expect "engine=false app=false wasm=false" "spikes/web/engine/src/lib.rs" "spikes/web/Cargo.toml" "docs/web-spike.md"
  # Names that only look like the ones above.
  expect "engine=false app=false wasm=false" "docs/Cargo.toml.md" "notes/crates.txt" "application/readme.md"
  expect "engine=false app=false wasm=false" "docs/app/notes.md" "docs/crates/notes.md"
  expect "engine=true app=false wasm=false" "crates/ember-core-extra/src/lib.rs"
  # Every crate the wasm line names is one of the workspace's.
  local crate
  while IFS= read -r crate; do
    if [ ! -f "crates/$crate/Cargo.toml" ]; then
      echo "FAIL: the wasm line names $crate, which has no crates/$crate/Cargo.toml" >&2
      failures=$((failures + 1))
    fi
  done < <(wasm_crates)
  # The check of what the browser build compiled: a crate on the line
  # passes, one that is not fails, with either kind of slash.
  local ok='{"reason":"compiler-artifact","manifest_path":"/w/crates/ember-core/Cargo.toml"}'
  local windows='{"reason":"compiler-artifact","manifest_path":"D:\\w\\crates\\ember-job\\Cargo.toml"}'
  local stray='{"reason":"compiler-artifact","manifest_path":"/w/crates/ember-fixtures/Cargo.toml"}'
  local registry='{"reason":"compiler-artifact","manifest_path":"/r/registry/src/png-0.18.1/Cargo.toml"}'
  if ! printf '%s\n' "$ok" "$windows" "$registry" | wasm_built >/dev/null 2>&1; then
    echo "FAIL: --wasm-built refused a build of crates on the wasm line" >&2
    failures=$((failures + 1))
  fi
  if printf '%s\n' "$ok" "$stray" | wasm_built >/dev/null 2>&1; then
    echo "FAIL: --wasm-built let a crate not on the wasm line pass" >&2
    failures=$((failures + 1))
  fi
  if printf '%s\n' "$registry" | wasm_built >/dev/null 2>&1; then
    echo "FAIL: --wasm-built passed a build that compiled none of the workspace's crates" >&2
    failures=$((failures + 1))
  fi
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
  --wasm-packages) wasm_packages ;;
  --wasm-built) wasm_built ;;
  "")
    answer="$(decide)"
    echo "$answer"
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
      echo "$answer" >>"$GITHUB_OUTPUT"
    fi
    ;;
  *)
    echo "usage: changed-areas.sh [--classify | --self-test | --wasm-packages | --wasm-built]" >&2
    exit 2
    ;;
esac
