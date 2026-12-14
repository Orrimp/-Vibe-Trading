#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# ///
"""adr_registry_check.py — ADR registry atomicity lint (AD-18).

Invariants:
  (a) every numbered ADR has a Registry row in README.md;
  (b) an ADR changed => README.md changed in the SAME commit;
  (c) every ADR's status: is in the enum;
  (d) every Registry row has its ADR file.

  --pre-commit (the default; .githooks/pre-commit): (a) (c) (d) off the working
               tree, (b) off the STAGED index (the commit being made).  The staged
               read keeps git's environment on purpose: under `git commit -a` the
               hook is handed GIT_INDEX_FILE.
  --ci         (.github/workflows/ci.yml): (a) (c) (d) off the working tree (in CI,
               HEAD), and the PER-COMMIT rules off each commit's own content, for every
               non-merge commit in ENFORCED_FROM..HEAD: (b); and, at every such commit
               that touches the decisions directory, (a) and (d) read in THAT commit's
               tree and README.  So an ADR lands with its row, a row lands with its
               ADR, and neither leaves without the other.  A CI checkout's index
               equals HEAD, so a staged read sees nothing there and (b) could not fail
               (bug-log #335); the staged mode refuses to run under
               GITHUB_ACTIONS=true for that reason.  Merge commits are counted, not
               checked (their parents' commits are in the range).  A commit on main
               that breaks a per-commit rule is waived only in WAIVED_COMMITS.

Both modes classify a change set through ONE filter (_classify), read from
`--name-status -z` through ONE parser (_z_pairs), which refuses an odd token count
rather than drop a path.  Q-ADR-WHEN, ratified
(a) pre-commit with this mode deferred to "an opt-in --ci flag", is in
`git show 79721ced^:spec/adr-registry-atomic-lint/feature.md`; the decisions README
§ Changelog records its implementation (bug-log #335).

Exit codes:
  0  Clean.  One PASS line on stdout naming the mode and what was read (bug-log #335;
     until then a pass printed nothing, R2.3, and read the same as a step that never
     ran the check, #187).
  1  One or more drift(s) detected.  Markdown table on stderr.
  2  Cannot measure: README unreadable, not a repository or git failing, git output
     it did not ask for (an odd `-z` token count), a shallow clone, the mark missing
     or not an ancestor of HEAD, waivers without refs/remotes/origin/main, the
     staged mode under GITHUB_ACTIONS.

Usage:
  python3 scripts/adr_registry_check.py               # default --pre-commit
  python3 scripts/adr_registry_check.py --pre-commit  # explicit
  python3 scripts/adr_registry_check.py --ci          # CI: ENFORCED_FROM..HEAD
  python3 scripts/adr_registry_check.py --self-test   # in-process self-test
"""
from __future__ import annotations

import argparse
import contextlib
import inspect
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parent.parent
# BMAD migration Phase 4 (2026-07-25): the ADR corpus `git mv`d from
# spec/architecture/adr/ to this path, atomically with this repoint
# (AD-18 one-atomic-commit rule: "the lint defines the home").
ADR_DIR = REPO_ROOT / "_bmad-output" / "planning-artifacts" / "architecture" / "decisions"
README_PATH = ADR_DIR / "README.md"
# Repo-relative form, used in invariant (d) drift rows where there is no real
# file to report a path for (the whole point of (d) is that it is missing).
ADR_DIR_NAME = "_bmad-output/planning-artifacts/architecture/decisions"
README_NAME = f"{ADR_DIR_NAME}/README.md"
# [0-9], not \d: \d also matches non-ASCII digits, which the on-disk glob
# `[0-9][0-9][0-9][0-9]-*.md` does not (bug-log #335 review, N3).
_ADR_PATH_RE = re.compile(re.escape(ADR_DIR_NAME) + r"/([0-9]{4})-[^/]*\.md$")

# --ci reads every commit AFTER this one: the commit that wired this lint into
# .githooks/pre-commit and ci.yml (bug-log #190).  Measured 2026-12-14 (bug-log #335), over
# both ADR homes: 41 earlier commits change a numbered ADR without the README; none of the
# 155 after it does, and the 3 ADRs added after it carry their rows.  The range does not come from the push event, because a run that GitHub
# supersedes while pending (ci.yml `concurrency`) never checks its push's commits.
ENFORCED_FROM = "cb41720c936a073b13c9833096115842735a7210"

# Commits after ENFORCED_FROM that break a per-commit rule ((b), or (a) or (d) in the
# commit's own tree) and are waived on the record, because main is not amended: full
# SHA -> a reason naming its bug-log entry (#NNN), which must exist as a `### `#NNN``
# heading in BUG_LOG_NAME at HEAD.  Waive only a commit already on origin/main: an
# unpushed commit is fixed by rewriting it, and the pre-push re-sign would change its
# SHA anyway.  An entry that names no bug-log id, names one with no entry, is not on
# origin/main, or is not such a commit (stale) fails the run.
WAIVED_COMMITS: dict[str, str] = {}
ORIGIN_MAIN = "refs/remotes/origin/main"
BUG_LOG_NAME = "docs/dev-notes/bug-log.md"
_WAIVER_ID_RE = re.compile(r"#([0-9]+)")
_BUG_LOG_HEADING_RE = re.compile(r"^### `#([0-9]+)` ", re.MULTILINE)

# Canonical status enum per architect.md § ADR registry + README.md § Format.
# Module-level named constant so v0.2.0 can extend with 'withdrawn' in one place.
STATUS_ENUM: frozenset[str] = frozenset({"accepted", "proposed", "superseded", "deprecated"})

# Regex to extract ADR number from a README ## Registry table data row.
# Matches lines like "| 0001  | ..." — first cell must be exactly 4 digits.
_REGISTRY_ROW_RE = re.compile(r"^\|\s*(\d{4})\s*\|")

# Regex for frontmatter block (matches hash_report.py's canonical form).
_FRONTMATTER_RE = re.compile(r"^---\n.*?\n---\n", re.DOTALL)

# Regex to extract status from frontmatter body.
_STATUS_RE = re.compile(r"^status:\s*(\S+)", re.MULTILINE)

# Marker for ## Registry section header.
_REGISTRY_HEADING_RE = re.compile(r"^##\s+Registry\b", re.MULTILINE)

# Next top-level heading after ## Registry (to bound the scan).
_NEXT_HEADING_RE = re.compile(r"^##\s+\S", re.MULTILINE)


# ---------------------------------------------------------------------------
# One change-set filter, shared by both modes (bug-log #335).
# ---------------------------------------------------------------------------

def _classify(pairs: list[tuple[str, str]]) -> tuple[list[str], list[str], bool]:
    """(numbered ADR paths changed ACMRT, numbered ADR paths ADDED, README.md changed).

    ONE filter for the staged index and for every commit --ci reads, so the two
    modes cannot disagree about what a change set holds.  Paths come from `-z`
    output, so a non-ASCII name is not quoted out of the match.  No rename
    detection: a renamed ADR is an A on its new path.  A type change (T: an ADR
    swapped for a symlink, or back) is a change (bug-log #335 review, N2).  README
    counts in any status.
    """
    changed: list[str] = []
    added: list[str] = []
    readme = False
    for status, path in pairs:
        if path == README_NAME:
            readme = True
        elif status[:1] in "ACMRT" and _ADR_PATH_RE.match(path):
            changed.append(path)
            if status[:1] == "A":
                added.append(path)
    return changed, added, readme


def _z_pairs(out: str) -> list[tuple[str, str]]:
    """`--name-status -z` output as (status, path) pairs, for both modes.

    Without rename detection every entry is two tokens.  An odd count means an entry
    of another shape (a rename or copy is three), and pairing it off would drop or
    shift a path, so a judged change set would be the wrong one: RuntimeError, an exit
    2 in both modes (bug-log #335 review, S2).
    """
    tokens = out.split("\0")
    if tokens and tokens[-1] == "":
        tokens.pop()
    if len(tokens) % 2:
        raise RuntimeError(
            f"`--name-status -z` gave an odd token count ({len(tokens)}), so an entry is not "
            "(status, path), such as a rename; no change set is judged from it"
        )
    return list(zip(tokens[0::2], tokens[1::2]))


def _staged_changes(repo_root: Path = REPO_ROOT) -> list[tuple[str, str]]:
    """The staged index's (status, path) pairs under the decisions directory.

    Ambient environment ON PURPOSE: under `git commit -a` the hook's GIT_INDEX_FILE
    names the index being committed (pinned by the self-test's c17).
    Raises RuntimeError if git is unavailable or the root is not a repository.
    """
    try:
        result = subprocess.run(
            ["git", "diff", "--cached", "--no-color", "--no-renames", "--name-status", "-z",
             "--", ADR_DIR_NAME],
            cwd=repo_root, capture_output=True, text=True, encoding="utf-8",
            errors="surrogateescape", check=False,
        )
    except FileNotFoundError as exc:
        raise RuntimeError("git not found on PATH") from exc
    if result.returncode not in (0, 1):
        raise RuntimeError(
            f"git diff --cached failed (rc={result.returncode}): {result.stderr.strip()}"
        )
    return _z_pairs(result.stdout)


