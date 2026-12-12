#!/usr/bin/env python3
"""ci_ceilings_check.py — bug-log #258, ADR-0102 D8: every job in the CI workflow has a
`timeout-minutes`, and so does every step whose `run:` invokes cargo, each below its job's.

GitHub's default is 360 minutes per job, and a missing key is valid YAML that both
actionlint and GitHub accept, so deleting a ceiling fails nothing else: this does.

It reads the workflow as text, in the one shape this repository writes it: jobs at two
spaces under `jobs:`, job keys at four, steps as `      - <key>:` at six with their keys at
eight, and deeper than eight only the body of a `run: |` or the lines of a key that opens a
block or a mapping (`with:`, `env:`). It is not a YAML parser, so it fails closed: a line
under `jobs:` it cannot place is a violation, never a skip. The lines under a job key other
than `steps:` (`strategy:`, `env:`) are not read. `--self-test` pins the shapes it reads and
the ones it refuses.

A step runs cargo when a non-comment line of its `run:` has a cargo word in command
position: at the start of the line or after whitespace, `;`, `&`, `|`, `(`, a backtick, `/`,
`\\` or `"`, the word `cargo`, `cargo.exe`, `$CARGO` or `${CARGO}`, an optional closing `"`,
then whitespace, a backslash or the end of the line. So `cargo --locked clippy`,
`cargo +1.94.1 test`, `cargo \\` continued on the next line, `~/.cargo/bin/cargo test` and
`"$CARGO" test` all count, directly or through a wrapper such as ci_run_annotated.sh.

Rules (one token each, at the start of its line):
  UNPARSED            a line under `jobs:` this reading cannot place, named by number: a
                      job or a step key at an unexpected indentation, a `run:` header other
                      than `|`, a line deeper than its step's keys under a key that opens
                      nothing. The lines deeper than a refused one are its own, not named.
  NO-JOB-CEILING      a job has no `timeout-minutes`.
  NO-STEP-CEILING     a step that runs cargo has none.
  BAD-VALUE           a ceiling is not a whole number of minutes in 1..360.
  STEP-NOT-BELOW-JOB  a step's ceiling is not below its job's.
  UNMEASURED          no job, or no cargo step, was found: a pass would have measured
                      nothing (bug-log #187).
  BELOW-FLOOR         fewer cargo steps than FLOOR were found: a reading that stopped
                      seeing a step, or a step removed without lowering FLOOR with it.

Exit 0 prints `ci_ceilings_check: PASS` with the job ceiling and every cargo step's; exit 1
prints one line per violation. The values are recorded, with their derivations, in
ADR-0102 D8 and beside each key; this checks presence and order, not the numbers.

Usage:
    python3 scripts/ci_ceilings_check.py [path]     # default .github/workflows/ci.yml
    python3 scripts/ci_ceilings_check.py --self-test
"""

from __future__ import annotations

import re
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
CI_YML = REPO / ".github" / "workflows" / "ci.yml"
CARGO = re.compile(r"""(?:^|[\s;&|(`/\\"])(?:cargo(?:\.exe)?|\$CARGO|\$\{CARGO\})"?(?=[\s\\]|$)""")
KEY = re.compile(r"^([A-Za-z_][\w-]*):(?:\s+(.*))?$")
GITHUB_MAX = 360
# The cargo steps ci.yml holds (ADR-0102 D8, 16 on adoption). Fewer found means the reading
# stopped seeing one, or one was removed: lower this in the commit that removes it.
FLOOR = 16
STEP_DASH, STEP_KEY = 6, 8
RUN_BLOCK = "|"  # the one `run:` header ci.yml writes; any other is refused


def _value(raw: str | None) -> str:
    v = (raw or "").strip()
    if v.startswith("#"):
        return ""
    if v[:1] in ("'", '"'):
        end = v.find(v[0], 1)
        return v[1:end] if end > 0 else v
    return v.split(" #", 1)[0].strip()


