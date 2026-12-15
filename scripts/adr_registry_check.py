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

  --pre-commit (the default; .githooks/pre-commit): all four off the INDEX
               (bug-log #341; until then (a) (c) (d) read the working tree, so a row
               written to disk but left unstaged passed, and an unstaged draft ADR
               failed every commit): (a) (c) (d) on the commit being made, the
               decisions directory as `git diff --cached` against the empty tree lists
               it, so an intent-to-add entry is left out as the commit leaves it out;
               (b) on the staged diff, the index against HEAD.  Under
               `git commit --amend` HEAD is the commit being replaced, not the new
               commit's parent, so (b) judges the change against it (bug-log #349;
               --ci judges the landed commit against its parent).  The staged reads
               keep git's environment on purpose: under `git commit -a` or
               `git commit <paths>` the hook is handed GIT_INDEX_FILE.
  --ci         (.github/workflows/ci.yml): (a) (c) (d) in HEAD's own tree, through the
               view and reader the staged mode uses (bug-log #341; until then they read
               the working tree, so a local --ci judged the disk), and the PER-COMMIT
               rules off each commit's own content, for every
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
`--raw -z` through ONE parser (_z_pairs), which refuses an odd token count rather
than drop a path.  Both views of a commit's content (_tree_view: the index, or HEAD's
tree) go through the same parser, and ONE file rule (_is_file_entry: not a tree, not a
submodule) decides what is an ADR file for every read.  No CLI path reads the working
tree (bug-log #341).  Q-ADR-WHEN, ratified
(a) pre-commit with this mode deferred to "an opt-in --ci flag", is in
`git show 79721ced^:spec/adr-registry-atomic-lint/feature.md`; the decisions README
§ Changelog records its implementation (bug-log #335).

Exit codes:
  0  Clean.  One PASS line on stdout naming the mode and what was read (bug-log #335;
     until then a pass printed nothing, R2.3, and read the same as a step that never
     ran the check, #187).
  1  One or more drift(s) detected.  Markdown table on stderr.
  2  Cannot measure: README unreadable (for the staged mode: not in the index, or
     not readable there), not a repository or git failing, git output it did not
     ask for (an odd `-z` token count), an unmerged index entry, a shallow clone,
     the mark missing or not an ancestor of HEAD, waivers without
     refs/remotes/origin/main, the staged mode under GITHUB_ACTIONS.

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
import posixpath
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
# (AD-18 one-atomic-commit rule: "the lint defines the home").  Repo-relative: every
# read goes through git (bug-log #341), and (d)'s drift rows name a file that is missing.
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
    modes cannot disagree about what a change set holds.  Pairs are `--raw -z`
    entries, (":<mode> <mode> <oid> <oid> <status>", path), so a non-ASCII name is not
    quoted out of the match.  No rename detection: a renamed ADR is an A on its new
    path.  A type change (T: an ADR swapped for a symlink, or back) is a change
    (bug-log #335 review, N2).  An entry is an ADR change only where one side of it
    is a file by the ONE rule, so a submodule named like an ADR is not one, and an
    ADR swapped for a submodule is (bug-log #341).  README counts in any status.
    """
    changed: list[str] = []
    added: list[str] = []
    readme = False
    for meta, path in pairs:
        f = meta.split(" ")
        if len(f) != 5 or not f[0].startswith(":"):
            raise RuntimeError(f"a `--raw -z` entry is {meta!r} for {path!r}, not "
                               "`:<mode> <mode> <oid> <oid> <status>`")
        status = f[4]
        if path == README_NAME:
            readme = True
        elif (status[:1] in "ACMRT" and _ADR_PATH_RE.match(path)
              and any(m != "000000" and _is_file_entry(m) for m in (f[0][1:], f[1]))):
            changed.append(path)
            if status[:1] == "A":
                added.append(path)
    return changed, added, readme


def _z_pairs(out: str) -> list[tuple[str, str]]:
    """`--raw -z` output as (meta, path) pairs, for every read in both modes.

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
            f"a `-z` listing gave an odd token count ({len(tokens)}), so an entry is not "
            "(meta, path), such as a rename; nothing is judged from it"
        )
    return list(zip(tokens[0::2], tokens[1::2]))


def _staged_changes(repo_root: Path = REPO_ROOT) -> list[tuple[str, str]]:
    """The staged index's `--raw` (meta, path) pairs under the decisions directory.

    Ambient environment ON PURPOSE: under `git commit -a` the hook's GIT_INDEX_FILE
    names the index being committed (pinned by the self-test's c17).
    Raises RuntimeError if git is unavailable or the root is not a repository.
    """
    try:
        result = subprocess.run(
            ["git", "diff", "--cached", "--no-color", "--no-renames", "--ignore-submodules=none", "--raw",
             "--no-abbrev", "-z", "--", ADR_DIR_NAME],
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


def _is_file_entry(mode: str) -> bool:
    """Whether a tree's or the index's entry counts as an ADR file: not a tree (40000) or a
    submodule (160000); a symlink counts.  ONE rule for every reader of a commit's own
    content: _tree_view (both modes' (a) (c) (d)), _trees_at (--ci's per-commit (a) (d)) and
    _classify ((b) in both modes) (bug-log #341).
    """
    return mode.lstrip("0") not in ("40000", "160000")


def _git_bytes(repo_root: Path, *args: str, stdin: bytes = b"", ambient: bool) -> bytes:
    """`git <args>`, bytes out.  `ambient`: the hook's environment, ON PURPOSE, for the staged
    reads (under `git commit -a` or `git commit <paths>` it names the index being committed,
    see _staged_changes); otherwise _clean_env(), for a commit's tree (--ci)."""
    try:
        proc = subprocess.run(["git", *args], cwd=repo_root, input=stdin, capture_output=True,
                              env=None if ambient else _clean_env(), check=False)
    except FileNotFoundError as exc:
        raise RuntimeError("git not found on PATH") from exc
    if proc.returncode != 0:
        sub = next((a for a in args if not a.startswith("-") and "=" not in a), "")
        raise RuntimeError(
            f"git {sub} failed (rc={proc.returncode}): {proc.stderr.decode('utf-8', 'replace').strip()}"
        )
    return proc.stdout


def _universal_newlines(text: str) -> str:
    """CRLF and a lone CR read as LF, as Python's text mode reads a file: the disk read
    (`Path.read_text`) gave the lint its text that way until bug-log #341, so a CRLF ADR's
    frontmatter parses (pinned by c40; bug-log #341 review, R3)."""
    return text.replace("\r\n", "\n").replace("\r", "\n")


# git's own limit: 2.50.1 resolves a chain of 40 symlinks in a tree and refuses 41
# (`cat-file --batch-check --follow-symlinks`, measured for bug-log #341).
_SYMLINK_HOPS = 40

# The listing options both views share.  git's config can change what a listing shows:
# diff.ignoreSubmodules hides a gitlink from the index's, submodule.<name>.ignore from both
# (measured, bug-log #341), so the flag puts every entry in front of the ONE file rule.  The
# (b) reads pass it too (_staged_changes, _commit_changes), for the same reason.
_VIEW_OPTS = ("--no-color", "--no-renames", "--ignore-submodules=none", "--raw", "--no-abbrev", "-z")


def _tree_view(repo_root: Path, commit: str | None) -> tuple[list[Path], Callable[[Path], str], set[str]] | None:
    """The decisions directory as a commit holds it: its numbered ADR files, a reader of each
    one's text, and README.md's Registry ids (bug-log #341).  `commit` None: the COMMIT BEING
    MADE, off the index (the staged mode); a commit id: that commit's tree (--ci, at HEAD).

    The listing is a diff against the empty tree.  For the index, `git diff --cached`: an
    intent-to-add entry (`git add -N`) is not listed, because the commit leaves it out; an
    unmerged entry is `U`, which is refused; a sparse index is expanded in memory
    (index.sparse=false: a sparse index lists the decisions directory as one 040000 entry,
    and nothing in it).  The ambient environment is kept ON PURPOSE (pinned by c30).  For a
    commit, the plumbing `git diff-tree -r` in _clean_env().  Both go through _z_pairs, one
    `git cat-file --batch` by object id, the ONE file rule, and one reader: a symlink is
    followed inside the decisions directory as that commit holds it; one that leaves it,
    dangles or loops reads as (c) "cannot read file".  A blob's text is UTF-8 with universal
    newlines, as the disk read gave it (_universal_newlines).  Returns None (error printed) if
    README.md is not there or cannot be read; raises RuntimeError if git fails or answers
    what it was not asked.
    """
    ambient = commit is None
    where = "in the index" if ambient else f"at HEAD {commit[:12]}"
    empty = _git_bytes(repo_root, "hash-object", "-t", "tree", "--stdin", ambient=ambient).decode("ascii").strip()
    if ambient:
        raw = _git_bytes(repo_root, "-c", "index.sparse=false", "-c", "advice.sparseIndexExpanded=false",
                         "diff", "--cached", *_VIEW_OPTS, empty, "--", ADR_DIR_NAME, ambient=True)
    else:
        raw = _git_bytes(repo_root, "diff-tree", "-r", *_VIEW_OPTS, empty, commit, "--", ADR_DIR_NAME,
                         ambient=False)
    entries: dict[str, tuple[str, str]] = {}
    for meta, path in _z_pairs(raw.decode("utf-8", "surrogateescape")):
        f = meta.split(" ")
        if len(f) != 5 or f[4] not in (("A", "U") if ambient else ("A",)):
            raise RuntimeError(f"a listing against the empty tree gave {meta!r} for {path!r} ({where})")
        if f[4] == "U":
            raise RuntimeError(f"{path} is unmerged in the index, so the commit being made has no one version of it")
        entries[path] = (f[1], f[3])
    want = sorted({oid for mode, oid in entries.values() if _is_file_entry(mode)})
    blobs: dict[str, bytes] = {}
    if want:
        out = _git_bytes(repo_root, "cat-file", "--batch", stdin="".join(o + "\n" for o in want).encode("ascii"),
                         ambient=ambient)
        pos = 0
        for oid in want:
            nl = out.index(b"\n", pos)
            header = out[pos:nl].split()
            pos = nl + 1
            if len(header) != 3 or header[0].decode("ascii") != oid or header[1] != b"blob":
                raise RuntimeError(f"git cat-file --batch gave {b' '.join(header)!r} for object {oid} ({where})")
            size = int(header[2])
            blobs[oid] = out[pos:pos + size]
            pos += size + 1

    def text(path: str) -> str:
        """What the commit holds at `path`, symlinks followed; OSError where it holds no text."""
        at = path
        for _ in range(_SYMLINK_HOPS + 1):
            if at not in entries or not _is_file_entry(entries[at][0]):
                via = f" (the target of {path})" if at != path else ""
                raise OSError(f"{at} is not a file {where}{via}")
            mode, oid = entries[at]
            if mode != "120000":
                try:
                    return _universal_newlines(blobs[oid].decode("utf-8"))
                except UnicodeDecodeError as exc:
                    raise OSError(f"{at} is not UTF-8 {where}: {exc}") from exc
            target = blobs[oid].decode("utf-8", "surrogateescape")
            at = target if target.startswith("/") else posixpath.normpath(posixpath.join(posixpath.dirname(at), target))
        raise OSError(f"{path}: more than {_SYMLINK_HOPS} symlinks")

    try:
        readme = text(README_NAME)
    except OSError as exc:
        if README_NAME not in entries:
            print(f"adr-registry-check: error: {README_NAME} not found {where} "
                  f"({'the commit being made' if ambient else 'that commit'} has none)", file=sys.stderr)
        else:
            print(f"adr-registry-check: error: cannot read README {where}: {exc}", file=sys.stderr)
        return None
    paths = {repo_root / p: p for p in sorted(entries) if _ADR_PATH_RE.match(p) and _is_file_entry(entries[p][0])}
    return list(paths), lambda adr: text(paths[adr]), _parse_registered_ids(readme)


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
    read_text: Callable[[Path], str] | None = None,   # None = the disk: _SelfTest's fixtures only; the CLI passes _tree_view's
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
        read_text=read_text,
    )


# ---------------------------------------------------------------------------
# Main logic.
# ---------------------------------------------------------------------------

def _run_pre_commit(repo_root: Path = REPO_ROOT) -> int:
    """Run all invariants off the INDEX (bug-log #341): (a) (c) (d) on the commit being made, the
    decisions directory as the index holds it; (b) on the staged diff, the index against HEAD,
    which under `git commit --amend` is the commit being replaced (bug-log #349).  Returns exit
    code."""
    if os.environ.get("GITHUB_ACTIONS") == "true":
        print(
            "adr-registry-check: error: the staged mode reads the index, and a CI checkout "
            "leaves it equal to HEAD, so (b) cannot fail here (bug-log #335); run --ci",
            file=sys.stderr,
        )
        return 2
    try:
        tree = _tree_view(repo_root, None)
        if tree is None:
            return 2
        staged_adr_paths, _, readme_is_staged = _classify(_staged_changes(repo_root))
    except RuntimeError as exc:
        print(
            f"adr-registry-check: error: cannot read the staged index, so no invariant can be "
            f"checked: {exc}",
            file=sys.stderr,
        )
        return 2
    adr_files, read_text, registered_ids = tree

    drifts = _check_invariants(
        adr_files=adr_files,
        registered_ids=registered_ids,
        staged_adr_paths=staged_adr_paths,
        readme_is_staged=readme_is_staged,
        repo_root=repo_root,
        read_text=read_text,
    )
    if drifts:
        _emit_drift_table(drifts)
        print("adr-registry-check: read off the index, the commit being made: a change on disk "
              "that is not staged is not in it (bug-log #341)", file=sys.stderr)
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
    diff-tree), --raw -z, no rename detection, limited to the decisions directory.  A
    merge commit is counted, not checked.
    """
    rl = _git_ci(repo_root, "rev-list", "--reverse", "--no-merges", f"{mark}..HEAD")
    mg = _git_ci(repo_root, "rev-list", "--count", "--merges", f"{mark}..HEAD")
    if rl.returncode != 0 or mg.returncode != 0:
        raise RuntimeError(f"git rev-list failed: {(rl.stderr or mg.stderr).strip()}")
    shas = rl.stdout.split()
    if not shas:
        return [], int(mg.stdout.strip())
    dt = _git_ci(repo_root, "diff-tree", "--stdin", "--root", "-r", "--raw", "--no-abbrev",
                 "--no-renames", "--ignore-submodules=none", "-z", "--", ADR_DIR_NAME,
                 stdin="\n".join(shas) + "\n")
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
    (a symlink too), by the ONE rule, named through _ADR_PATH_RE.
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
                if m and _is_file_entry(mode.decode("ascii")):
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
    """(a) (c) (d) in HEAD's tree (bug-log #341); per commit in mark..HEAD: (b), and (a) and
    (d) in its own tree."""
    waivers = WAIVED_COMMITS if waivers is None else waivers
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
        tree = _tree_view(repo_root, head)   # (a) (c) (d) at HEAD: its tree, not the disk (bug-log #341)
        if tree is None:
            return 2
        adr_files, read_text, registered_ids = tree
        commits, merges = _commit_changes(repo_root, mark)
        snap = [sha for sha, _, _, _, touched_dir in commits if touched_dir]
        trees = _trees_at(repo_root, snap) if snap else {}
        known = _bug_log_ids(repo_root) if waivers else set()
    except RuntimeError as exc:
        print(f"{err} {exc}", file=sys.stderr)
        return 2

    drifts = _check_invariants(
        adr_files=adr_files, registered_ids=registered_ids,
        staged_adr_paths=None, readme_is_staged=False, repo_root=repo_root, read_text=read_text,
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
# 65 = the `test_` methods of both classes: _SelfTest's 7 and _ModeSelfTest's 58.
_SELF_TEST_FLOOR = 65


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

    def g(self, *a: str, env: dict[str, str] | None = None, root: Path | None = None,
          stdin: str | None = None) -> str:
        p = subprocess.run(
            ["git", "-C", str(root or self.root), *_PIN, *a], capture_output=True, text=True,
            env={**_clean_env(), **_FIXTURE_ENV, **(env or {})}, input=stdin,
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
        self.assertIn(f"(ci, {self.mark[:12]}..{self.head()[:12]}): PASS — 1 ADR files, "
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
        # Gone from disk only: HEAD's tree (--ci) and the index (the staged mode) still hold it
        # (bug-log #341).
        for name, run in (("ci", self.ci), ("staged", self.staged)):
            with self.subTest(mode=name, gone="disk"):
                rc, out, err = run()
                self.assertEqual(rc, 0, out + err)
                self.assertIn("PASS — 1 ADR files, 1 Registry rows", out)
        self.g("rm", "-q", "--cached", README_NAME)      # gone from the index too, not from HEAD
        rc, out, err = self.staged()
        self.assertEqual(rc, 2, out + err)
        self.assertIn("not found in the index", err)
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.g("commit", "-qm", "README gone")          # gone from HEAD
        self.mark = self.head()
        rc, out, err = self.ci()
        self.assertEqual(rc, 2, out + err)
        self.assertIn(f"not found at HEAD {self.mark[:12]}", err)

    def test_c08g_readme_unreadable_both_modes(self) -> None:
        (self.dir / "README.md").unlink()
        (self.dir / "README.md").mkdir()
        for name, run in (("ci", self.ci), ("staged", self.staged)):   # unreadable on disk only
            with self.subTest(mode=name, where="disk"):
                rc, out, err = run()
                self.assertEqual(rc, 0, out + err)
        (self.dir / "README.md").rmdir()
        (self.dir / "README.md").write_bytes(b"\xff\xfe not UTF-8\n")
        self.g("add", README_NAME)     # unreadable IN the index, not at HEAD
        rc, out, err = self.staged()
        self.assertEqual(rc, 2, out + err)
        self.assertIn("cannot read README in the index", err)
        self.assertEqual(self.ci()[0], 0)
        self.g("commit", "-qm", "README not UTF-8")     # unreadable AT HEAD
        self.mark = self.head()
        rc, out, err = self.ci()
        self.assertEqual(rc, 2, out + err)
        self.assertIn(f"cannot read README at HEAD {self.mark[:12]}", err)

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
        self.assertIn("(staged index): PASS — 1 ADR files, 1 Registry rows: (a) (c) (d) hold; "
                      "(b) no numbered ADR staged, so it did not apply", out)

    def test_c10b_staged_refuses_in_ci(self) -> None:
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "true"}):   # restored, not deleted
            rc, out, err = self.staged()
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
        self.assertIn("PASS — 2 ADR files, 2 Registry rows", out)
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
        self.assertIn(f"(ci, {self.mark[:12]}..{self.head()[:12]}): PASS — 2 ADR files, "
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
        with mock.patch.dict(os.environ, {"GIT_INDEX_FILE": str(alt)}):   # restored, not deleted
            rc, out, err = self.staged()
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
        with mock.patch.dict(os.environ, {"GIT_DIR": str(victim / ".git"), "GIT_INDEX_FILE": str(vidx)}):
            sha = self.commit("adr only", "0001-a.md")
            rc, out, err = self.ci()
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
        with self.assertRaises(RuntimeError):     # a --name-status entry is not a --raw one
            _classify([("M", f"{ADR_DIR_NAME}/0001-a.md")])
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
        with mock.patch.object(sys.modules[__name__], "_z_pairs", side_effect=real) as zp:
            rc, out, err = self.staged()
        self.assertEqual((rc, zp.call_count), (0, 2), "both staged reads go through the ONE parser (bug-log #341)")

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

    # --- c26-c35 the staged mode reads the COMMIT BEING MADE, not the disk (bug-log #341) ---
    def test_c26_unstaged_drift_is_not_in_the_commit(self) -> None:   # partner: c16, the same drift staged
        for name, make, _ in self._tree_drifts():
            with self.subTest(invariant=name):
                self.fresh(["0001"])
                make()                      # on disk only
                rc, out, err = self.staged()
                self.assertEqual(rc, 0, out + err)
                self.assertIn("(staged index): PASS — 1 ADR files, 1 Registry rows", out)

    def _staged_drift_then_disk_repair(self) -> list[tuple[str, Callable[[], None], str, int]]:
        def a() -> None:            # the #341 W2 shape: the row on disk only
            self.write_adr("0002")
            self.touch("README.md")
            self.g("add", "-A")
            self.write_readme(["0001", "0002"])
        def c() -> None:
            self.write_adr("0001", status="in-progress")
            self.touch("README.md")
            self.g("add", "-A")
            self.write_adr("0001")
        def d() -> None:
            self.write_readme(["0001", "0009"])
            self.g("add", "-A")
            self.write_adr("0009")
        # the last field: the ADR files and Registry rows once the repair is staged too
        return [("a", a, "(a) registry-row-missing", 2), ("c", c, "(c) status-out-of-enum", 1),
                ("d", d, "(d) decision-file-missing", 2)]

    def test_c27_a_drift_repaired_on_disk_only_is_in_the_commit(self) -> None:
        for name, make, invariant, _ in self._staged_drift_then_disk_repair():
            with self.subTest(invariant=name):
                self.fresh(["0001"])
                make()
                rc, out, err = self.staged()
                self.assertEqual(rc, 1, out + err)
                self.assertIn(invariant, err)
                self.assertIn("a change on disk that is not staged is not in it", err)

    def test_c28_the_repair_staged_too(self) -> None:                 # partner of c27
        for name, make, _, n in self._staged_drift_then_disk_repair():
            with self.subTest(invariant=name):
                self.fresh(["0001"])
                make()
                self.g("add", "-A")
                rc, out, err = self.staged()
                self.assertEqual(rc, 0, out + err)
                self.assertIn(f"(staged index): PASS — {n} ADR files, {n} Registry rows", out)
                self.assertNotIn("a change on disk that is not staged is not in it", out + err)

    def test_c29_the_pass_line_counts_the_index(self) -> None:        # partner: c28's (a), the same pair staged
        self.write_adr("0003")
        self.write_readme(["0001", "0003"])      # an ADR and its row, consistent, on disk only
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("(staged index): PASS — 1 ADR files, 1 Registry rows", out)

    def test_c30_index_reads_follow_git_index_file(self) -> None:
        alt = self.root / ".git" / "alt-index"
        alt.write_bytes((self.root / ".git" / "index").read_bytes())
        self.write_adr("0002")
        self.write_readme(["0001", "0002"])
        self.g("add", "-A", env={"GIT_INDEX_FILE": str(alt)})
        self.assertEqual(self.g("diff", "--cached", "--name-only"), "", "premise: .git/index is clean")
        with mock.patch.dict(os.environ, {"GIT_INDEX_FILE": str(alt)}):   # as `git commit -a` hands it over
            rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("(staged index): PASS — 2 ADR files, 2 Registry rows", out)
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("(staged index): PASS — 1 ADR files, 1 Registry rows", out)

    def test_c31_a_symlinked_adr_reads_its_target_in_the_index(self) -> None:
        def chain(n: int) -> list[tuple[str, str]]:   # 0001-a.md -> l2 -> ... -> l<n> -> body.txt: n links
            names = ["0001-a.md", *[f"l{i}" for i in range(2, n + 1)]]
            return list(zip(names, [*names[1:], "body.txt"]))
        # 40 and 41 are git's, not the subject's: git 2.50.1 resolves a chain of 40 links in a
        # tree and refuses 41 (cat-file --follow-symlinks, measured for bug-log #341).
        cases = [  # (label, links, the body's path, the body staged, rc, stderr says)
            ("the target on disk only", chain(1), "body.txt", False, 1, "is not a file in the index (the target of"),
            ("the target staged", chain(1), "body.txt", True, 0, None),
            ("a loop, both staged", [("0001-a.md", "loop.md"), ("loop.md", "0001-a.md")], None, False, 1, "symlinks"),
            ("40 links", chain(40), "body.txt", True, 0, None),
            ("41 links", chain(41), "body.txt", True, 1, "more than 40 symlinks"),
            ("a target outside the directory, staged", [("0001-a.md", "../outside.md")], "../outside.md", True, 1,
             "is not a file in the index (the target of"),
        ]
        for label, links, body, staged, want, says in cases:
            with self.subTest(case=label):
                self.fresh(["0001"])
                (self.dir / "0001-a.md").unlink()
                if body is not None:
                    (self.dir / body).write_text(_SelfTest._make_adr("0001"), encoding="utf-8")
                for name, target in links:
                    os.symlink(target, self.dir / name)
                self.g("add", *[f"{ADR_DIR_NAME}/{name}" for name, _ in links])
                self.stage("README.md")
                if staged:
                    self.g("add", posixpath.normpath(f"{ADR_DIR_NAME}/{body}"))
                rc, out, err = self.staged()
                self.assertEqual(rc, want, out + err)
                if says:
                    self.assertIn(says, err)

    def test_c32_an_unmerged_entry_is_exit_2(self) -> None:
        mode, oid, _ = self.g("ls-files", "-s", README_NAME).split("\t")[0].split(" ")
        self.g("update-index", "--index-info", stdin=(
            f"0 {'0' * 40}\t{README_NAME}\n{mode} {oid} 1\t{README_NAME}\n{mode} {oid} 2\t{README_NAME}\n"))
        rc, out, err = self.staged()
        self.assertEqual(rc, 2, out + err)
        self.assertIn("is unmerged in the index", err)
        self.g("add", README_NAME)     # resolved
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)

    def _submodule_cases(self, *, hiding: bool) -> None:
        cases = [  # (label, path, a gitlink, README touched, (staged rc, ci rc), a (b) row)
            ("a gitlink, no row, README touched", "0002-sub.md", True, True, (0, 0), False),
            ("a file, no row, README touched", "0002-sub.md", False, True, (1, 1), False),
            ("a gitlink, no row, README untouched", "0002-sub.md", True, False, (0, 0), False),
            ("an ADR swapped for a gitlink, README untouched", "0001-a.md", True, False, (1, 1), True),
        ]
        for label, name, gitlink, touch, want, b_row in cases:
            with self.subTest(case=label):
                self.fresh(["0001"])
                path = f"{ADR_DIR_NAME}/{name}"
                if hiding:
                    self.g("config", "diff.ignoreSubmodules", "all")
                    (self.root / ".gitmodules").write_text(
                        f'[submodule "s"]\n\tpath = {path}\n\turl = ./s\n\tignore = all\n', encoding="utf-8")
                    self.g("add", ".gitmodules")
                if gitlink:
                    self.g("update-index", "--add", "--cacheinfo", f"160000,{self.mark},{path}")
                else:
                    self.write_adr("0002", name=name)
                    self.g("add", path)
                if touch:
                    self.stage("README.md")
                st = self.staged()
                self.g("commit", "-qm", label)
                ci = self.ci()
                self.assertEqual((st[0], ci[0]), want, st[1] + st[2] + ci[1] + ci[2])
                self.assertEqual(("(b) updated-not-bumped" in st[2], "(b) updated-not-bumped" in ci[2]),
                                 (b_row, b_row), st[2] + ci[2])

    def test_c33_a_submodule_is_not_an_adr_file_in_either_mode(self) -> None:   # partner: c33b
        self._submodule_cases(hiding=False)

    def test_c33b_the_rule_not_the_config_leaves_a_submodule_out(self) -> None:
        # diff.ignoreSubmodules hides a gitlink from the index's listing and a .gitmodules
        # `ignore = all` from every listing; each read passes --ignore-submodules=none, so the
        # four outcomes are c33's and the ONE file rule, not the config, leaves a gitlink out
        # (bug-log #341).
        self._submodule_cases(hiding=True)

    def test_c34_an_intent_to_add_adr_is_not_in_the_commit(self) -> None:
        self.write_adr("0002")                                    # a draft with no row
        self.g("add", "-N", f"{ADR_DIR_NAME}/0002-a.md")          # `git commit` leaves it out
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)
        self.assertIn("(staged index): PASS — 1 ADR files, 1 Registry rows", out)
        self.g("add", f"{ADR_DIR_NAME}/0002-a.md")                # staged: now it is in the commit
        rc, out, err = self.staged()
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(a) registry-row-missing", err)

    def test_c35_an_index_entry_with_no_object_is_exit_2(self) -> None:
        path = f"{ADR_DIR_NAME}/0002-a.md"
        self.g("update-index", "--add", "--info-only", "--cacheinfo", f"100644,{'1' * 40},{path}")
        rc, out, err = self.staged()
        self.assertEqual(rc, 2, out + err)
        self.assertIn("cannot read the staged index", err)
        self.assertIn("missing", err)
        self.g("update-index", "--add", "--cacheinfo", f"100644,{self.g('rev-parse', 'HEAD^{tree}')},{path}")
        rc, out, err = self.staged()               # an object, but a tree, not a blob
        self.assertEqual(rc, 2, out + err)
        self.assertRegex(err, r"cannot read the staged index.*gave b'[0-9a-f]+ tree [0-9]+'")
        self.write_adr("0002")
        self.write_readme(["0001", "0002"])
        self.g("add", "-A")                                       # the object written: readable
        rc, out, err = self.staged()
        self.assertEqual(rc, 0, out + err)

    # --- c36/c37 --ci's (a) (c) (d) at HEAD read HEAD's tree: not the disk, not the index (bug-log #341) ---
    def test_c36_ci_a_drift_off_head_is_not_at_head(self) -> None:     # partner: c15, the same drifts committed
        for name, make, _ in self._tree_drifts():
            for where in ("disk", "index"):
                with self.subTest(invariant=name, where=where):
                    self.fresh(["0001"])
                    make()
                    if where == "index":
                        self.g("add", "-A")
                    rc, out, err = self.ci()
                    self.assertEqual(rc, 0, out + err)
                    self.assertIn(f"(ci, {self.mark[:12]}..{self.mark[:12]}): PASS — 1 ADR files, "
                                  "1 Registry rows", out)

    def test_c37_ci_a_drift_at_head_repaired_off_head(self) -> None:   # partner: c36
        for name, make, invariant, _ in self._staged_drift_then_disk_repair():
            for repair in ("disk", "index"):
                with self.subTest(invariant=name, repair=repair):
                    self.fresh(["0001"])
                    make()                                  # the drift staged, its repair on disk
                    self.g("commit", "-qm", f"drift {name}")
                    self.mark = self.head()                 # only the HEAD check can see it
                    if repair == "index":
                        self.g("add", "-A")
                    rc, out, err = self.ci()
                    self.assertEqual(rc, 1, out + err)
                    self.assertIn(invariant, err)

    # --- c38 a sparse index is read in full: the decisions directory is not one 040000 entry ---
    def test_c38_a_sparse_index_is_read_in_full(self) -> None:
        for drift in (False, True):
            with self.subTest(drift=drift):
                self.fresh(["0001"])
                if drift:                                   # in the commit: an ADR with no row
                    self.write_adr("0002")
                    self.touch("README.md")
                    self.g("add", "-A")
                    self.g("commit", "-qm", "an ADR with no row")
                (self.root / "other").mkdir()
                (self.root / "other" / "x.txt").write_text("outside the cone\n", encoding="utf-8")
                self.g("add", "other/x.txt")
                self.g("commit", "-qm", "a directory for the cone")
                self.g("sparse-checkout", "set", "--cone", "--sparse-index", "other")
                self.assertIn(f"040000 ", self.g("ls-files", "--sparse", "-s", "--", ADR_DIR_NAME.split("/")[0] + "/"),
                              "premise: the index holds a sparse-directory entry")
                self.assertFalse(self.dir.exists(), "premise: the decisions directory is not on disk")
                rc, out, err = self.staged()
                self.assertEqual(rc, 1 if drift else 0, out + err)
                if drift:
                    self.assertIn("(a) registry-row-missing", err)
                else:
                    self.assertIn("(staged index): PASS — 1 ADR files, 1 Registry rows", out)

    # --- c39 --ci reads (c) at HEAD, after the mark: per commit it reads only (b), (a) and (d) ---
    def test_c39_ci_a_status_drift_after_the_mark(self) -> None:   # the orchestrator's O1 gap
        self.write_adr("0001", status="in-progress")             # (c) only: the README changes too, for (b)
        self.touch("README.md")
        self.g("add", "-A")
        self.g("commit", "-qm", "a status out of the enum")
        self.assertNotEqual(self.head(), self.mark, "premise: the drift is after the mark")
        rc, out, err = self.ci()
        self.assertEqual(rc, 1, out + err)
        self.assertIn("(c) status-out-of-enum", err)
        self.assertIn("status: in-progress", err)
        for other in ("(a) ", "(b) ", "(d) "):
            self.assertNotIn(other, err)
        self.write_adr("0001")                                   # its repair, a later commit
        self.touch("README.md")
        self.g("add", "-A")
        self.g("commit", "-qm", "the status repaired")
        rc, out, err = self.ci()
        self.assertEqual(rc, 0, out + err)
        self.assertIn(f"(ci, {self.mark[:12]}..{self.head()[:12]}): PASS — 1 ADR files, 1 Registry rows", out)
        self.assertIn("2 commit(s) checked", out)

    # --- c40 a CRLF or CR-only ADR blob reads as the disk read gave it (universal newlines) ---
    def test_c40_crlf_and_cr_adr_blobs_parse_in_both_modes(self) -> None:
        for bogus in (False, True):
            with self.subTest(bogus=bogus):
                self.fresh(["0001"])
                ids = ["0001", "0002"] + (["0003"] if bogus else [])
                self.write_readme(ids)
                ends = {"0001": "\r\n", "0002": "\r", "0003": "\r\n"}
                for num in ids:
                    text = _SelfTest._make_adr(num, "bogus" if num == "0003" else "accepted")
                    raw = text.replace("\n", ends[num]).encode("utf-8")
                    (self.dir / f"{num}-a.md").write_bytes(raw)
                    self.g("add", f"{ADR_DIR_NAME}/{num}-a.md")
                    self.assertEqual(int(self.g("cat-file", "-s", f":{ADR_DIR_NAME}/{num}-a.md")), len(raw),
                                     "premise: the blob holds the bytes written, its line ends unconverted")
                self.g("add", f"{ADR_DIR_NAME}/README.md")
                for mode in ("staged", "ci"):
                    if mode == "ci":
                        self.g("commit", "-qm", "ADRs with CRLF and CR line ends")
                    rc, out, err = self.staged() if mode == "staged" else self.ci()
                    with self.subTest(mode=mode):
                        if bogus:                        # read, not skipped: the status is parsed
                            self.assertEqual(rc, 1, out + err)
                            self.assertEqual(err.count("(c) status-out-of-enum"), 1, err)
                            self.assertIn("0003-a.md", err)
                            self.assertIn("status: bogus", err)
                        else:
                            self.assertEqual(rc, 0, out + err)
                            self.assertIn("PASS — 2 ADR files, 2 Registry rows", out)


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
    read_text: Callable[[Path], str] | None = None,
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
            text = adr_path.read_text(encoding="utf-8") if read_text is None else read_text(adr_path)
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
    repository cannot discover one above it.  PATH gets git's exec-path first, as a hook
    gets it from git: the same git, minus macOS's /usr/bin/git shim on each of the run's
    ~1,300 git starts (bug-log #341: 35-39 s run alone without it, 15 s with it).
    """
    saved = dict(os.environ)
    try:
        for key in [k for k in os.environ if k.startswith("GIT_") or k == "GITHUB_ACTIONS"]:
            del os.environ[key]
        os.environ["GIT_CEILING_DIRECTORIES"] = str(Path(tempfile.gettempdir()).resolve())
        try:
            exec_path = subprocess.run(["git", "--exec-path"], capture_output=True, text=True).stdout.strip()
        except OSError:
            exec_path = ""
        if exec_path and shutil.which("git", path=exec_path):
            os.environ["PATH"] = exec_path + os.pathsep + os.environ.get("PATH", "")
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
            "Pre-commit hook mode (default): all four invariants off the index via "
            "`git diff --cached` (bug-log #341): (a) (c) (d) on the commit being made; "
            "(b) on the index against HEAD, which under `git commit --amend` is the "
            "commit being replaced (bug-log #349).  No-arg invocation also uses this mode."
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
            "CI mode: (a) (c) (d) in HEAD's tree (bug-log #341), and every non-merge "
            "commit in ENFORCED_FROM..HEAD, one commit at a time: (b), and (a) and (d) "
            "in the tree of each commit that touches the decisions directory (bug-log #335)."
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