# ---------------------------------------------------------------------------
# README ## Registry parser (D-ADR-3).
# ---------------------------------------------------------------------------

def _parse_registered_ids(readme_text: str) -> set[str]:
    """Extract the set of registered 4-digit ADR IDs from the ## Registry table.

    Scans lines in the ## Registry section only (SHOULD requirement per D-ADR-3 §4).
    The 4-digit-first-cell regex naturally rejects the header / separator / prose rows.
    """
    # Find the ## Registry heading.
    m = _REGISTRY_HEADING_RE.search(readme_text)
    if m is None:
        return set()

    section_start = m.end()

    # Find the next ## heading after ## Registry to bound the scan.
    m_next = _NEXT_HEADING_RE.search(readme_text, section_start)
    section_text = readme_text[section_start: m_next.start() if m_next else len(readme_text)]

    ids: set[str] = set()
    for line in section_text.splitlines():
        row_m = _REGISTRY_ROW_RE.match(line)
        if row_m:
            ids.add(row_m.group(1))
    return ids


# ---------------------------------------------------------------------------
# ADR file discovery + frontmatter parse (D-ADR-4).
# ---------------------------------------------------------------------------

def _discover_adr_files(adr_dir: Path = ADR_DIR) -> list[Path]:
    """Glob _bmad-output/planning-artifacts/architecture/decisions/[0-9][0-9][0-9][0-9]-*.md.

    The pattern structurally excludes README.md and TEMPLATE.md (R1.3).
    """
    files = sorted(adr_dir.glob("[0-9][0-9][0-9][0-9]-*.md"))
    # Belt-and-suspenders guard (SHOULD per D-ADR-4).
    return [f for f in files if f.name not in {"README.md", "TEMPLATE.md"}]


def _adr_number(path: Path) -> str:
    """Extract the zero-padded 4-digit ADR number from the filename."""
    m = re.match(r"^(\d{4})-", path.name)
    if m is None:
        raise ValueError(f"Unexpected ADR filename shape: {path.name}")
    return m.group(1)


def _parse_status(text: str) -> str | None:
    """Extract the status: value from an ADR frontmatter block.

    Returns None if no frontmatter or no status: line is found.
    (Absence is reported as invariant-(c) drift, not a crash.)
    """
    fm_m = _FRONTMATTER_RE.match(text)
    if fm_m is None:
        return None
    fm_body = fm_m.group(0)
    st_m = _STATUS_RE.search(fm_body)
    return st_m.group(1) if st_m else None


# ---------------------------------------------------------------------------
# Drift representation + emit (D-ADR-5).
# ---------------------------------------------------------------------------

class DriftRow:
    """One row in the markdown drift table."""

    def __init__(
        self,
        invariant: str,   # "(a) registry-row-missing" etc.
        file: str,        # repo-relative path
        observed: str,
        expected: str,
    ) -> None:
        self.invariant = invariant
        self.file = file
        self.observed = observed
        self.expected = expected

    def sort_key(self) -> tuple[str, str]:
        # Sort by invariant letter (a, b, c) then by file path.
        letter = self.invariant[1] if len(self.invariant) > 1 else self.invariant
        return (letter, self.file)


def _emit_drift_table(rows: list[DriftRow]) -> None:
    """Write the markdown drift table to stderr (D-ADR-5 / Q-HYG-EMIT)."""
    rows_sorted = sorted(rows, key=lambda r: r.sort_key())
    print(f"adr-registry-check: {len(rows_sorted)} drift(s) detected", file=sys.stderr)
    print("| invariant | file | observed | expected |", file=sys.stderr)
    print("|-----------|------|----------|----------|", file=sys.stderr)
    for r in rows_sorted:
        print(f"| {r.invariant} | {r.file} | {r.observed} | {r.expected} |", file=sys.stderr)


# ---------------------------------------------------------------------------
# Core invariant checks.
# ---------------------------------------------------------------------------

def _check_invariants(
    *,
    adr_files: list[Path],
    registered_ids: set[str],
    staged_adr_paths: list[str] | None,   # None = (b) not read here (--ci reads it per commit)
    readme_is_staged: bool,
    repo_root: Path = REPO_ROOT,
) -> list[DriftRow]:
    """Run invariants (a), (b), (c), (d).  Returns a list of drift rows (empty = clean).

    Thin delegation to `_check_invariants_raw`.

    This function used to carry its own full copy of every invariant, with
    `_check_invariants_raw` holding a second near-identical copy for the
    self-test.  That meant `--self-test` exercised the COPY and never the
    function `_run_pre_commit` actually calls: an invariant added or changed
    here alone would have stayed green.  That is precisely the defect shape
    bug-log #77 names (a gate that does not guard the code it claims to), so
    the two were collapsed into one implementation on 2026-08-15 when
    invariant (d) landed.  Keep it delegating — do not re-inline the body.
    """
    return _check_invariants_raw(
        adr_files=adr_files,
        registered_ids=registered_ids,
        staged_adr_paths=staged_adr_paths,
        readme_is_staged=readme_is_staged,
        repo_root=repo_root,
    )


# ---------------------------------------------------------------------------
# Main logic.
# ---------------------------------------------------------------------------

def _read_tree(repo_root: Path) -> tuple[list[Path], set[str]] | None:
    """The working tree's ADR files and Registry ids, or None (error printed) if unreadable."""
    readme = repo_root / README_NAME
    if not readme.exists():
        print(f"adr-registry-check: error: {readme} not found", file=sys.stderr)
        return None
    try:
        readme_text = readme.read_text(encoding="utf-8")
    except OSError as exc:
        print(f"adr-registry-check: error: cannot read README: {exc}", file=sys.stderr)
        return None
    return _discover_adr_files(repo_root / ADR_DIR_NAME), _parse_registered_ids(readme_text)


def _run_pre_commit(repo_root: Path = REPO_ROOT) -> int:
    """Run all invariants in pre-commit (staged-diff) mode.  Returns exit code."""
    if os.environ.get("GITHUB_ACTIONS") == "true":
        print(
            "adr-registry-check: error: the staged mode reads the index, and a CI checkout "
            "leaves it equal to HEAD, so (b) cannot fail here (bug-log #335); run --ci",
            file=sys.stderr,
        )
        return 2
    tree = _read_tree(repo_root)
    if tree is None:
        return 2
    adr_files, registered_ids = tree
    try:
        staged_adr_paths, _, readme_is_staged = _classify(_staged_changes(repo_root))
    except RuntimeError as exc:
        print(
            f"adr-registry-check: error: cannot read the staged index; (b) same-commit check "
            f"cannot run: {exc}",
            file=sys.stderr,
        )
        return 2

    drifts = _check_invariants(
        adr_files=adr_files,
        registered_ids=registered_ids,
        staged_adr_paths=staged_adr_paths,
        readme_is_staged=readme_is_staged,
        repo_root=repo_root,
    )
    if drifts:
        _emit_drift_table(drifts)
        return 1
    b = (
        f"{len(staged_adr_paths)} staged ADR path(s), README staged"
        if staged_adr_paths
        else "no numbered ADR staged, so it did not apply"
    )
    print(
        f"adr-registry-check (staged index): PASS — {len(adr_files)} ADR files, "
        f"{len(registered_ids)} Registry rows: (a) (c) (d) hold; (b) {b}"
    )
    return 0


def _clean_env() -> dict[str, str]:
    """os.environ minus every GIT_* variable except GIT_CEILING_DIRECTORIES.

    A hook is handed GIT_INDEX_FILE (absolute under `git commit -a`) and, in a linked
    worktree, GIT_DIR; inherited, they would aim --ci and the self-test's fixture
    commits at the commit being made.  The staged read keeps them on purpose.
    GIT_CEILING_DIRECTORIES can only STOP repository discovery, never redirect it.
    """
    return {
        k: v for k, v in os.environ.items()
        if not k.startswith("GIT_") or k == "GIT_CEILING_DIRECTORIES"
    }


def _git_ci(repo_root: Path, *args: str, stdin: str | None = None) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(
            ["git", "-C", str(repo_root), *args],
            input=stdin, capture_output=True, text=True, encoding="utf-8",
            errors="surrogateescape", env=_clean_env(), check=False,
        )
    except FileNotFoundError as exc:
        raise RuntimeError("git not found on PATH") from exc


