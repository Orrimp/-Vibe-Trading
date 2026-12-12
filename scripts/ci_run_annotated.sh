#!/usr/bin/env bash
# Run a test command and turn its failures into GitHub Actions ANNOTATIONS.
#
# WHY THIS EXISTS
#
# Downloading a run's logs requires repo ADMIN (`gh run view --log-failed` ->
# HTTP 403 for anyone else, confirmed against api.github.com directly). A
# non-admin therefore sees a red run as nothing more than the word "failure"
# beside a step name. Diagnosing the 2026-08-22 breakage cost a full clean-clone
# reproduction of the entire workspace to recover a fact that one line of the log
# already held: which test failed.
#
# `::error::` lines become run ANNOTATIONS, which live in the run's METADATA
# rather than its log, and are readable without admin:
#
#   gh run view <id>                                     # ANNOTATIONS section
#   gh api repos/<o>/<r>/check-runs/<id>/annotations --hostname github.com
#
# FIVE TRAPS THIS SCRIPT EXISTS TO AVOID. The first four were paid for on CI
# runs; the fifth was measured on the dev box (bug-log #256):
#
#  1. `shell: bash` in a workflow runs `bash --noprofile --norc -eo pipefail`.
#     `-e` is ALREADY ON, so a failing pipeline aborts the script instantly and
#     every diagnostic line after it is unreachable. The first version of this
#     logic emitted ZERO annotations for exactly that reason. Hence `set +e`
#     around the command, and `${PIPESTATUS[0]}` to recover the real status
#     through the `tee`.
#  2. A BUILD or LINK failure produces no `test ... FAILED` line at all, so
#     matching only on test names would annotate nothing on the very failures
#     that are hardest to diagnose remotely. `error:` / `error[E....]` lines are
#     matched too, through `plain` (trap 5): in CI cargo colours them.
#
#  3. GitHub keeps at most ~10 annotations PER STEP. The first version emitted
#     every failing test NAME first, which exhausted that budget before a single
#     `panicked at` line — the lines that actually carry file:line AND the
#     assertion text. On the run for bf6ee74 the windows workspace step had ~10
#     failures and surfaced ZERO panics. Ordering is therefore load-bearing:
#     SUMMARY first (so the true count always survives), then panics WITH their
#     message line, then names, then an explicit elision notice. Never let the
#     cheap lines crowd out the informative ones.
#  4. On the WINDOWS runner grep decided the log was BINARY and printed
#     "Binary file D:\a\_temp/ci-annotated-workspace.log matches" INSTEAD of the
#     matching lines — so the one leg with 17 failures annotated none of their
#     names. `-a` forces text. Observed on run for 7c126db.
#  5. ci.yml sets `CARGO_TERM_COLOR: always` for the whole job, and cargo passes
#     the colour on to rustc, so `tee` writes a build error to the log as
#     `ESC[1mESC[91merror[E0425]ESC[0mESC[1m: cannot find value ...` and
#     `^error(\[|:)` matched NOTHING: a compile failure was annotated with its
#     summary line only (bug-log #256, measured with cargo 1.94.1). libtest
#     picks its own colour from the pipe, so its lines came through plain, but
#     nothing here relied on that being so. Every matcher now reads `plain`, the
#     log without CSI escapes (`ESC[...m`, `ESC[K`) and without the `ESC(B` that
#     terminfo's sgr0 writes, which is how libtest resets a colour. The tee'd
#     log keeps its colour: other steps read it. The matching runs under
#     LC_ALL=C, set after the command has run: under a UTF-8 locale macOS's
#     sed stops at the first invalid byte, its awk exits on it, and its sort
#     exits on it or silently rewrites it (measured), so one stray byte would
#     have blinded every matcher after it. Stripping also made cargo's own lines
#     about a failing TEST target visible; they are kept out of the build-error
#     list (matcher 3), which also ranks rustc's diagnostics ahead of cargo's
#     `could not compile` summaries, so that many failing targets cannot fill
#     the budget with summaries alone. `--self-test` feeds every matcher
#     coloured and plain lines on both legs.
#
# Usage:  scripts/ci_run_annotated.sh <label> <command...>
#         scripts/ci_run_annotated.sh --self-test
set -uo pipefail

# Trap 5. A literal ESC byte: BSD sed has no `\x1b`.
esc=$(printf '\033')