def _step_key(step: dict, text: str) -> tuple[str | None, str | None]:
    """Read one step key into `step`: (why it was refused or None, what it opened)."""
    m = KEY.match(text)
    if not m:
        return "not a step key (`<key>: <value>` at eight spaces)", None
    key, val = m.group(1), _value(m.group(2))
    if key == "name":
        step["name"] = val
    elif key == "timeout-minutes":
        step["ceiling"] = val
    elif key == "run":
        if val in ("", RUN_BLOCK):
            return None, "run"
        if val[:1] in "|>&*!":
            return f"a `run:` header this reading does not take ({val!r}; it takes `|`)", None
        step["run"].append(val)
        return None, None
    return None, ("nested" if not val or val[:1] in "|>" else None)


def parse(text: str) -> tuple[list[dict], list[str]]:
    """Every job under `jobs:` as {name, ceiling, steps: [{name, ceiling, run: [lines]}]},
    and every line under `jobs:` this reading could not place, as `line <n>: <why>: <text>`."""
    jobs: list[dict] = []
    unplaced: list[str] = []
    in_jobs = False
    job = step = job_key = opened = None
    swallow = None  # a refused line's indent: the lines deeper than it are its own
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.rstrip()
        body = line.strip()
        if not body:
            continue
        indent = len(line) - len(line.lstrip())
        if swallow is not None:
            if indent > swallow:
                continue
            swallow = None
        if body.startswith("#") and not (opened == "run" and indent > STEP_KEY):
            continue  # a YAML comment; in a `run: |` body it is the shell's, which check() drops
        if indent == 0:
            in_jobs = line == "jobs:"
            job = step = job_key = opened = None
            continue
        if not in_jobs:
            continue
        why = None
        if indent == 2:
            m = KEY.match(body)
            job = step = job_key = opened = None
            if m and not _value(m.group(2)):
                job = {"name": m.group(1), "ceiling": None, "steps": []}
                jobs.append(job)
                continue
            why = "not a job (`<id>:` alone at two spaces)"
        elif job is None:
            why = "under `jobs:` but in no job at two spaces"
        elif indent == 4:
            m = KEY.match(body)
            step = opened = None
            job_key = m.group(1) if m else None
            if m and m.group(1) == "timeout-minutes":
                job["ceiling"] = _value(m.group(2))
            if m and (job_key != "steps" or not _value(m.group(2))):
                continue
            why = "`steps:` with a value on its line" if m else "not a job key (`<key>:` at four spaces)"
        elif indent < 4:
            why = "between a job and its keys"
        elif job_key != "steps":
            continue
        elif indent > STEP_KEY:
            if opened == "run":
                step["run"].append(body)
                continue
            if opened == "nested":
                continue
            why = "deeper than a step's keys, under a key that opens no block or mapping"
        elif indent == STEP_DASH:
            step = opened = None
            if body.startswith("- ") and body[2:3].strip():
                step = {"name": None, "ceiling": None, "run": []}
                job["steps"].append(step)
                why, opened = _step_key(step, body[2:])
            else:
                why = "not a step (`- <key>:` at six spaces, its key at eight)"
        elif indent == STEP_KEY and step is not None:
            why, opened = _step_key(step, body)
        else:
            why = "not a step at six spaces or a step key at eight"
        if why:
            unplaced.append(f"line {n}: {why}: {body[:72]}")
            swallow, opened = indent, None
    return jobs, unplaced


def _minutes(v: str | None) -> int | None:
    return int(v) if v is not None and re.fullmatch(r"[0-9]+", v) and 1 <= int(v) <= GITHUB_MAX else None


