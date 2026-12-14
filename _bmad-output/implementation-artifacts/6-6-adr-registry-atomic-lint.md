# Story 6.6: adr-registry-atomic-lint

Status: done

<!-- Retro-generated 2026-07-25 (BMAD migration Phase 2, plan: docs/dev-notes/bmad-migration-plan-2026-07-24.md).
     spec/ remains authoritative until the Phase 5b cutover; this story is the BMAD-native registry entry. -->

## Story

As the operator of the Honest Advisor,
I want the ADR-registry atomicity lint (sibling pre-commit guard),
so that the gates, ledgers, and process infrastructure keep the repo honest without manual vigilance.

## Acceptance Criteria

1. **Given** the repo history at `adr-registry-atomic-lint`'s landing commits (`git log -- spec/v1/adr-registry-atomic-lint`), **when** the recorded verification for `adr-registry-atomic-lint` is replayed (tests, reports under `evidence/v1/adr-registry-atomic-lint/reports/` where present, render proofs where UI-facing), **then** the shipped behaviour holds: the ADR-registry atomicity lint (sibling pre-commit guard).
2. The standing floor holds: `verify_anchors` 119/119; `python3 scripts/spec_lint.py` PASS.

## Tasks / Subtasks

- [x] `adr-registry-atomic-lint` 0.1.0 - the base feature (shipped)

## Dev Notes

- Source feature folder: `spec/v1/adr-registry-atomic-lint/` - frontmatter status **`shipped`** (verbatim), version `0.1.0`, updated `2026-06-17`.
- Status mapping: `shipped` -> `done` (Phase-2 retro convention: shipped->done; retired/deprecated->retired; presenter/tester/dev-done->review; arch-done->ready-for-dev; candidate/draft/reserved->backlog; honest, never promoted).
- CHANGELOG index: CHANGELOG § Tooling & process.
- Provenance: `git log -- spec/v1/adr-registry-atomic-lint` (full narrative); reports under `evidence/v1/adr-registry-atomic-lint/reports/` where present (anchored report bodies are byte-immutable - ADR-0038 §D6).
- 2026-12-14, bug-log `#335`: `--ci` implemented and R2.3 (silent success) superseded. The record is in
  `_bmad-output/planning-artifacts/architecture/decisions/README.md` § Changelog (2026-12-14);
  Q-ADR-WHEN's ruling is in `git show 79721ced^:spec/adr-registry-atomic-lint/feature.md` § Q-ADR-WHEN.

### References

- Trace: `REQ-ADR-REGISTRY-ATOMIC-LINT-001` (state=`shipped`)
- Epic: `_bmad-output/planning-artifacts/epics.md` § Epic 6 (Remediation, Infra & Governance (P0-P8, lints, BMAD migration))

## Dev Agent Record

### Agent Model Used

Historical stub - implementation predates BMAD story tracking; see git history via the provenance pointer above.

### Debug Log References

### Completion Notes List

### File List