def _commit_changes(
    repo_root: Path, mark: str,
) -> tuple[list[tuple[str, list[str], list[str], bool, bool]], int]:
    """Every non-merge commit in mark..HEAD, oldest first, and the merges' count.

    Per commit: (sha, ADR paths changed, ADR paths added, README changed, the decisions
    directory touched), through _z_pairs and _classify.  Plumbing only (rev-list,
    diff-tree), -z, no rename detection, limited to the decisions directory.  A merge
    commit is counted, not checked.
    """
    rl = _git_ci(repo_root, "rev-list", "--reverse", "--no-merges", f"{mark}..HEAD")
    mg = _git_ci(repo_root, "rev-list", "--count", "--merges", f"{mark}..HEAD")
    if rl.returncode != 0 or mg.returncode != 0:
        raise RuntimeError(f"git rev-list failed: {(rl.stderr or mg.stderr).strip()}")
    shas = rl.stdout.split()
    if not shas:
        return [], int(mg.stdout.strip())
    dt = _git_ci(repo_root, "diff-tree", "--stdin", "--root", "-r", "--name-status",
                 "--no-renames", "-z", "--", ADR_DIR_NAME, stdin="\n".join(shas) + "\n")
    if dt.returncode != 0:
        raise RuntimeError(f"git diff-tree failed: {dt.stderr.strip()}")
    blocks: dict[str, list[str]] = {s: [] for s in shas}
    current: str | None = None
    for tok in dt.stdout.split("\0"):
        if tok in blocks:                     # a commit header: diff-tree names only commits with changes here
            current = tok
        elif tok:
            if current is None:
                raise RuntimeError(f"git diff-tree gave {tok!r} before any commit")
            blocks[current].append(tok)
    per = [(s, _z_pairs("".join(t + "\0" for t in blocks[s]))) for s in shas]   # git's own -z shape
    return [(s, *_classify(p), bool(p)) for s, p in per], int(mg.stdout.strip())


def _trees_at(repo_root: Path, shas: list[str]) -> dict[str, tuple[dict[str, list[str]], set[str]]]:
    """Each commit's numbered ADR files (id -> paths) and README Registry ids, read from
    THAT commit's tree, not HEAD's or the disk's: (a) and (d) as the commit left them.

    One `git cat-file --batch` over `<sha>:<decisions dir>` (a tree object) and
    `<sha>:<README>`.  A missing directory or README reads as empty, so its absence is
    drift, not a skip.  A top-level entry that is not a tree or a submodule is a file
    (a symlink too, as the on-disk glob sees it), named through _ADR_PATH_RE.
    """
    req = "".join(f"{s}:{ADR_DIR_NAME}\n{s}:{README_NAME}\n" for s in shas)
    try:
        proc = subprocess.run(
            ["git", "-C", str(repo_root), "cat-file", "--batch"],
            input=req.encode("utf-8", "surrogateescape"),
            capture_output=True, env=_clean_env(), check=False,
        )
    except FileNotFoundError as exc:
        raise RuntimeError("git not found on PATH") from exc
    if proc.returncode != 0:
        raise RuntimeError(f"git cat-file failed: {proc.stderr.decode(errors='replace').strip()}")
    out, pos = proc.stdout, 0

    def take() -> tuple[bytes, bytes, bytes] | None:
        nonlocal pos
        nl = out.index(b"\n", pos)
        header = out[pos:nl].split()
        pos = nl + 1
        if header[-1] == b"missing":
            return None
        size = int(header[2])
        body = out[pos:pos + size]
        pos += size + 1
        return header[0], header[1], body

    trees: dict[str, tuple[dict[str, list[str]], set[str]]] = {}
    for s in shas:
        tree, readme = take(), take()
        files: dict[str, list[str]] = {}
        if tree is not None and tree[1] == b"tree":
            width, body, i = len(tree[0]) // 2, tree[2], 0   # raw object ids: 20 bytes (sha1), 32 (sha256)
            while i < len(body):
                sp = body.index(b" ", i)
                nul = body.index(b"\0", sp)
                mode, name = body[i:sp], body[sp + 1:nul].decode("utf-8", "surrogateescape")
                i = nul + 1 + width
                path = f"{ADR_DIR_NAME}/{name}"
                m = _ADR_PATH_RE.match(path)
                if m and mode not in (b"40000", b"160000"):
                    files.setdefault(m.group(1), []).append(path)
        ids = (_parse_registered_ids(readme[2].decode("utf-8", "replace"))
               if readme is not None and readme[1] == b"blob" else set())
        trees[s] = (files, ids)
    return trees


def _bug_log_ids(repo_root: Path) -> set[str]:
    """The entry ids (`### `#N`` headings) of BUG_LOG_NAME at HEAD; empty if it is absent there."""
    p = _git_ci(repo_root, "cat-file", "-p", f"HEAD:{BUG_LOG_NAME}")
    return {str(int(n)) for n in _BUG_LOG_HEADING_RE.findall(p.stdout)} if p.returncode == 0 else set()


def _run_ci(
    repo_root: Path = REPO_ROOT,
    mark: str = ENFORCED_FROM,
    waivers: dict[str, str] | None = None,
) -> int:
    """(a) (c) (d) on the tree; per commit in mark..HEAD: (b), and (a) and (d) in its own tree."""
    waivers = WAIVED_COMMITS if waivers is None else waivers
    tree = _read_tree(repo_root)
    if tree is None:
        return 2
    adr_files, registered_ids = tree
    err = "adr-registry-check: error: cannot measure:"
    try:
        sh = _git_ci(repo_root, "rev-parse", "--is-shallow-repository")
        if sh.returncode != 0:
            print(f"{err} not a git repository: {sh.stderr.strip()}", file=sys.stderr)
            return 2
        if sh.stdout.strip() == "true":
            print(f"{err} a SHALLOW clone; CI checks out with fetch-depth 0 on macOS, "
                  "locally run `git fetch --unshallow`", file=sys.stderr)
            return 2
        if _git_ci(repo_root, "rev-parse", "--verify", "--quiet", f"{mark}^{{commit}}").returncode != 0:
            print(f"{err} the mark {mark[:12]} (ENFORCED_FROM) is not in this clone", file=sys.stderr)
            return 2
        if _git_ci(repo_root, "merge-base", "--is-ancestor", mark, "HEAD").returncode != 0:
            print(f"{err} the mark {mark[:12]} (ENFORCED_FROM) is not an ancestor of HEAD "
                  "(HEAD predates it, or history was rewritten past it)", file=sys.stderr)
            return 2
        if waivers and _git_ci(repo_root, "rev-parse", "--verify", "--quiet", ORIGIN_MAIN).returncode != 0:
            print(f"{err} WAIVED_COMMITS is not empty and {ORIGIN_MAIN} is absent, so no "
                  "waiver can be shown to be on main", file=sys.stderr)
            return 2
        head = _git_ci(repo_root, "rev-parse", "HEAD").stdout.strip()
        commits, merges = _commit_changes(repo_root, mark)
        snap = [sha for sha, _, _, _, touched_dir in commits if touched_dir]
        trees = _trees_at(repo_root, snap) if snap else {}
        known = _bug_log_ids(repo_root) if waivers else set()
    except RuntimeError as exc:
        print(f"{err} {exc}", file=sys.stderr)
        return 2

    drifts = _check_invariants(
        adr_files=adr_files, registered_ids=registered_ids,
        staged_adr_paths=None, readme_is_staged=False, repo_root=repo_root,
    )
    waive = "main is not amended: waive it in WAIVED_COMMITS with its bug-log id"
    breaking: dict[str, list[DriftRow]] = {}
    touched = paths = new = 0
    for sha, changed, added, readme, _ in commits:
        touched += bool(changed)
        paths += len(changed)
        new += len(added)
        rows = []
        row = _b_drift(changed, readme, observed=f"README.md not changed in commit {sha[:12]}",
                       expected=f"the README in the same commit (AD-18); {waive}")
        if row is not None:
            rows.append(row)
        if sha in trees:                      # (a) and (d) in THIS commit's tree (bug-log #335 review, S3)
            files, ids = trees[sha]
            for num in sorted(files):
                if num not in ids:
                    rows.extend(DriftRow(
                        invariant="(a) registry-row-missing",
                        file=path,
                        observed=f"no row for ADR-{num} in README.md at commit {sha[:12]}",
                        expected=f"the ADR and its row in the same commit (AD-18); {waive}",
                    ) for path in files[num])
            for num in sorted(ids - set(files)):
                rows.append(DriftRow(
                    invariant="(d) decision-file-missing",
                    file=f"{ADR_DIR_NAME}/{num}-*.md",
                    observed=f"README.md at commit {sha[:12]} has a row for ADR-{num}, but that commit has no {num}-*.md",
                    expected=f"the row and its ADR in the same commit (AD-18); {waive}",
                ))
        if rows:
            breaking[sha] = rows
    waived: set[str] = set()
    for sha, why in sorted(waivers.items()):
        ok = True
        named = {str(int(n)) for n in _WAIVER_ID_RE.findall(why)}
        unknown = sorted(named - known, key=int)
        if not named:
            ok = False
            drifts.append(DriftRow("(waiver) no-bug-log-id", f"WAIVED_COMMITS[{sha[:12]}]",
                                   f"reason {why!r}", "name the bug-log entry that records it (#NNN)"))
        elif unknown:
            ok = False
            drifts.append(DriftRow("(waiver) unknown-bug-log-id", f"WAIVED_COMMITS[{sha[:12]}]",
                                   f"reason names #{', #'.join(unknown)}; {BUG_LOG_NAME} at HEAD has no such entry",
                                   "name an entry that exists (its `### `#NNN`` heading)"))
        if _git_ci(repo_root, "merge-base", "--is-ancestor", sha, ORIGIN_MAIN).returncode != 0:
            ok = False
            drifts.append(DriftRow("(waiver) not-on-origin-main", f"WAIVED_COMMITS[{sha[:12]}]",
                                   f"not an ancestor of {ORIGIN_MAIN}",
                                   "an unpushed commit is fixed by rewriting it, not waived"))
        if sha not in breaking:
            ok = False
            drifts.append(DriftRow("(waiver) stale", f"WAIVED_COMMITS[{sha[:12]}]",
                                   f"not a commit in {mark[:12]}..HEAD that breaks a per-commit rule",
                                   "delete the entry"))
        if ok:
            waived.add(sha)
    for sha, rows in breaking.items():
        if sha not in waived:
            drifts.extend(rows)
    if drifts:
        _emit_drift_table(drifts)
        return 1
    if not commits and not merges:
        per = "0 commits after the mark, so the per-commit rules checked nothing"
    else:
        per = (f"{len(commits)} commit(s) checked: {touched} changed {paths} ADR path(s), "
               f"{new} ADR(s) added; (a) and (d) read at {len(trees)} commit(s) that touch the "
               f"decisions directory; {len(waived)} waived; {merges} merge(s) counted, not checked")
    print(
        f"adr-registry-check (ci, {mark[:12]}..{head[:12]}): PASS — {len(adr_files)} ADR files, "
        f"{len(registered_ids)} Registry rows: (a) (c) (d) hold; per commit, (b), and (a) and (d) "
        f"in that commit's own tree: {per}"
    )
    return 0