def check(text: str, floor: int = FLOOR) -> tuple[int, list[str]]:
    out: list[str] = []
    jobs, unplaced = parse(text)
    bad: list[str] = [f"UNPARSED {u}" for u in unplaced]
    n_cargo = 0
    for job in jobs:
        jn = job["name"]
        jc = _minutes(job["ceiling"])
        if job["ceiling"] is None:
            bad.append(f"NO-JOB-CEILING job {jn}: no timeout-minutes, so GitHub's default of {GITHUB_MAX} applies")
        elif jc is None:
            bad.append(f"BAD-VALUE job {jn}: timeout-minutes {job['ceiling']!r} is not a whole number in 1..{GITHUB_MAX}")
        rows = []
        for i, st in enumerate(job["steps"], 1):
            name = st["name"] or f"step {i}"
            code = [l for l in st["run"] if l and not l.startswith("#")]
            if not any(CARGO.search(l) for l in code):
                continue
            n_cargo += 1
            sc = _minutes(st["ceiling"])
            if st["ceiling"] is None:
                bad.append(f"NO-STEP-CEILING job {jn}, step {name!r}: runs cargo and has no timeout-minutes")
            elif sc is None:
                bad.append(f"BAD-VALUE job {jn}, step {name!r}: timeout-minutes {st['ceiling']!r} is not a whole number in 1..{GITHUB_MAX}")
            elif jc is not None and sc >= jc:
                bad.append(f"STEP-NOT-BELOW-JOB job {jn}, step {name!r}: {sc} is not below the job's {jc}")
            rows.append(f"  {sc if sc is not None else '-':>4}  {name}")
        out.append(f"  job {jn}: {jc if jc is not None else '-'} min; {len(rows)} cargo step(s):")
        out.extend(rows)
    if not jobs or n_cargo == 0:
        bad.append(f"UNMEASURED {len(jobs)} job(s) and {n_cargo} cargo step(s) found: nothing was checked (bug-log #187)")
    elif n_cargo < floor:
        bad.append(f"BELOW-FLOOR {n_cargo} cargo step(s) found, floor {floor}: the reading stopped seeing a step, or one was removed without lowering FLOOR")
    if bad:
        return 1, bad
    return 0, [f"ci_ceilings_check: PASS — {len(jobs)} job(s), {n_cargo} cargo step(s) [floor {floor}], each with a ceiling below its job's (bug-log #258)"] + out


OK = """\
name: CI
on: [push]
env:
  X: 1
jobs:
  build:
    runs-on: ${{ matrix.os }}
    timeout-minutes: 210
    strategy:
      matrix:
        include:
          - os: macos-latest
    steps:
      - name: Checkout
        uses: actions/checkout@v4
      # a YAML comment that says cargo test is not a step
      - name: One line
        timeout-minutes: 105  # a trailing comment
        run: cargo test --workspace
      - name: "Wrapped, block (bug-log #1)"
        if: always()
        # a comment between keys
        shell: bash
        timeout-minutes: 60
        run: |
          rc=0
          # cargo build in a shell comment does not count
          scripts/ci_run_annotated.sh "x" cargo test -p ui || rc=1
          exit "$rc"
      - name: Python only
        run: |
          python3 scripts/x.py --cargo-free
      - name: Mentions cargo only in a comment
        run: |
          # cargo test -p ui
          echo hi
"""
OK_FLOOR = 2  # OK's cargo steps: a fixture that loses one is red even where its own token is not
KEY1 = "        timeout-minutes: 105  # a trailing comment\n"
RUN1 = "        run: cargo test --workspace\n"
TAIL = "      - name: Python only\n"


def _drop(text: str, needle: str) -> str:
    assert text.count(needle) == 1, needle
    return text.replace(needle, "")


def _sub(text: str, old: str, new: str) -> str:
    assert text.count(old) == 1, old
    return text.replace(old, new)


def _line(text: str, needle: str) -> int:
    hits = [n for n, l in enumerate(text.splitlines(), 1) if needle in l]
    assert len(hits) == 1, needle
    return hits[0]


def _floor(n: int) -> str:
    return "jobs:\n  build:\n    timeout-minutes: 240\n    steps:\n" + "".join(
        f"      - name: s{i}\n        timeout-minutes: 60\n        run: cargo test -p c{i}\n" for i in range(1, n + 1)
    )


PASS2 = f"ci_ceilings_check: PASS — 1 job(s), 2 cargo step(s) [floor {OK_FLOOR}]"
NO1 = "NO-STEP-CEILING job build, step 'One line'"
SHORT1 = f"BELOW-FLOOR 1 cargo step(s) found, floor {OK_FLOOR}"

