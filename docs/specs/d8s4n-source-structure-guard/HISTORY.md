# Source Structure Guard History

## 2026-12-07

- Split the four remaining oversized Web sources below the failure limit: the device runtime provider into store, session, local-USB request, transport dispatch, polling, and command hooks; the runtime support module into power-lock owner, local-USB, JSONL, and transport-selection modules; the domain hardware console test suite into per-area test files; and the end-to-end app spec into per-surface spec files.
- Restored a green `Source length guard` on `main`, so the job no longer reports an unstable result on every pull request.

## 2026-06-02

- Added a repository-level source length guard to prevent new oversized hand-written source files.
- Split the current oversized source files while preserving behavior.
- Kept generated dashboard font data exempt from manual file-size limits.
