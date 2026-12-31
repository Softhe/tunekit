# Status

Updated 2026-12-25.

## Done
- Audit findings TK-01…TK-12 fixed, base `a8f5415`. PR #19 (https://github.com/Softhe/tunekit/pull/19).
- `cargo test` (63), `cargo clippy -D warnings` (Windows and Linux targets), `cargo fmt --check` pass.
- VM tests on LTSC 2024 (26100.1742) and LTSC 2021 (19044.1288, PowerShell 5.1). Evidence and full results:
  `C:\Users\Administrator\TestEvidence\tunekit-2026-12-16-audit-fixes\RESULTS.md`.
  The restore fixes (TK-01, 03, 05, 06, 07, 11) pass on both. Both VMs reverted to "Clean install + SSH + Tools".

## Follow-up after VM testing
- Registry files skip absent keys. Batch restores retain full value rollback for those keys.
- Interrupts and Process priorities show per-entry diagnostics and keep other entries editable.
- Priority removal preserves unrelated data and hides foreign-only entries on reload.
- Toast deadlines use monotonic time. Save dialogs are owned by the TuneKit window.
- Interactive Explorer batch launches wait for a key when detected.
- Local build, 62 tests, strict Clippy and formatting passed. Simulated batch exits were 0 and 1.
- Follow-up binary (`0e88cc4c…`) VM-tested 2026-12-16 on LTSC 2024 (full) and LTSC 2021 (subset): all checks pass.
  Results: `C:\Users\Administrator\TestEvidence\tunekit-2026-12-16-followup\RESULTS.md`.
  The one-off Windows 10 Save hang did not recur. Both VMs reverted afterwards.

## PR review fixes (2026-12-18)
- Greptile P2: the demo backend (non-Windows builds) now keeps writes in memory, so demo exports include edits.
- Greptile P2: Interrupts read errors name the registry key (affinity or MSI), e.g. on access denied.
- Covered by unit tests and clippy; not VM-tested (error text only on Windows; demo backend is not in the Windows app).

## Released
- PR #19 merged to `main` 2026-12-18 (`99c4c04`). Released as 0.3.1 (version bump PR, tag `v0.3.1`, built by the release workflow).

## Audit 2026-12-25, group 1: correct settings (in review)
- Program DPI labels were swapped; the mapping was checked against the values the Windows Properties dialog writes.
- Turning a graphics fix on again backs up a value changed outside TuneKit, so turning it off restores that value.
- CPU scheduling edits a draft with Apply and Cancel, refuses to reserve every CPU, and shows an unreadable mask on its own.
- Overview says "Not applied" instead of "Windows default".
- Verified: 68 tests (one on temporary HKCU keys), Clippy on both targets, release build driven on the build PC.
- Pending: Apply on CPU scheduling in a VM. Wiki pages Overview, Compatibility and CPU-scheduling after release.
- Next: group 2 dialogs and editing, group 3 AMD and system tools, group 4 CI and hardening.

## Not done
No real-hardware or non-English Windows test. Release `.exe` is unsigned (SignPath not set up).
