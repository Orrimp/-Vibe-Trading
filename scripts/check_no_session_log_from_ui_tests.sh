#!/usr/bin/env bash
# scripts/check_no_session_log_from_ui_tests.sh
#
# bug-log `#259` — no ui test writes a session log.
#
# Until `#259`, `Cockpit::boot` armed the operator session log for every caller, and the
# three lib tests that call `boot(Some(<tempdir path>))` appended a file to the operator's
# REAL `~/.local/state/trading/sessions` and pruned it to 30 (ADR-0096 D8). On the dev box,
# on 2026-11-28, the directory held 30 files of 132 bytes each, the size of three 44-byte
# `session_started` records, and the one read held exactly that. The fix makes a test's boot
# arm none (ADR-0096 § D6 as amended). What it cannot rule out by construction is a test that
# reaches `session_log::session_dir(None)` some other way, an in-process `boot(None)` above
# all. This check measures that residual: CI points `XDG_STATE_HOME` at
# `$RUNNER_TEMP/xdg-state` before the ui test steps (`session_dir(None)` is
# `$XDG_STATE_HOME/trading/sessions`), and this script, run after them, fails on ANY entry
# under it. Only `ui::session_log` reads `XDG_STATE_HOME` in this repository, and that
# directory exists only for this redirect, so any entry is the subject.
#
# CI-only, and why: its subject is a suite run's output, which only CI has on every push (house
# rule `#190`, wiring: wired where the invariant can still be saved; the pre-commit hook runs no
# suite). A dev box runs it by hand against a scratch `XDG_STATE_HOME`.
#
# Usage:
#   check_no_session_log_from_ui_tests.sh <xdg-state-dir> <ui-test-log> [<fallback-state-base>...]
#   check_no_session_log_from_ui_tests.sh --self-test
#
#   <xdg-state-dir>        the directory the suite ran with as XDG_STATE_HOME; this step must
#                          see the same value, or the redirect is UNWIRED (an absent directory
#                          would then prove nothing).
#   <ui-test-log>          the ui test step's output (`ci_run_annotated.sh` tees it to
#                          `$RUNNER_TEMP/ci-annotated-<label>.log`). Without a `test result:`
#                          line in it no ui test ran, so an empty directory proves nothing:
#                          UNMEASURED (bug-log `#187`: the success path must be observable).
#   <fallback-state-base>  optional, any number: a base `session_dir` falls back to when the
#                          redirect does not reach it. ci.yml passes `$HOME/.local/state` (no
#                          `XDG_STATE_HOME`) and `crates/ui/.local/state` (no `HOME` either: the
#                          working-directory fallback as `cargo test` runs it, bug-log `#268`).
#                          Only `<base>/trading` is the subject there, because a base can hold
#                          other tools' state. A dev-box run must NOT pass `$HOME/.local/state`:
#                          there it is the operator's real directory, which no run may stat.
#
# Order: UNWIRED, WRITTEN, WRITTEN-FALLBACK, UNMEASURED; the first that fires decides.
# Exit codes: 0 PASS; 1 any of those (or a self-test failure); 2 usage.
#
# It only reads. It never creates a directory it checks (bug-log `#187`: the refusing path
# writes nothing). Bash 3.2 syntax (macOS's /bin/bash), `set -u`.

set -u

check() {
  local dir="$1"
  local log="$2"
  shift 2
  if [ "${XDG_STATE_HOME:-}" != "$dir" ]; then
    echo "::error title=bug-log #259 UNWIRED::XDG_STATE_HOME is '${XDG_STATE_HOME:-<unset>}', not '$dir': the redirect did not reach this step, so it did not reach the ui test steps either, and an absent directory would prove nothing"
    return 1
  fi
  if [ -e "$dir" ] && { [ ! -d "$dir" ] || [ -n "$(ls -A "$dir")" ]; }; then
    echo "::error title=bug-log #259 WRITTEN::something wrote under $dir, the redirected XDG_STATE_HOME: a ui test reached the operator's session-log path (an in-process Cockpit::boot(None), or a new caller of session_dir(None)), or a new writer honours XDG_STATE_HOME"
    find "$dir" -print
    return 1
  fi
  local base
  for base in "$@"; do
    if [ -e "$base/trading" ]; then
      echo "::error title=bug-log #259 WRITTEN-FALLBACK::a ui test wrote under session_dir's fallback $base/trading, so the XDG_STATE_HOME redirect did not reach it (the redirect step moved after a ui test step, session_dir stopped reading XDG_STATE_HOME, or the test process saw no HOME)"
      find "$base/trading" -print
      return 1
    fi
  done
  local n=0
  if [ -f "$log" ]; then
    n="$(grep -ac 'test result: ' "$log")"
  fi
  if [ "$n" -eq 0 ]; then
    echo "::error title=bug-log #259 UNMEASURED::the ui test log '$log' is missing or holds no 'test result:' line: no ui test ran, so an empty $dir proves nothing"
    return 1
  fi
  echo "PASS (bug-log #259): nothing under $dir after $n ui test result line(s) in $log; fallbacks checked: ${*:-none}"
  return 0
}

