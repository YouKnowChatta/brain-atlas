---
type: decision
tags: [storage, hardware]
updated: 2026-11-27
---

# Retire mirror A

The two oldest disks in [[atlas]] come out before they fail, not after.

- Trigger: both passed `40000` power-on hours, see [[atlas#Disks]].
- Replace them with two `16 TB` disks. One at a time: resilver, then the next.
- Expected resilver time `14 h` each at the current fill.
- The old disks get wiped and become cold spares for [[backups]].
- Do it after the [[offsite-backup]] restore test passes, not before.