# ---------------------------------------------------------------------------
# Self-test (inline --self-test flag, D-ADR-6 / R4).
# ---------------------------------------------------------------------------

class _SelfTest(unittest.TestCase):
    """In-process self-test suite. Uses tmpdir fixtures — never mutates the real repo tree."""

    @staticmethod
    def _make_readme(ids: list[str]) -> str:
        """Build a minimal README.md text with a ## Registry table for the given IDs."""
        rows = "\n".join(
            f"| {id_} | test title | accepted | 2026-01-01 |" for id_ in ids
        )
        return (
            "---\n"
            "slug: test\n"
            "status: in-progress\n"
            "updated: 2026-01-01\n"
            "---\n\n"
            "## Registry\n\n"
            "| ID    | Title | Status   | Date       |\n"
            "|-------|-------|----------|------------|\n"
            f"{rows}\n\n"
            "## Changelog\n"
        )

    @staticmethod
    def _make_adr(number: str, status: str = "accepted") -> str:
        return (
            f"---\n"
            f"adr: {number}\n"
            f"title: test\n"
            f"status: {status}\n"
            f"date: 2026-01-01\n"
            f"supersedes: none\n"
            f"superseded-by: none\n"
            f"---\n\n"
            f"# ADR-{number}: test\n"
        )

    def _check(
        self,
        adr_texts: dict[str, str],        # filename → content
        registered_ids: list[str],
        staged_adr_paths: list[str] | None,
        readme_is_staged: bool,
    ) -> list[DriftRow]:
        """Run invariant checks against synthetic in-memory fixtures."""
        with tempfile.TemporaryDirectory() as tmpdir:
            adr_dir = Path(tmpdir) / "adr"
            adr_dir.mkdir()
            adr_files: list[Path] = []
            for name, content in adr_texts.items():
                p = adr_dir / name
                p.write_text(content, encoding="utf-8")
                # Only include files matching [0-9][0-9][0-9][0-9]-*.md
                if re.match(r"^\d{4}-.*\.md$", name):
                    if name not in {"README.md", "TEMPLATE.md"}:
                        adr_files.append(p)

            registered = set(registered_ids)
            # For staged_adr_paths we pass as-is (the seam).
            # For file paths in drifts the function uses relative_to(REPO_ROOT) but
            # our test files are in tmpdir — patch the file paths to be relative to tmpdir.
            # Instead, run _check_invariants with adr_files pointing to the tmpdir files
            # and capture the relative paths computed from the tmpdir root.
            # We need a small wrapper that uses tmpdir as the root for relative paths.
            return _check_invariants_raw(
                adr_files=adr_files,
                registered_ids=registered,
                staged_adr_paths=staged_adr_paths,
                readme_is_staged=readme_is_staged,
                repo_root=Path(tmpdir),
            )

    # --- Case 1: (a) missing row ---
    def test_case1_missing_row(self) -> None:
        # NOTE (2026-08-15): this fixture used to register id "0001" while
        # providing only the file "0099-foo.md" — a registry row with no
        # decision file, i.e. the very drift invariant (d) now detects.  It was
        # invisible while only direction (a) was enforced, and the new check
        # flagged it the moment it landed.  Registering nothing isolates (a);
        # the mixed case is covered explicitly by case 7.
        drifts = self._check(
            adr_texts={"0099-foo.md": self._make_adr("0099")},
            registered_ids=[],  # 0099 has no row → (a) only
            staged_adr_paths=None,
            readme_is_staged=False,
        )
        self.assertEqual(len(drifts), 1)
        self.assertEqual(drifts[0].invariant, "(a) registry-row-missing")
        self.assertIn("0099", drifts[0].file)

    # --- Case 2: (b) updated-not-bumped ---
    def test_case2_updated_not_bumped(self) -> None:
        drifts = self._check(
            adr_texts={"0001-foo.md": self._make_adr("0001")},
            registered_ids=["0001"],
            staged_adr_paths=["_bmad-output/planning-artifacts/architecture/decisions/0001-foo.md"],
            readme_is_staged=False,
        )
        self.assertEqual(len(drifts), 1)
        self.assertEqual(drifts[0].invariant, "(b) updated-not-bumped")

    # --- Case 3: (c) status-out-of-enum ---
    def test_case3_status_out_of_enum(self) -> None:
        drifts = self._check(
            adr_texts={"0001-foo.md": self._make_adr("0001", status="in-progress")},
            registered_ids=["0001"],
            staged_adr_paths=None,
            readme_is_staged=False,
        )
        self.assertEqual(len(drifts), 1)
        self.assertEqual(drifts[0].invariant, "(c) status-out-of-enum")
        self.assertIn("in-progress", drifts[0].observed)

    # --- Case 4: exclude-rule — TEMPLATE.md + README.md never trigger (a)/(c) ---
    def test_case4_exclude_rule(self) -> None:
        # TEMPLATE.md and README.md don't start with 4 digits; glob excludes them.
        # Confirm they are NOT in adr_files (the _check helper only adds 4-digit files).
        drifts = self._check(
            adr_texts={
                "TEMPLATE.md": self._make_adr("NNNN", status="proposed"),
                "README.md": "---\nstatus: in-progress\n---\n\n## Registry\n",
                "0001-real.md": self._make_adr("0001"),
            },
            registered_ids=["0001"],
            staged_adr_paths=None,
            readme_is_staged=False,
        )
        # 0001 has a row and accepted status → clean.
        self.assertEqual(len(drifts), 0)

    # --- Case 5: clean run → zero drifts ---
    def test_case5_clean(self) -> None:
        drifts = self._check(
            adr_texts={"0001-foo.md": self._make_adr("0001")},
            registered_ids=["0001"],
            staged_adr_paths=["_bmad-output/planning-artifacts/architecture/decisions/0001-foo.md"],
            readme_is_staged=True,
        )
        self.assertEqual(len(drifts), 0)

    # --- Case 6: (d) decision-file-missing — the converse of (a), bug-log #86 ---
    def test_case6_decision_file_missing(self) -> None:
        # Registry announces 0001 AND 0079; only 0001 exists on disk.
        drifts = self._check(
            adr_texts={"0001-foo.md": self._make_adr("0001")},
            registered_ids=["0001", "0079"],
            staged_adr_paths=None,
            readme_is_staged=False,
        )
        self.assertEqual(len(drifts), 1)
        self.assertEqual(drifts[0].invariant, "(d) decision-file-missing")
        self.assertIn("0079", drifts[0].file)

    # --- Case 7: (a) and (d) are INDEPENDENT directions, not one check ---
    # Guards against a future "simplification" that collapses them: a file with
    # no row and a row with no file must produce one drift EACH.
    def test_case7_both_directions_are_independent(self) -> None:
        drifts = self._check(
            adr_texts={"0002-orphan-file.md": self._make_adr("0002")},  # file, no row
            registered_ids=["0003"],                                    # row, no file
            staged_adr_paths=None,
            readme_is_staged=False,
        )
        kinds = sorted(d.invariant for d in drifts)
        self.assertEqual(
            kinds,
            ["(a) registry-row-missing", "(d) decision-file-missing"],
            "each direction must be reported separately",
        )