# plain <file>: <file> without colour. A CSI sequence with a letter as its final
# byte covers SGR (`ESC[1m`, `ESC[38;5;12m`) and erase-line (`ESC[K`); `ESC(B`
# is the charset half of terminfo's sgr0 (`\E(B\E[m` for xterm-256color).
plain() {
  sed -e "s/${esc}\[[0-9;?]*[A-Za-z]//g" -e "s/${esc}[()][0-9A-Za-z]//g" "$1"
}

# --self-test (bug-log #256): runs THIS script the way CI does, on fixture logs,
# and compares every annotation it prints with a declared list. Each matcher
# gets the same lines coloured and plain, with non-matching coloured lines
# beside the matching ones; build lines arrive on stderr, as cargo writes them.
# One fixture puts a byte no UTF-8 locale accepts and a NUL ahead of all four
# kinds, under a UTF-8 LANG; one command passes. Every probe also requires the
# tee'd log to equal the command's output and the command to have run under
# the caller's LC_ALL. The children's annotations go to files, never to the
# runner: a passing self-test adds one `::notice::` (its count, the bad-byte
# probe's armed state and the tools), because the log is 403 here and a green
# step alone does not say what ran. Bash 3.2 syntax.
# shellcheck disable=SC2016  # the fixture templates hold literal backticks
self_test() {
  local tmp self name armed tools
  self="${BASH_SOURCE[0]}"
  tmp="$(mktemp -d)" || { echo "SELF-TEST CANNOT RUN: mktemp -d failed" >&2; return 2; }
  # shellcheck disable=SC2064  # expand now: the trap must remove THIS directory
  trap "rm -rf '$tmp'" EXIT
  mkdir "$tmp/rt"
  # The command: writes its fixture and exits with the declared status. Build
  # fixtures go to stderr, where cargo and rustc write them, the rest to stdout,
  # where libtest writes. It records the LC_ALL it ran under.
  printf '%s\n' 'printf "%s\n" "${LC_ALL-unset}" > "$1.lc_all"' \
    'case "$1" in */build-*) cat "$1" >&2 ;; *) cat "$1" ;; esac' 'exit "$2"' > "$tmp/emit.sh"
  local -i n=0 failed=0
  local -i total=11

  # render colour|plain <template>: @B@ bold, @R@ @G@ @Y@ @U@ cargo's bright
  # red/green/yellow/blue, @0@ reset, @K@ erase-line; @r@ @g@ @y@ libtest's
  # setaf 1/2/3 and @T@ its sgr0. `plain` drops every marker. Bash pattern
  # substitution, not sed: the fixture does not go through the subject.
  render() {
    local t="$2" k
    if [ "$1" = colour ]; then
      t="${t//@B@/${esc}[1m}";  t="${t//@R@/${esc}[91m}"; t="${t//@G@/${esc}[92m}"
      t="${t//@Y@/${esc}[93m}"; t="${t//@U@/${esc}[94m}"; t="${t//@0@/${esc}[0m}"
      t="${t//@K@/${esc}[K}";   t="${t//@r@/${esc}[31m}"; t="${t//@g@/${esc}[32m}"
      t="${t//@y@/${esc}[33m}"; t="${t//@T@/${esc}(B${esc}[m}"
    else
      for k in B R G Y U 0 K r g y T; do t="${t//@${k}@/}"; done
    fi
    printf '%s\n' "$t"
  }
  fixture() { # fixture <name> <mode> <template>...
    local f="$tmp/$1.log" mode="$2" line
    shift 2
    : > "$f"
    for line in "$@"; do render "$mode" "$line" >> "$f"; done
  }
  pass() { n=$((n + 1)); echo "  ok   $1"; }
  fail() {
    failed=$((failed + 1))
    echo "  FAIL $1"
    # GitHub keeps about 10 annotations per step: at most 9 per-probe ones, so
    # the summary `::error::` below always survives.
    if [ "$failed" -le 9 ]; then
      echo "::error title=ci_run_annotated.sh self-test (bug-log #256)::$1"
    fi
  }
  # first_diff <want> <got>: the first declared line missing and the first
  # printed line not declared, made visible (`cat -v`) and `%`-escaped.
  first_diff() {
    { diff "$1" "$2" || true; } | cat -v | awk '
      /^</ && a == "" { a = substr($0, 3) }
      /^>/ && b == "" { b = substr($0, 3) }
      END { print "missing: " (a == "" ? "none" : a) "; unexpected: " (b == "" ? "none" : b) }' | sed 's/%/%25/g'
  }
  # probe <name> <want-exit> <locale|-> <want-annotation>...
  # A locale reaches the child through LANG alone, LC_ALL and LC_CTYPE unset: on
  # a runner that sets only LANG the script's `export LC_ALL=C` is what reaches
  # sed, awk and sort, and an LC_ALL inherited from here would hide its loss.
  probe() {
    local p="$1" want_exit="$2" loc="$3" got want_lc
    shift 3
    if [ "$#" -gt 0 ]; then printf '%s\n' "$@" > "$tmp/$p.want"; else : > "$tmp/$p.want"; fi
    if [ "$loc" = - ]; then
      want_lc="${LC_ALL-unset}"
      RUNNER_TEMP="$tmp/rt" "$BASH" "$self" "$p" "$BASH" "$tmp/emit.sh" "$tmp/$p.log" "$want_exit" > "$tmp/$p.out" 2>&1
    else
      want_lc='unset'
      ( unset LC_ALL LC_CTYPE; LANG="$loc" RUNNER_TEMP="$tmp/rt" "$BASH" "$self" "$p" "$BASH" "$tmp/emit.sh" "$tmp/$p.log" "$want_exit" > "$tmp/$p.out" 2>&1 )
    fi
    got=$?
    # Other steps read the tee'd log, so it is the command's output byte for
    # byte; and the command ran under the caller's LC_ALL, not the matchers' C.
    cmp -s "$tmp/$p.log" "$tmp/rt/ci-annotated-$p.log" || got="$got/tee-log-differs"
    [ "$(cat "$tmp/$p.log.lc_all" 2>/dev/null)" = "$want_lc" ] || got="$got/command-LC_ALL-not-$want_lc"
    { grep -a '^::' "$tmp/$p.out" || true; } > "$tmp/$p.got"
    if [ "$got" = "$want_exit" ] && [ "$(cat "$tmp/$p.got")" = "$(cat "$tmp/$p.want")" ]; then
      pass "$p: exit $got, $# annotation(s) as declared"
    else
      # The annotation is all a non-admin reads, so it carries the counts and
      # the first declared line missing and the first printed line not declared.
      fail "$p: exit $got (want $want_exit); $(grep -c '' < "$tmp/$p.got") annotation(s), want $#; $(first_diff "$tmp/$p.want" "$tmp/$p.got")"
      sed 's/^/         want: /' "$tmp/$p.want"
      cat -v "$tmp/$p.got" | sed 's/^/         got:  /'
    fi
  }

  local sum='failing test(s); exit status 101. Most informative lines first; see the step log for the rest.'
  local build=(
    '@B@@G@   Compiling@0@ probe256 v0.1.0 (/tmp/probe256)'
    '@B@@Y@warning@0@@B@: unused variable: `y`@0@'
    '@B@@R@error[E0425]@0@@B@: cannot find value `x` in this scope@0@'
    ' @B@@U@--> @0@src/lib.rs:1:30'
    '@B@@R@error@0@@B@: linking with `cc` failed: exit status: 1@0@'
    '  @B@@R@error@0@: indented, so not a line of its own'
    '@K@@B@@R@error@0@: could not compile `probe256` (lib) due to 1 previous error'
  )
  local tests=(
    'running 4 tests'
    'test t::amber ... @r@FAILED@T@'
    'test t::green ... @g@ok@T@'
    'test t::skip ... @y@ignored@T@'
    'test t::red ... FAILED'
    'test result: @r@FAILED@T@. 1 passed; 2 failed; 1 ignored; 0 measured; 0 filtered out'
    '@B@@R@error@0@@B@:@0@ test failed, to rerun pass `-p probe256 --lib`'
    '@B@@R@error@0@@B@:@0@ doctest failed, to rerun pass `-p probe256 --doc`'
    '@B@@R@error@0@@B@:@0@ 2 targets failed:'
    '    `-p probe256 --lib`'
    '    `-p probe256 --doc`'
    '@B@@R@error@0@@B@:@0@ bench failed, to rerun pass `-p probe256 --bench b`'
    '@B@@R@error@0@@B@:@0@ 1 target failed:'
    '    `-p probe256 --bench b`'
  )
  local panic=(
    '---- t::red stdout ----'
    "@B@thread 't::red' panicked at src/lib.rs:5:16:@0@"
    '@B@assertion `left == right` failed: probe 256@0@'
    '  left: 1'
    '@U@note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace@0@'
  )
  # build-many: nine test targets fail to compile, eight on one shared error and
  # one on its own, each with cargo's `could not compile` line, as cargo prints
  # them. build-full: six of those targets, exactly the budget.
  local many=() full=() t e1 e2 e3
  for t in 1 2 3 4 5 6 7 8 9; do
    if [ "$t" = 9 ]; then
      e1='@B@@R@error[E0425]@0@@B@: cannot find value `x` in this scope@0@'
      e2=" @B@@U@--> @0@tests/t$t.rs:2:9"
    else
      e1='@B@@R@error[E0599]@0@@B@: no method named `frob` found for struct `Ledger` in the current scope@0@'
      e2=" @B@@U@--> @0@tests/t$t.rs:3:7"
    fi
    e3="@B@@R@error@0@: could not compile \`probe256\` (test \"t$t\") due to 1 previous error"
    many+=("$e1" "$e2" "$e3")
    case "$t" in 6|7|8) ;; *) full+=("$e1" "$e2" "$e3") ;; esac
  done
  fixture build-colour colour "${build[@]}"
  fixture build-plain  plain  "${build[@]}"
  fixture build-many   colour "${many[@]}"
  fixture build-full   colour "${full[@]}"
  fixture tests-colour colour "${tests[@]}"
  fixture tests-plain  plain  "${tests[@]}"
  fixture panic-colour colour "${panic[@]}"
  fixture panic-plain  plain  "${panic[@]}"
  printf 'bad byte \377 and a NUL \000 here: no UTF-8 locale takes the first; grep without -a calls the log binary on the second\n' > "$tmp/bad-byte.log"
  render colour '@B@@R@error@0@: could not compile `probe256` (test "t") due to 1 previous error' >> "$tmp/bad-byte.log"
  printf '%s\n' "thread 't::red' panicked at src/lib.rs:5:16:" 'boom' 'test t::red ... FAILED' >> "$tmp/bad-byte.log"
  cat "$tmp/build-colour.log" "$tmp/tests-colour.log" "$tmp/panic-colour.log" > "$tmp/passes.log"

  # 1. The coloured fixtures are coloured and the plain ones are not, else a
  #    colour/plain pair would measure one path twice and pass; and the bad-byte
  #    fixture holds its 0xFF and its NUL (bug-log #187).
  local nesc=0 nbad
  for name in build-colour build-many build-full tests-colour panic-colour bad-byte passes; do
    grep -aq "$esc" "$tmp/$name.log" && nesc=$((nesc + 1))
  done
  for name in build-plain tests-plain panic-plain; do
    grep -aq "$esc" "$tmp/$name.log" || nesc=$((nesc + 1))
  done
  nbad=$(LC_ALL=C tr -dc '\377\000' < "$tmp/bad-byte.log" | wc -c)
  if [ "$nesc" -eq 10 ] && [ "$nbad" -eq 2 ]; then
    pass "fixtures: 7 coloured logs hold ESC, 3 plain logs hold none, bad-byte holds 0xFF and NUL"
  else
    fail "fixtures: $nesc of 10 colour checks hold; bad-byte holds $nbad of its 2 bytes (0xFF, NUL)"
  fi

  # 2-3. Build errors, coloured and plain: the same three annotations, rustc's
  #      and the linker's first, in byte order under LC_ALL=C, then cargo's
  #      `could not compile`. Not annotated: `Compiling`, `warning:`, the `-->`
  #      line and an indented `error:`.
  local b1='error: could not compile `probe256` (lib) due to 1 previous error'
  local b2='error: linking with `cc` failed: exit status: 1'
  local b3='error[E0425]: cannot find value `x` in this scope'
  for name in build-colour build-plain; do
    probe "$name" 101 - \
      "::error title=$name: summary::0 $sum" \
      "::error title=$name: build error::$b2" \
      "::error title=$name: build error::$b3" \
      "::error title=$name: build error::$b1"
  done
  # 4. More failing targets than the budget (bug-log #256 review R1): rustc's
  #    two distinct diagnostics first (the shared one once), then as many
  #    `could not compile` lines as fit, then the elision notice, although no
  #    test failed. 5. Exactly the budget: every line, and no elision notice.
  local cc='error: could not compile `probe256` (test "t'
  local e0425='error[E0425]: cannot find value `x` in this scope'
  local e0599='error[E0599]: no method named `frob` found for struct `Ledger` in the current scope'
  probe build-many 101 - \
    "::error title=build-many: summary::0 $sum" \
    "::error title=build-many: build error::$e0425" \
    "::error title=build-many: build error::$e0599" \
    "::error title=build-many: build error::${cc}1\") due to 1 previous error" \
    "::error title=build-many: build error::${cc}2\") due to 1 previous error" \
    "::error title=build-many: build error::${cc}3\") due to 1 previous error" \
    "::error title=build-many: build error::${cc}4\") due to 1 previous error" \
    "::error title=build-many: build error::${cc}5\") due to 1 previous error" \
    "::error title=build-many: build error::${cc}6\") due to 1 previous error" \
    "::error title=build-many: elided::$elided_msg (0 failing test(s) in total)."
  probe build-full 101 - \
    "::error title=build-full: summary::0 $sum" \
    "::error title=build-full: build error::$e0425" \
    "::error title=build-full: build error::$e0599" \
    "::error title=build-full: build error::${cc}1\") due to 1 previous error" \
    "::error title=build-full: build error::${cc}2\") due to 1 previous error" \
    "::error title=build-full: build error::${cc}3\") due to 1 previous error" \
    "::error title=build-full: build error::${cc}4\") due to 1 previous error" \
    "::error title=build-full: build error::${cc}5\") due to 1 previous error" \
    "::error title=build-full: build error::${cc}9\") due to 1 previous error"
  # 6-7. Test results, libtest's coloured form and plain: two FAILED lines
  #      counted and named; `ok`, `ignored` and the result line are not, and
  #      neither are cargo's `error: test failed|doctest failed|bench failed,
  #      to rerun pass ...`, `error: 2 targets failed:` and `error: 1 target
  #      failed:` (not build errors).
  for name in tests-colour tests-plain; do
    probe "$name" 101 - \
      "::error title=$name: summary::2 $sum" \
      "::error title=$name: test failed::test t::amber ... FAILED" \
      "::error title=$name: test failed::test t::red ... FAILED"
  done
  # 8-9. A panic with its message, coloured and plain: one annotation, and
  #      no ESC byte in it.
  for name in panic-colour panic-plain; do
    probe "$name" 101 - \
      "::error title=$name: summary::0 $sum" \
      "::error title=$name: panic::thread 't::red' panicked at src/lib.rs:5:16: assertion \`left == right\` failed: probe 256"
  done
  # 10. A byte no UTF-8 locale accepts and a NUL, ahead of all four kinds, under
  #    LANG=en_US.UTF-8: every kind is still annotated, in the script's order.
  #    Armed where the leg's sed refuses this fixture under that LANG (BSD); GNU's
  #    passes it either way, so there only the NUL half (`grep -a`) is pinned.
  if ( unset LC_ALL LC_CTYPE; LANG=en_US.UTF-8 sed 's/x/y/' "$tmp/bad-byte.log" ) > /dev/null 2>&1; then
    armed="not armed here: this sed passes the fixture under LANG=en_US.UTF-8"
  else
    armed="armed here: this sed refuses the fixture under LANG=en_US.UTF-8, so it pins export LC_ALL=C"
  fi
  tools="bash ${BASH_VERSION}, sed $(command -v sed)"
  if sed --version > /dev/null 2>&1; then tools="$tools (GNU)"; else tools="$tools (not GNU)"; fi
  echo "  note bad-byte: $armed"
  probe bad-byte 101 en_US.UTF-8 \
    "::error title=bad-byte: summary::1 $sum" \
    "::error title=bad-byte: panic::thread 't::red' panicked at src/lib.rs:5:16: boom" \
    "::error title=bad-byte: build error::error: could not compile \`probe256\` (test \"t\") due to 1 previous error" \
    "::error title=bad-byte: test failed::test t::red ... FAILED"
  # 11. The same coloured lines from a command that PASSES: no annotation.
  probe passes 0 -

  echo "ci_run_annotated.sh self-test: $n/$total probes"
  if [ "$n" -eq "$total" ] && [ "$failed" -eq 0 ]; then
    echo "::notice title=ci_run_annotated.sh self-test (bug-log #256)::SELF-TEST PASS ($n/$total probes); bad-byte probe $armed; $tools"
    echo "SELF-TEST PASS"
    return 0
  fi
  echo "::error title=ci_run_annotated.sh self-test (bug-log #256)::$n of $total probes passed, $failed failed"
  echo "SELF-TEST FAIL ($n of $total passed, $failed failed)"
  return 1
}

