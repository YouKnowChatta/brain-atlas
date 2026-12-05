---
type: system
tags: [storage, backups]
updated: 2026-12-01
review: 30
---

# Backups

Answers: what gets copied where, and how I know it worked.

- Local: every machine copies to [[atlas]]. [[nimbus]] nightly at `03:30`, quill nightly at `01:00`, pantry weekly.
- Snapshots on atlas cover my own mistakes. Schedule on the atlas page.
- Off site: [[offsite-backup]], restic to a friend's box. Why restic: [[restic-for-offsite]].
- The kettle config export lands in `/tank/backups/kettle/` weekly.
- The rule I keep breaking: [[principles/restore-before-trust]].

## Restore test

- Monthly, first Saturday. Pick three random files from `restic ls latest`.
- Restore to `/tmp/restore-test/` and compare with `sha256sum`.
- Log the result here.
- `2026-11-01`: 3 of 3 match.
- `2026-12-01`: 3 of 3 match, took `11` min.