_PIN = ["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false",
        "-c", "core.hooksPath=/dev/null", "-c", "init.defaultObjectFormat=sha1",
        "-c", "init.defaultBranch=main", "-c", "core.fsmonitor=false"]
# Fixtures read NO user or system git config.  On the dev box `commit.gpgsign=true`
# through 1Password's op-ssh-sign IS set globally, so without the signing pin every
# fixture commit would reach the signer; and keys such as merge.verifySignatures or
# protocol.file.allow would turn the merge and clone cases red for reasons outside this
# gate (#189).  _PIN keeps its pins as well: neither layer alone is trusted.
_FIXTURE_ENV = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
                "GIT_AUTHOR_DATE": "2026-01-01T00:00:00+0000",
                "GIT_COMMITTER_DATE": "2026-01-01T00:00:00+0000"}

# The cases that must run: a case renamed off the `test_` prefix, or deleted, fails the run.
_SELF_TEST_FLOOR = 49


class _ModeSelfTest(unittest.TestCase):
    """Both modes against throwaway repositories: GIT_* scrubbed, no user config, dates pinned."""

    @classmethod
    def setUpClass(cls) -> None:
        cls._tpl_td = tempfile.TemporaryDirectory()
        cls._templates: dict[tuple[str, ...], tuple[Path, str]] = {}

    @classmethod
    def tearDownClass(cls) -> None:
        cls._tpl_td.cleanup()

    def setUp(self) -> None:
        self._td = tempfile.TemporaryDirectory()
        self.tmp = Path(self._td.name).resolve()
        self.n = 0
        self.fresh(["0001"])

    def tearDown(self) -> None:
        self._td.cleanup()

    # --- fixture helpers ---
    def fresh(self, ids: list[str]) -> None:
        """A new repository whose first commit registers `ids`; that commit is the mark.

        Built once per id set and copied (a git call costs ~25 ms here; the copy, ~2 ms).
        Pinned dates make every build of one id set the same commit.
        """
        key = tuple(ids)
        if key not in self._templates:
            self.root = Path(self._tpl_td.name).resolve() / f"tpl{len(self._templates)}"
            self.dir.mkdir(parents=True)
            self.g("init", "-q")
            self.write_readme(ids)
            for num in ids:
                self.write_adr(num)
            bug_log = self.root / BUG_LOG_NAME   # the entry a waiver's reason must name
            bug_log.parent.mkdir(parents=True)
            bug_log.write_text("# bug-log (fixture)\n\n### `#7` — a fixture entry\n", encoding="utf-8")
            self.g("add", "-A")
            self.g("commit", "-qm", "base")
            self._templates[key] = (self.root, self.head())
        tpl, self.mark = self._templates[key]
        self.n += 1
        self.root = self.tmp / f"repo{self.n}"
        shutil.copytree(tpl, self.root, symlinks=True)

    @property
    def dir(self) -> Path:
        return self.root / ADR_DIR_NAME

    def g(self, *a: str, env: dict[str, str] | None = None, root: Path | None = None) -> str:
        p = subprocess.run(
            ["git", "-C", str(root or self.root), *_PIN, *a], capture_output=True, text=True,
            env={**_clean_env(), **_FIXTURE_ENV, **(env or {})},
        )
        if p.returncode != 0:
            raise AssertionError(f"fixture: git {' '.join(a)} failed: {p.stderr.strip()}")
        return p.stdout.strip()

    def head(self) -> str:
        return self.g("rev-parse", "HEAD")

    def write_readme(self, ids: list[str]) -> None:
        (self.dir / "README.md").write_text(_SelfTest._make_readme(ids), encoding="utf-8")

    def write_adr(self, num: str, status: str = "accepted", name: str | None = None) -> None:
        (self.dir / (name or f"{num}-a.md")).write_text(_SelfTest._make_adr(num, status), encoding="utf-8")

    def touch(self, name: str) -> None:
        self.n += 1
        with open(self.dir / name, "a", encoding="utf-8") as f:
            f.write(f"<!-- edit {self.n} -->\n")

    def stage(self, *names: str, touch: bool = True) -> None:
        for n in names if touch else ():
            self.touch(n)
        self.g("add", *[f"{ADR_DIR_NAME}/{n}" for n in names])

    def commit(self, msg: str, *names: str, touch: bool = True) -> str:
        self.stage(*names, touch=touch)
        self.g("commit", "-qm", msg)
        return self.head()

    def push(self) -> None:
        self.g("update-ref", ORIGIN_MAIN, "HEAD")

    def n_files(self, root: Path | None = None) -> int:
        return len(list(((root or self.root) / ADR_DIR_NAME).glob("[0-9][0-9][0-9][0-9]-*.md")))

    def ci(self, mark: str | None = None, waivers: dict[str, str] | None = None,
           root: Path | None = None) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = _run_ci(root or self.root, self.mark if mark is None else mark,
                         {} if waivers is None else waivers)
        return rc, out.getvalue(), err.getvalue()

    def staged(self, root: Path | None = None) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = _run_pre_commit(root or self.root)
        return rc, out.getvalue(), err.getvalue()

    # --- c01 the #335 M2 shape: an ADR committed without the README -> red in --ci ---
    def test_c01_adr_without_readme_committed(self) -> None:
        sha = self.commit("adr only", "0001-a.md")
        self.assertEqual(self.g("diff", "--cached", "--name-only"), "", "premise: index == HEAD")
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(b) updated-not-bumped", err)
        self.assertIn(f"README.md not changed in commit {sha[:12]}", err)

    # --- c02 its partner, with every PASS-line number DERIVED from the fixture ---
    def test_c02_adr_with_readme_one_commit(self) -> None:
        self.commit("adr + readme", "0001-a.md", "README.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn(f"(ci, {self.mark[:12]}..{self.head()[:12]}): PASS — {self.n_files()} ADR files, "
                      "1 Registry rows: (a) (c) (d) hold", out)
        self.assertIn("1 commit(s) checked: 1 changed 1 ADR path(s), 0 ADR(s) added; (a) and (d) read at "
                      "1 commit(s) that touch the decisions directory; 0 waived; 0 merge(s) counted, not checked",
                      out)

    # --- c03 per COMMIT, not per range: ADR then README in two commits -> red ---
    def test_c03_split_across_two_commits(self) -> None:
        first = self.commit("adr", "0001-a.md")
        self.commit("readme", "README.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"commit {first[:12]}", err)

    # --- c04 an empty range says so ---
    def test_c04_empty_range_says_so(self) -> None:
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("0 commits after the mark, so the per-commit rules checked nothing", out)

    # --- c05 the mark bounds the range and is exclusive ---
    def test_c05a_drift_before_the_mark_is_not_read(self) -> None:
        self.commit("adr only", "0001-a.md")
        self.mark = self.commit("readme", "README.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("0 commits after the mark", out)

    def test_c05b_the_mark_itself_is_not_read(self) -> None:
        self.mark = self.commit("adr only, and it is the mark", "0001-a.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("0 commits after the mark", out)

    # --- c06 a merge is counted, its side commit is checked ---
    def _merge(self, side_names: tuple[str, ...]) -> str:
        self.g("checkout", "-q", "-b", "side")
        side = self.commit("side", *side_names)
        self.g("checkout", "-q", "main")
        (self.root / "other.txt").write_text("x", encoding="utf-8")
        self.g("add", "other.txt")
        self.g("commit", "-qm", "main")
        self.g("merge", "-q", "--no-ff", "-m", "merge", "side")
        return side

    def test_c06a_merge_side_commit_is_checked(self) -> None:
        side = self._merge(("0001-a.md",))
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"commit {side[:12]}", err)

    def test_c06b_merge_counted_not_checked(self) -> None:
        self._merge(("0001-a.md", "README.md"))
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("2 commit(s) checked: 1 changed 1 ADR path(s), 0 ADR(s) added; (a) and (d) read at "
                      "1 commit(s) that touch the decisions directory; 0 waived; 1 merge(s) counted, not checked",
                      out)

    # --- c07 waivers: on origin/main and citing a bug-log id, or red ---
    def test_c07a_waived(self) -> None:
        sha = self.commit("adr only", "0001-a.md")
        self.push()
        rc, out, err = self.ci(waivers={sha: "bug-log #7"})
        self.assertEqual(rc, 0, out + err)
        self.assertIn("; 1 waived;", out)

    def test_c07b_stale_waiver(self) -> None:
        sha = self.commit("adr + readme", "0001-a.md", "README.md")
        self.push()
        rc, out, err = self.ci(waivers={sha: "bug-log #7"})
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(waiver) stale", err)

    def test_c07c_waiver_names_a_bug_log_id(self) -> None:
        sha = self.commit("adr only", "0001-a.md")
        self.push()
        rc, out, err = self.ci(waivers={sha: "known"})
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(waiver) no-bug-log-id", err)

    def test_c07d_waiver_of_an_unpushed_commit(self) -> None:
        self.push()  # origin/main stays at the mark
        sha = self.commit("adr only", "0001-a.md")
        rc, out, err = self.ci(waivers={sha: "bug-log #7"})
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(waiver) not-on-origin-main", err)
        self.assertIn("(b) updated-not-bumped", err)

    def test_c07e_the_cli_default_ledger_is_read(self) -> None:
        sha = self.commit("adr only", "0001-a.md")
        self.push()
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(sys.modules[__name__], "WAIVED_COMMITS", {sha: "bug-log #7"}), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = _run_ci(self.root, self.mark)
        self.assertEqual(rc, 0, out.getvalue() + err.getvalue())
        self.assertIn("; 1 waived;", out.getvalue())

    # --- c07f/c07g the reason's id names an entry that EXISTS, in ASCII digits (review N1) ---
    def test_c07f_waiver_names_an_entry_that_does_not_exist(self) -> None:
        sha = self.commit("adr only", "0001-a.md")
        self.push()
        rc, out, err = self.ci(waivers={sha: "bug-log #8"})   # the fixture's bug-log holds #7 only
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(waiver) unknown-bug-log-id", err)
        self.assertIn("(b) updated-not-bumped", err)

    def test_c07g_waiver_id_is_ascii_digits(self) -> None:
        sha = self.commit("adr only", "0001-a.md")
        self.push()
        rc, out, err = self.ci(waivers={sha: "bug-log #\u0667"})   # ARABIC-INDIC DIGIT SEVEN: int() reads it as 7
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(waiver) no-bug-log-id", err)

    # --- c08 cannot measure -> exit 2, never a pass ---
    def test_c08a_shallow_clone_holding_the_mark(self) -> None:
        mark = self.commit("adr + readme", "0001-a.md", "README.md")
        self.commit("adr + readme", "0001-a.md", "README.md")
        shallow = self.tmp / "shallow"
        self.g("clone", "-q", "--depth", "2", self.root.as_uri(), str(shallow), root=self.tmp)
        self.g("rev-parse", "--verify", f"{mark}^{{commit}}", root=shallow)  # premise: the mark is there
        rc, out, err = self.ci(mark=mark, root=shallow)
        self.assertEqual(rc, 2, out + err)
        self.assertIn("SHALLOW", err)

    def test_c08b_mark_missing(self) -> None:
        rc, out, err = self.ci(mark="0" * 39 + "1")
        self.assertEqual(rc, 2, out + err)
        self.assertIn("is not in this clone", err)

    def test_c08c_mark_not_an_ancestor(self) -> None:
        self.g("checkout", "-q", "-b", "side")
        off = self.commit("side", "README.md")
        self.g("checkout", "-q", "main")
        rc, out, err = self.ci(mark=off)
        self.assertEqual(rc, 2, out + err)
        self.assertIn("not an ancestor of HEAD (HEAD predates it, or history was rewritten past it)", err)

    def test_c08d_readme_missing_both_modes(self) -> None:
        (self.dir / "README.md").unlink()
        for name, run in (("ci", self.ci), ("staged", self.staged)):
            with self.subTest(mode=name):
                rc, out, err = run()
                self.assertEqual(rc, 2, out + err)
                self.assertIn("not found", err)

    def test_c08g_readme_unreadable_both_modes(self) -> None:
        (self.dir / "README.md").unlink()
        (self.dir / "README.md").mkdir()
        for name, run in (("ci", self.ci), ("staged", self.staged)):
            with self.subTest(mode=name):
                rc, out, err = run()
                self.assertEqual(rc, 2, out + err)
                self.assertIn("cannot read README", err)

    def test_c08e_not_a_repository_both_modes(self) -> None:
        plain = self.tmp / "plain"
        (plain / ADR_DIR_NAME).mkdir(parents=True)
        (plain / README_NAME).write_text(_SelfTest._make_readme(["0001"]), encoding="utf-8")
        (plain / ADR_DIR_NAME / "0001-a.md").write_text(_SelfTest._make_adr("0001"), encoding="utf-8")
        rc, out, err = self.ci(root=plain)
        self.assertEqual(rc, 2, out + err)
        self.assertIn("not a git repository", err)
        rc, out, err = self.staged(root=plain)
        self.assertEqual(rc, 2, out + err)
        self.assertIn("cannot read the staged index", err)

    def test_c08f_waivers_without_origin_main(self) -> None:
        sha = self.commit("adr only", "0001-a.md")
        rc, out, err = self.ci(waivers={sha: "bug-log #7"})
        self.assertEqual(rc, 2, out + err)
        self.assertIn(f"{ORIGIN_MAIN} is absent", err)

    # --- c09 the source of (b) differs by mode: a staged decoy moves the staged mode only ---
    def test_c09_staged_decoy_is_not_read_by_ci(self) -> None:
        self.commit("adr + readme", "0001-a.md", "README.md")
        self.stage("0001-a.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        rc2, out2, err2 = self.staged()
        self.assertEqual(rc2, 1, out2 + err2)
        self.assertIn("README.md not staged in this commit", err2)

    # --- c10 the staged mode: PASS lines with derived numbers, and the CI refusal ---
    def test_c10a_staged_pass_line(self) -> None:
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn(f"(staged index): PASS — {self.n_files()} ADR files, 1 Registry rows: (a) (c) (d) hold; "
                      "(b) no numbered ADR staged, so it did not apply", out)

    def test_c10b_staged_refuses_in_ci(self) -> None:
        os.environ["GITHUB_ACTIONS"] = "true"
        try:
            rc, out, err = self.staged()
        finally:
            del os.environ["GITHUB_ACTIONS"]
        self.assertEqual(rc, 2, out + err)
        self.assertIn("run --ci", err)

    def test_c10c_staged_adr_with_readme(self) -> None:
        self.stage("0001-a.md", "README.md")
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("(b) 1 staged ADR path(s), README staged", out)

    def test_c10d_staged_two_adrs(self) -> None:
        self.fresh(["0001", "0002"])
        self.stage("0001-a.md", "0002-a.md", "README.md")
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn(f"PASS — {self.n_files()} ADR files, 2 Registry rows", out)
        self.assertIn("(b) 2 staged ADR path(s), README staged", out)

    # --- c11 the CLI: --ci reaches _run_ci with the declared defaults ---
    def test_c11_dispatch_and_defaults(self) -> None:
        mod = sys.modules[__name__]
        with mock.patch.object(mod, "_run_ci", return_value=41), \
                mock.patch.object(mod, "_run_pre_commit", return_value=42):
            self.assertEqual([main(["--ci"]), main([]), main(["--pre-commit"])], [41, 42, 42],
                             "--ci must not fall back to the staged read (bug-log #335)")
        params = inspect.signature(_run_ci).parameters
        self.assertEqual(params["repo_root"].default, REPO_ROOT)
        self.assertEqual(params["mark"].default, ENFORCED_FROM)
        self.assertIsNone(params["waivers"].default)
        self.assertRegex(ENFORCED_FROM, r"^[0-9a-f]{40}$")
        for sha, why in WAIVED_COMMITS.items():
            self.assertRegex(sha, r"^[0-9a-f]{40}$")
            self.assertRegex(why, r"#[0-9]+")

    # --- c12/c13 (a) per commit: a NEW ADR's row must be in ITS commit (C1) ---
    def test_c12_new_adr_row_in_the_next_commit(self) -> None:
        self.write_adr("0002")
        first = self.commit("adr 0002 + README bump, no row", "0002-a.md", "README.md")
        self.write_readme(["0001", "0002"])
        self.commit("the row", "README.md", touch=False)
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"no row for ADR-0002 in README.md at commit {first[:12]}", err)

    def test_c13_new_adr_with_its_row(self) -> None:
        self.write_adr("0002")
        self.write_readme(["0001", "0002"])
        self.commit("adr 0002 + its row", "0002-a.md", "README.md", touch=False)
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("1 commit(s) checked: 1 changed 1 ADR path(s), 1 ADR(s) added; (a) and (d) read at 1 commit(s)", out)

    # --- c14 --ci counts, two ADRs: every number differs from c02's ---
    def test_c14_two_adrs_derived_counts(self) -> None:
        self.fresh(["0001", "0002"])
        self.commit("both + readme", "0001-a.md", "0002-a.md", "README.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn(f"(ci, {self.mark[:12]}..{self.head()[:12]}): PASS — {self.n_files()} ADR files, "
                      "2 Registry rows", out)
        self.assertIn("1 commit(s) checked: 1 changed 2 ADR path(s), 0 ADR(s) added", out)

    # --- c15/c16 (a) (c) (d) on the tree, through EACH mode's entry point (Q1) ---
    def _tree_drifts(self) -> list[tuple[str, Callable[[], None], str]]:
        def a() -> None:  # an ADR with no row (for --ci: before the mark, so only the tree sees it)
            self.write_adr("0002")
            self.touch("README.md")
        def c() -> None:
            self.write_adr("0001", status="in-progress")
            self.touch("README.md")
        def d() -> None:
            self.write_readme(["0001", "0009"])
        return [("a", a, "(a) registry-row-missing"), ("c", c, "(c) status-out-of-enum"),
                ("d", d, "(d) decision-file-missing")]

    def test_c15_tree_invariants_through_ci(self) -> None:
        for name, make, invariant in self._tree_drifts():
            with self.subTest(invariant=name):
                self.fresh(["0001"])
                make()
                self.g("add", "-A")
                self.g("commit", "-qm", f"drift {name}")
                self.mark = self.head()  # the per-commit rules cannot see it: only the tree can
                rc, out, err = self.ci()
                self.assertEqual(rc, 1, out + err)
                self.assertIn(invariant, err)

    def test_c16_tree_invariants_through_the_staged_mode(self) -> None:
        for name, make, invariant in self._tree_drifts():
            with self.subTest(invariant=name):
                self.fresh(["0001"])
                make()
                self.g("add", "-A")
                rc, out, err = self.staged()
                self.assertEqual(rc, 1, out + err)
                self.assertIn(invariant, err)

    # --- c17 the staged read FOLLOWS the hook's GIT_INDEX_FILE (`git commit -a`) ---
    def test_c17_staged_read_follows_git_index_file(self) -> None:
        alt = self.root / ".git" / "alt-index"
        alt.write_bytes((self.root / ".git" / "index").read_bytes())
        self.touch("0001-a.md")
        self.g("add", f"{ADR_DIR_NAME}/0001-a.md", env={"GIT_INDEX_FILE": str(alt)})
        self.assertEqual(self.g("diff", "--cached", "--name-only"), "", "premise: .git/index is clean")
        os.environ["GIT_INDEX_FILE"] = str(alt)
        try:
            rc, out, err = self.staged()
        finally:
            del os.environ["GIT_INDEX_FILE"]
        self.assertEqual(rc, 1, out + err)
        self.assertIn("README.md not staged in this commit", err)
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("no numbered ADR staged", out)

    # --- c18 --ci and the fixture builder IGNORE a hook's GIT_DIR / GIT_INDEX_FILE ---
    def test_c18_ci_ignores_a_hook_environment(self) -> None:
        victim = self.tmp / "victim"
        victim.mkdir()
        self.g("init", "-q", root=victim)
        (victim / "v.txt").write_text("v", encoding="utf-8")
        self.g("add", "v.txt", root=victim)
        vidx = victim / ".git" / "index"
        before = vidx.read_bytes()
        os.environ.update(GIT_DIR=str(victim / ".git"), GIT_INDEX_FILE=str(vidx))
        try:
            sha = self.commit("adr only", "0001-a.md")
            rc, out, err = self.ci()
        finally:
            del os.environ["GIT_DIR"], os.environ["GIT_INDEX_FILE"]
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"commit {sha[:12]}", err)
        self.assertEqual(vidx.read_bytes(), before, "the victim index was written")

    # --- c19 ONE filter: each change set gets the same (b) verdict from both modes (Q5, C3) ---
    def test_c19_both_modes_classify_alike(self) -> None:
        cafe = "0002-café.md"
        def nested(name: str, with_adr: bool):
            def change() -> None:
                (self.dir / "notes").mkdir()
                (self.dir / "notes" / name).write_text("nested\n", encoding="utf-8")
                if with_adr:
                    self.touch("0001-a.md")
                self.g("add", "-A")
            return change
        def rename_and_edit() -> None:
            # Review S2: with rename detection this is R100 00-index.txt 00-index2.txt, M 0001-a.md:
            # five tokens, and a pairing that drops the odd one loses the ADR.  Measured rc 1.
            self.g("mv", f"{ADR_DIR_NAME}/00-index.txt", f"{ADR_DIR_NAME}/00-index2.txt")
            self.stage("0001-a.md")
        # A README.md outside the decisions directory never reaches the filter (the pathspec
        # stops it; measured, bug-log #335 P26); one INSIDE it, in a subdirectory, does.
        cases = [
            ("an ADR with a README.md in a decisions/ subdirectory", nested("README.md", True), True),
            ("a numbered ADR in a decisions/ subdirectory, alone", nested("0003-x.md", False), False),
            ("TEMPLATE.md alone", lambda: self.stage("TEMPLATE.md"), False),
            ("an ADR deleted alone", lambda: self.g("rm", "-q", f"{ADR_DIR_NAME}/0001-a.md"), False),
            ("an ADR renamed alone", lambda: self.g("mv", f"{ADR_DIR_NAME}/0001-a.md", f"{ADR_DIR_NAME}/0001-z.md"), True),
            ("a non-ASCII ADR alone", lambda: self.stage(cafe), True),
            ("a non-ADR rename that sorts first, with an ADR edit", rename_and_edit, True),
            # Review N3: ARABIC-INDIC digits are \d but not [0-9], and not the on-disk glob's.
            ("a Unicode-digit name alone", lambda: self.stage("\u0660\u0660\u0660\u0662-x.md"), False),
        ]
        for label, change, red in cases:
            with self.subTest(change=label):
                self.fresh(["0001"])
                self.write_adr("0002", name=cafe)
                self.write_readme(["0001", "0002"])
                (self.dir / "TEMPLATE.md").write_text(_SelfTest._make_adr("NNNN", "proposed"), encoding="utf-8")
                (self.dir / "00-index.txt").write_text("an index, not an ADR\n", encoding="utf-8")
                self.g("add", "-A")
                self.g("commit", "-qm", "parity base")
                self.mark = self.head()
                change()
                staged_b = "(b) updated-not-bumped" in self.staged()[2]
                self.g("commit", "-qm", label)
                ci_b = "(b) updated-not-bumped" in self.ci()[2]
                self.assertEqual((staged_b, ci_b), (red, red))

    # --- c20 an odd `-z` token count is an exit 2 in both modes, never a dropped path (review S2) ---
    def test_c20_odd_token_count_is_exit_2(self) -> None:
        self.assertEqual(_z_pairs("M\0a\0A\0b\0"), [("M", "a"), ("A", "b")])
        with self.assertRaises(RuntimeError):
            _z_pairs("R100\0a\0b\0M\0c\0")
        self.commit("adr + readme", "0001-a.md", "README.md")
        self.stage("0001-a.md", "README.md")
        real = _z_pairs
        for name, run in (("ci", self.ci), ("staged", self.staged)):
            with self.subTest(mode=name):
                rc, out, err = run()
                self.assertEqual(rc, 0, "premise: clean " + out + err)
                with mock.patch.object(sys.modules[__name__], "_z_pairs", lambda o: real(o + "X\0")):
                    rc, out, err = run()
                self.assertEqual(rc, 2, out + err)
                self.assertIn("odd token count", err)

    # --- c21 a type change is a change: an ADR swapped for a symlink needs the README (review N2) ---
    def test_c21_type_change_counts(self) -> None:
        for with_readme in (False, True):
            with self.subTest(readme=with_readme):
                self.fresh(["0001"])
                (self.dir / "body.txt").write_text(_SelfTest._make_adr("0001"), encoding="utf-8")
                self.mark = self.commit("a body for the link", "body.txt", touch=False)
                (self.dir / "0001-a.md").unlink()
                os.symlink("body.txt", self.dir / "0001-a.md")
                self.stage("0001-a.md", touch=False)
                if with_readme:
                    self.stage("README.md")
                self.assertIn(f"T\t{ADR_DIR_NAME}/0001-a.md",
                              self.g("diff", "--cached", "--no-renames", "--name-status"), "premise: a type change")
                st = self.staged()
                self.g("commit", "-qm", "the ADR swapped for a symlink")
                ci = self.ci()
                want = 0 if with_readme else 1
                self.assertEqual((st[0], ci[0]), (want, want), st[1] + st[2] + ci[1] + ci[2])

    # --- c22-c25 (a) and (d) in the tree of EVERY commit that touches the directory (review S3).
    #     Each: the broken sequence is red at its first commit, the same change in one commit green. ---
    def test_c22_a_row_before_its_adr(self) -> None:          # the bug-log #86 shape
        self.write_readme(["0001", "0002"])
        first = self.commit("the row, no ADR", "README.md", touch=False)
        self.write_adr("0002")
        self.commit("the ADR, one commit late", "0002-a.md", "README.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"README.md at commit {first[:12]} has a row for ADR-0002", err)
        self.fresh(["0001"])
        self.write_readme(["0001", "0002"])
        self.write_adr("0002")
        self.commit("the row and the ADR together", "README.md", "0002-a.md", touch=False)
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)

    def test_c23_an_adr_edited_while_its_row_is_gone(self) -> None:
        self.touch("0001-a.md")
        self.write_readme([])
        first = self.commit("the ADR edited, its row deleted", "0001-a.md", "README.md", touch=False)
        self.write_readme(["0001"])
        self.commit("the row back", "README.md", touch=False)
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"no row for ADR-0001 in README.md at commit {first[:12]}", err)
        self.fresh(["0001"])
        self.commit("the ADR edited, its row kept", "0001-a.md", "README.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)

    def test_c24_a_row_removed_and_restored(self) -> None:
        self.write_readme([])
        first = self.commit("README only: the row removed", "README.md", touch=False)
        self.write_readme(["0001"])
        self.commit("the row restored", "README.md", touch=False)
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"no row for ADR-0001 in README.md at commit {first[:12]}", err)
        self.fresh(["0001"])
        self.commit("README only, the row kept", "README.md")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("1 commit(s) checked: 0 changed 0 ADR path(s), 0 ADR(s) added; (a) and (d) read at "
                      "1 commit(s) that touch the decisions directory", out)

    def test_c25_an_adr_deleted_before_its_row(self) -> None:
        self.g("rm", "-q", f"{ADR_DIR_NAME}/0001-a.md")
        self.g("commit", "-qm", "the ADR deleted, its row kept")
        first = self.head()
        self.write_readme([])
        self.commit("the row dropped, one commit late", "README.md", touch=False)
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn(f"README.md at commit {first[:12]} has a row for ADR-0001", err)
        self.fresh(["0001"])
        self.g("rm", "-q", f"{ADR_DIR_NAME}/0001-a.md")
        self.write_readme([])
        self.commit("the ADR and its row dropped together", "README.md", touch=False)
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)


