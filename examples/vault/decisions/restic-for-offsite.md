---
type: decision
tags: [backups]
updated: 2026-12-02
sources: [https://example.com/restic-notes]
---

Answers: why restic and not ZFS send for the off-site copy.

- The friend's box runs ext4, so `zfs send` would need a file-backed pool there. Messy.
- restic encrypts on my side. The friend never sees the data.
- Dedup handles the photo folder well: a second full run of `412 GB` added `1.1 GB`.
- Same tool on [[quill]], so one set of commands to remember.
- Used by [[offsite-backup]], with `restic check --read-data-subset=5%` weekly.