# Step 'One line' run as each shape: counted (green with its ceiling, red without).
SHAPES = [
    ("cargo --locked", "        run: cargo --locked clippy --workspace -- -D warnings\n"),
    ("cargo +toolchain", "        run: cargo +1.94.1 clippy --workspace\n"),
    ("cargo \\ continued", "        run: |\n          cargo \\\n            test --workspace\n"),
    ("cargo.exe", "        run: cargo.exe test --workspace\n"),
    ("$CARGO", "        run: $CARGO test --workspace\n"),
    ("${CARGO}", "        run: ${CARGO} test --workspace\n"),
    ('"$CARGO"', '        run: |\n          "$CARGO" test --workspace\n'),
    ("a path to cargo", "        run: ~/.cargo/bin/cargo test --workspace\n"),
]
# `run:` headers other than `|`: refused, with or without a ceiling.
HEADERS = ["|2", "|+", "|-", ">", ">-"]


def _header(h: str, ceiling: bool) -> str:
    t = _sub(OK, RUN1, f"        run: {h}\n            cargo test --workspace\n")
    return t if ceiling else _drop(t, KEY1)


TEN = _sub(_drop(OK, KEY1), "      - name: One line\n" + RUN1, "      -   name: One line\n          run: cargo test --workspace\n")
PLAIN = _sub(_drop(OK, KEY1), RUN1, "        run: echo build &&\n          cargo test --workspace\n")
FOUR_STEPS = "jobs:\n  build:\n    timeout-minutes: 210\n    steps:\n    - name: One line\n      timeout-minutes: 105\n      run: cargo test --workspace\n"
FOUR_JOBS = "jobs:\n    build:\n      timeout-minutes: 210\n      steps:\n        - name: One line\n          timeout-minutes: 105\n          run: cargo test --workspace\n"
DASH_RUN = _sub(OK, TAIL, "      - run: cargo doc --no-deps\n        timeout-minutes: 30\n" + TAIL)
USES = "      - uses: actions/cache@v4\n        timeout-minutes: 105\n"

FIXTURES: list[tuple[str, str, int, int, tuple[str, ...]]] = [
    ("ok", OK, OK_FLOOR, 0, (PASS2,)),
    ("job key deleted", _drop(OK, "    timeout-minutes: 210\n"), OK_FLOOR, 1, ("NO-JOB-CEILING job build",)),
    ("one-line step key deleted", _drop(OK, KEY1), OK_FLOOR, 1, (NO1,)),
    ("block step key deleted", _drop(OK, "        timeout-minutes: 60\n"), OK_FLOOR, 1, ("NO-STEP-CEILING job build, step 'Wrapped, block (bug-log #1)'",)),
    ("step not below job", OK.replace("timeout-minutes: 105", "timeout-minutes: 210"), OK_FLOOR, 1, ("STEP-NOT-BELOW-JOB job build, step 'One line'",)),
    ("expression value", OK.replace("timeout-minutes: 60", "timeout-minutes: ${{ 60 }}"), OK_FLOOR, 1, ("BAD-VALUE job build, step 'Wrapped, block (bug-log #1)'",)),
    ("zero job value", OK.replace("timeout-minutes: 210", "timeout-minutes: 0"), OK_FLOOR, 1, ("BAD-VALUE job build",)),
    ("over GitHub's max", OK.replace("timeout-minutes: 210", "timeout-minutes: 361"), OK_FLOOR, 1, ("BAD-VALUE job build",)),
    ("no cargo step", OK.replace("cargo test --workspace", "echo").replace('"x" cargo test -p ui', '"x" true'), OK_FLOOR, 1, ("UNMEASURED 1 job(s) and 0 cargo step(s)",)),
    ("no jobs", "name: CI\non: [push]\n", OK_FLOOR, 1, ("UNMEASURED 0 job(s)",)),
]
for label, run in SHAPES:
    FIXTURES.append((f"{label}, with its ceiling", _sub(OK, RUN1, run), OK_FLOOR, 0, (PASS2,)))
    FIXTURES.append((f"{label}, ceiling deleted", _drop(_sub(OK, RUN1, run), KEY1), OK_FLOOR, 1, (NO1,)))