def _b_drift(adr_paths: list[str], readme_changed: bool, *, observed: str, expected: str) -> DriftRow | None:
    """Invariant (b) for ONE change set (the staged index, or one commit)."""
    if not adr_paths or readme_changed:
        return None
    return DriftRow(invariant="(b) updated-not-bumped", file=adr_paths[0], observed=observed, expected=expected)


def _check_invariants_raw(
    *,
    adr_files: list[Path],
    registered_ids: set[str],
    staged_adr_paths: list[str] | None,
    readme_is_staged: bool,
    repo_root: Path,
) -> list[DriftRow]:
    """Like _check_invariants but accepts an arbitrary repo_root for relative paths.

    Used by the self-test to avoid depending on REPO_ROOT global.
    """
    drifts: list[DriftRow] = []

    # Invariant (a).
    for adr_path in adr_files:
        num = _adr_number(adr_path)
        try:
            rel = str(adr_path.relative_to(repo_root))
        except ValueError:
            rel = adr_path.name
        if num not in registered_ids:
            drifts.append(DriftRow(
                invariant="(a) registry-row-missing",
                file=rel,
                observed="no row in README.md ## Registry table",
                expected=f"add row to README.md ## Registry table for ADR-{num}",
            ))

    # Invariant (b) — ONE implementation (_b_drift), which --ci calls per commit.
    if staged_adr_paths:
        row = _b_drift(
            staged_adr_paths, readme_is_staged,
            observed="README.md not staged in this commit",
            expected="stage _bmad-output/planning-artifacts/architecture/decisions/README.md with bumped frontmatter updated:",
        )
        if row is not None:
            drifts.append(row)

    # Invariant (c).
    for adr_path in adr_files:
        try:
            rel = str(adr_path.relative_to(repo_root))
        except ValueError:
            rel = adr_path.name
        try:
            text = adr_path.read_text(encoding="utf-8")
        except OSError as exc:
            drifts.append(DriftRow(
                invariant="(c) status-out-of-enum",
                file=rel,
                observed=f"cannot read file: {exc}",
                expected=f"set status: one of {{{', '.join(sorted(STATUS_ENUM))}}}",
            ))
            continue

        status = _parse_status(text)
        if status is None:
            drifts.append(DriftRow(
                invariant="(c) status-out-of-enum",
                file=rel,
                observed="no status: frontmatter",
                expected=f"set status: one of {{{', '.join(sorted(STATUS_ENUM))}}}",
            ))
        elif status not in STATUS_ENUM:
            drifts.append(DriftRow(
                invariant="(c) status-out-of-enum",
                file=rel,
                observed=f"status: {status}",
                expected=f"set status: one of {{{', '.join(sorted(STATUS_ENUM))}}}",
            ))

    # --- Invariant (d) — every registry row has a decision FILE (the converse of (a)) ---
    # AD-18 is bidirectional: "a numbered ADR ... PLUS its Registry row".  Until
    # 2026-08-15 only direction (a) was enforced, so a decision could be
    # *announced without being made* — and one had been: row 0079 was `accepted`
    # and cited by shipped source and by ADR-0078's "Consumes:" line, while
    # `0079-*.md` did not exist (86 files against 87 rows).  See bug-log #86.
    # "Every A has a B" and "every B has an A" are different checks; enforcing
    # only the cheap direction leaves the expensive one to discipline.
    file_ids = {_adr_number(p) for p in adr_files}
    for num in sorted(registered_ids - file_ids):
        drifts.append(DriftRow(
            invariant="(d) decision-file-missing",
            file=f"{ADR_DIR_NAME}/{num}-*.md",
            observed=f"README.md ## Registry has a row for ADR-{num}, but no matching file exists",
            expected=f"write {num}-<slug>.md, or delete the ADR-{num} row (numbers are never reused)",
        ))

    return drifts


