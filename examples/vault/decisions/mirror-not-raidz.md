---
type: decision
tags: [storage]
updated: 2026-10-21
---

Why the NAS pool is two mirrors and not one RAIDZ2 vdev.

- Decided `2024-02`, when the `12 TB` pair arrived.
- Mirrors grow two disks at a time. RAIDZ2 wants four new disks at once.
- A mirror resilver reads one disk. A RAIDZ resilver reads all of them.
- Cost: `50 %` usable instead of about `67 %`. Fine at this size.
- Applies to [[atlas]]. Replacement plan in [[retire-old-nas]].