for h in HEADERS:
    t = _header(h, False)
    FIXTURES.append((f"run: {h}, ceiling deleted", t, OK_FLOOR, 1, (f"UNPARSED line {_line(t, 'run: ' + h)}:", SHORT1)))
FIXTURES += [
    ("run: |2, with its ceiling", _header("|2", True), OK_FLOOR, 1, (f"UNPARSED line {_line(_header('|2', True), 'run: |2')}:", SHORT1)),
    ("step keys at ten spaces", TEN, OK_FLOOR, 1, (f"UNPARSED line {_line(TEN, '-   name: One line')}:", SHORT1)),
    ("run continued as a plain scalar", PLAIN, OK_FLOOR, 1, (f"UNPARSED line {_line(PLAIN, '  cargo test --workspace')}:", SHORT1)),
    ("steps at four spaces", FOUR_STEPS, OK_FLOOR, 1, ("UNPARSED line 5:", "UNMEASURED 1 job(s) and 0 cargo step(s)")),
    ("jobs at four spaces", FOUR_JOBS, OK_FLOOR, 1, ("UNPARSED line 2:", "UNMEASURED 0 job(s)")),
    ("a `- run:` step, with its ceiling", DASH_RUN, OK_FLOOR, 0, (f"ci_ceilings_check: PASS — 1 job(s), 3 cargo step(s) [floor {OK_FLOOR}]",)),
    ("a `- run:` step, ceiling deleted", _drop(DASH_RUN, "        timeout-minutes: 30\n"), OK_FLOOR, 1, ("NO-STEP-CEILING job build, step 'step 4'",)),
    ("a `- run: |` step, no ceiling", _sub(OK, TAIL, "      - run: |\n          cargo doc --no-deps\n" + TAIL), OK_FLOOR, 1, ("NO-STEP-CEILING job build, step 'step 4'",)),
    ("a `- uses:` step after a cargo step", _sub(OK, RUN1, RUN1 + USES), OK_FLOOR, 0, (PASS2,)),
    ("a `- uses:` step after a cargo step with none", _sub(_drop(OK, KEY1), RUN1, RUN1 + USES), OK_FLOOR, 1, (NO1,)),
    ("timeout-minutes under with:", _sub(OK, KEY1, "        with:\n          timeout-minutes: 105\n"), OK_FLOOR, 1, (NO1,)),
    ("one cargo step under the floor", _floor(FLOOR - 1), FLOOR, 1, (f"BELOW-FLOOR {FLOOR - 1} cargo step(s) found, floor {FLOOR}",)),
    ("exactly the floor", _floor(FLOOR), FLOOR, 0, (f"ci_ceilings_check: PASS — 1 job(s), {FLOOR} cargo step(s) [floor {FLOOR}]",)),
]


def self_test() -> int:
    failed = 0
    with tempfile.TemporaryDirectory() as d:
        for label, text, floor, want_rc, tokens in FIXTURES:
            p = Path(d) / "ci.yml"
            p.write_text(text, encoding="utf-8")
            rc, lines = check(p.read_text(encoding="utf-8"), floor)
            got = "\n".join(lines)
            if want_rc == 0:
                ok = rc == 0 and lines[0].startswith(tokens[0])
            else:
                ok = rc == 1 and len(lines) == len(tokens) and all(l.startswith(t) for l, t in zip(lines, tokens))
            if not ok:
                failed += 1
                print(f"ci_ceilings_check --self-test FAIL [{label}]: rc {rc} (want {want_rc}), want lines starting {list(tokens)!r}, got:\n{got}")
    if failed:
        print(f"ci_ceilings_check --self-test: {failed} of {len(FIXTURES)} fixtures FAILED")
        return 1
    print(f"ci_ceilings_check --self-test: PASS ({len(FIXTURES)} fixtures)")
    return 0


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        return self_test()
    path = Path(argv[1]) if len(argv) > 1 else CI_YML
    if not path.is_file():
        print(f"UNMEASURED {path} is not a file (bug-log #187)")
        return 1
    rc, lines = check(path.read_text(encoding="utf-8"))
    print("\n".join(lines))
    return rc


if __name__ == "__main__":
    sys.exit(main(sys.argv))