def _run_self_test() -> int:
    """Run the inline self-test suite.  Returns 0 on all-pass, 1 on failure.

    HERMETIC: a hook hands this process GIT_INDEX_FILE (absolute under `git commit -a`),
    and the staged read under test honours it on purpose, so every GIT_* goes for the
    run; GITHUB_ACTIONS goes too, or the staged-mode cases would meet the CI refusal.
    GIT_CEILING_DIRECTORIES is set to the temp root, so a fixture that is not a
    repository cannot discover one above it.
    """
    saved = dict(os.environ)
    try:
        for key in [k for k in os.environ if k.startswith("GIT_") or k == "GITHUB_ACTIONS"]:
            del os.environ[key]
        os.environ["GIT_CEILING_DIRECTORIES"] = str(Path(tempfile.gettempdir()).resolve())
        loader = unittest.TestLoader()
        suite = unittest.TestSuite(
            [loader.loadTestsFromTestCase(_SelfTest), loader.loadTestsFromTestCase(_ModeSelfTest)]
        )
        result = unittest.TextTestRunner(verbosity=2).run(suite)
    finally:
        os.environ.clear()
        os.environ.update(saved)
    if result.wasSuccessful() and result.testsRun >= _SELF_TEST_FLOOR:
        print(f"adr-registry-check --self-test: PASS ({result.testsRun} cases [floor {_SELF_TEST_FLOOR}]: "
              "the invariants through both modes, the per-commit rules, the CLI)")
        return 0
    print(f"adr-registry-check --self-test: FAIL ({result.testsRun} cases ran [floor {_SELF_TEST_FLOOR}], "
          f"{len(result.failures) + len(result.errors)} failed)")
    return 1


# ---------------------------------------------------------------------------
# Entry point.
# ---------------------------------------------------------------------------

def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="adr_registry_check",
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--pre-commit",
        action="store_true",
        default=False,
        help=(
            "Pre-commit hook mode (default): read staged index via "
            "`git diff --cached`.  No-arg invocation also uses this mode."
        ),
    )
    mode.add_argument(
        "--self-test",
        action="store_true",
        help="Run the in-process self-test suite and exit.",
    )
    mode.add_argument(
        "--ci",
        action="store_true",
        help=(
            "CI mode: every non-merge commit in ENFORCED_FROM..HEAD, one commit at a "
            "time: (b), and (a) and (d) in the tree of each commit that touches the "
            "decisions directory (bug-log #335)."
        ),
    )
    args = parser.parse_args(argv)

    if args.ci:
        return _run_ci()

    if args.self_test:
        return _run_self_test()

    # Default: --pre-commit (also the no-arg case).
    return _run_pre_commit()


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