# The elision notice's text (matcher 5), declared once for the self-test too.
elided_msg='annotation budget reached: this list is truncated, see the step log for the rest'

if [ "${1:-}" = "--self-test" ]; then
  if [ "$#" -ne 1 ]; then
    echo "usage: ci_run_annotated.sh --self-test" >&2
    exit 2
  fi
  self_test
  exit $?
fi

label="${1:?usage: ci_run_annotated.sh <label> <command...>}"
shift
log="${RUNNER_TEMP:-/tmp}/ci-annotated-${label// /-}.log"

set +e
"$@" 2>&1 | tee "$log"
status=${PIPESTATUS[0]}
set -e

if [ "$status" -eq 0 ]; then
  exit 0
fi

# Trap 5: every matcher reads `plain`, under LC_ALL=C. Exported only now, so the
# command above ran in the runner's own locale.
export LC_ALL=C

n_failed=$(plain "$log" | grep -acE '^test .* \.\.\. FAILED$' || true)

# ── Annotation budget: ~10 per step. Spend it most-informative-first. ─────────
# 1. The summary, ALWAYS, so a truncated list never reads as the whole story.
echo "::error title=${label}: summary::${n_failed} failing test(s); exit status ${status}. Most informative lines first; see the step log for the rest."

emitted=1
BUDGET=9
elided=0

