---
type: project
tags: [backups, storage]
updated: 2026-12-03
verify: restic -r sftp:offsite:/srv/restic snapshots --latest 1
---

# Off-site backup

A copy of the photos and documents outside the house, in case the house is the problem.

- Tool: restic, see [[decisions/restic-for-offsite]].
- Target: a small box at a friend's place, reached over SFTP on port `2222`.
- Source: the nightly snapshot of `tank/photos` and `tank/documents` on [[atlas]].
- First full upload: `412 GB`, finished `2026-12-02`, took `5 d 7 h` on a `10 Mbit` uplink.
- Nightly increments since then, about `200 MB` each.
- Repo password in the password manager and on paper in the fire box.
- Not trusted until restored: [[restore-before-trust]]. Test dates in [[backups#Restore test]].
