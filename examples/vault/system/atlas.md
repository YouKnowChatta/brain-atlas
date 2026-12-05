---
type: system
tags: [storage, hardware]
updated: 2026-12-02
aliases: [nas]
review: 90
verify: ssh atlas zpool status -x
---

# atlas

The NAS. Everything that matters ends up here first.

- Address `10.0.0.10`. Debian `13`, ZFS from the distro packages.
- Pool `tank`: two mirrored pairs, see [[decisions/mirror-not-raidz]].
- Shares: `/tank/photos` for [[photo-archive]], `/tank/media` for [[media-server]], `/tank/backups` for the rest.
- Snapshots every hour, kept `48`. Daily kept `30`, monthly kept `12`.
- The nightly snapshot of `tank/photos` is what [[offsite-backup]] uploads.
- On the [[ups]]. Shuts down after `5` min on battery.

## Disks

- Mirror A: two `8 TB` disks from `2021`, `41200` power-on hours.
- Mirror B: two `12 TB` disks from `2024`.
- Mirror A goes first. Plan in [[retire-old-nas]].

## Restore

- One file: browse `.zfs/snapshot/` on the share and copy it out.
- Whole dataset: `zfs rollback`, but only after a fresh snapshot of the broken state.