# 2. Panics WITH the assertion text that follows them. awk's `getline` pairs
#    "panicked at <file:line>:" with the message on the next line, which is where
#    the actual expected-vs-actual lives.
while IFS= read -r pair; do
  if [ "$emitted" -ge "$BUDGET" ]; then elided=1; break; fi
  echo "::error title=${label}: panic::${pair}"
  emitted=$((emitted + 1))
done < <(plain "$log" | awk '/panicked at /{ line=$0; if ((getline msg) > 0) { gsub(/^[ \t]+/, "", msg); line = line " " msg } print line }' | sort -u)

# 3. Build/link errors — a compile failure produces NO `test ... FAILED` line at
#    all, so without this the hardest failures to diagnose remotely annotate
#    nothing. Not cargo's own lines about a failing TEST target (`error: test
#    failed, to rerun pass ...`, `error: N targets failed:`): they are not build
#    errors, and until bug-log #256 the colour hid them, so the order above was
#    measured without them. Ranked: rustc's and the linker's lines first, then
#    cargo's `error: could not compile ...` (one per failing target), so that
#    with many failing targets the budget is not spent on those summaries
#    alone (bug-log #256 review R1). Under LC_ALL=C `error:` sorts before
#    `error[`, so byte order alone put every summary first.
while IFS= read -r line; do
  if [ "$emitted" -ge "$BUDGET" ]; then elided=1; break; fi
  echo "::error title=${label}: build error::${line}"
  emitted=$((emitted + 1))
done < <({ plain "$log" | grep -aE '^error(\[|:)' | grep -avE '^error: ((test|bench|doctest) failed, to rerun pass |[0-9]+ targets? failed:$)' || true; } | sort -u | awk '/^error: could not compile /{ cc[n++] = $0; next } { print } END { for (i = 0; i < n; i++) print cc[i] }')

# 4. Bare names, only with budget left over.
while IFS= read -r line; do
  if [ "$emitted" -ge "$BUDGET" ]; then elided=1; break; fi
  echo "::error title=${label}: test failed::${line}"
  emitted=$((emitted + 1))
done < <({ plain "$log" | grep -aE '^test .* \.\.\. FAILED$' || true; } | sort -u)

# 5. Say so when the cap cut a line, rather than letting the list look
#    complete: a compile failure too, which has no failing test to count
#    (bug-log #256 review R1), and never when the budget was exactly spent.
if [ "$elided" -eq 1 ]; then
  echo "::error title=${label}: elided::${elided_msg} (${n_failed} failing test(s) in total)."
fi

exit "$status"