# shellcheck disable=SC2030,SC2031  # each probe sets XDG_STATE_HOME in its own subshell, on purpose
self_test() {
  local tmp
  tmp="$(mktemp -d)" || { echo "SELF-TEST CANNOT RUN: mktemp -d failed" >&2; exit 2; }
  # shellcheck disable=SC2064  # expand now: the trap must remove THIS directory
  trap "rm -rf '$tmp'" EXIT
  mkdir -p "$tmp/clean" "$tmp/written/trading/sessions" "$tmp/stray/stray" \
    "$tmp/fb1/trading/sessions" "$tmp/fb2/trading/sessions" "$tmp/fallback-clean"
  : > "$tmp/written/trading/sessions/session-1.jsonl"
  : > "$tmp/stray/stray/x"
  : > "$tmp/fb1/trading/sessions/session-1.jsonl"
  : > "$tmp/fb2/trading/sessions/session-1.jsonl"
  printf 'running 1 test\ntest t ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored\n' > "$tmp/good.log"
  printf 'error: could not compile ui\n' > "$tmp/bad.log"

  local n=0 failed=0 out got
  # verdict <name> <want-exit> <want-token> <got-exit> <output>
  verdict() {
    if [ "$4" = "$2" ] && printf '%s\n' "$5" | grep -qF -- "$3"; then
      n=$((n + 1))
      echo "  ok   $1: exit $4, says $3"
    else
      failed=$((failed + 1))
      echo "  FAIL $1: exit $4 (want $2), want the output to say $3:"
      printf '%s\n' "$5" | sed 's/^/         /'
    fi
  }

  out="$(unset XDG_STATE_HOME; check "$tmp/clean" "$tmp/good.log" 2>&1)"; got=$?
  verdict "1 unwired (XDG_STATE_HOME unset)" 1 "UNWIRED" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/other"; check "$tmp/clean" "$tmp/good.log" 2>&1)"; got=$?
  verdict "2 mismatched (XDG_STATE_HOME names another dir)" 1 "UNWIRED" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/written"; check "$tmp/written" "$tmp/good.log" 2>&1)"; got=$?
  verdict "3 written (trading/sessions/session-1.jsonl)" 1 "WRITTEN::" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/stray"; check "$tmp/stray" "$tmp/good.log" 2>&1)"; got=$?
  verdict "4 written, a non-trading entry (stray/x)" 1 "WRITTEN::" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/clean"; check "$tmp/clean" "$tmp/good.log" "$tmp/fb1" "$tmp/fallback-clean" 2>&1)"; got=$?
  verdict "5 first fallback written" 1 "WRITTEN-FALLBACK" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/clean"; check "$tmp/clean" "$tmp/good.log" "$tmp/fallback-clean" "$tmp/fb2" 2>&1)"; got=$?
  verdict "6 second fallback written, first clean" 1 "WRITTEN-FALLBACK" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/clean"; check "$tmp/clean" "$tmp/missing.log" 2>&1)"; got=$?
  verdict "7 clean dir, log missing" 1 "UNMEASURED" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/clean"; check "$tmp/clean" "$tmp/bad.log" 2>&1)"; got=$?
  verdict "8 clean dir, log without a test result" 1 "UNMEASURED" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/clean"; check "$tmp/clean" "$tmp/good.log" 2>&1)"; got=$?
  verdict "9 clean dir, good log" 0 "PASS" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/absent"; check "$tmp/absent" "$tmp/good.log" 2>&1)"; got=$?
  verdict "10 never-created dir, good log" 0 "PASS" "$got" "$out"
  out="$(export XDG_STATE_HOME="$tmp/clean"; check "$tmp/clean" "$tmp/good.log" "$tmp/fallback-clean" "$tmp/fallback-clean2" 2>&1)"; got=$?
  verdict "11 clean dir, clean fallbacks, good log" 0 "PASS" "$got" "$out"

  # 12-15: the refusing and the passing paths wrote nothing (`#187`).
  if [ -z "$(ls -A "$tmp/clean")" ]; then
    n=$((n + 1)); echo "  ok   12 wrote nothing: clean is still empty"
  else
    failed=$((failed + 1)); echo "  FAIL 12 wrote nothing: clean holds $(ls -A "$tmp/clean")"
  fi
  local p k=13
  for p in "absent" "other" "fallback-clean/trading"; do
    if [ -e "$tmp/$p" ]; then
      failed=$((failed + 1))
      echo "  FAIL $k wrote nothing: $p exists after the probes"
    else
      n=$((n + 1))
      echo "  ok   $k wrote nothing: $p does not exist"
    fi
    k=$((k + 1))
  done

  echo "check_no_session_log_from_ui_tests self-test: $n/15 probes"
  if [ "$n" -eq 15 ] && [ "$failed" -eq 0 ]; then
    echo "SELF-TEST PASS"
    return 0
  fi
  echo "SELF-TEST FAIL ($failed failed)"
  return 1
}

usage() {
  echo "usage: $0 <xdg-state-dir> <ui-test-log> [<fallback-state-base>...] | --self-test" >&2
  exit 2
}

case "${1:-}" in
  --self-test)
    [ $# -eq 1 ] || usage
    self_test
    exit $?
    ;;
  "" | -*)
    usage
    ;;
  *)
    [ $# -ge 2 ] || usage
    check "$@"
    exit $?
    ;;
esac
