---
type: project
tags: [storage, photos]
updated: 2026-11-19
---

# Photo archive

Every photo since `2009` in one place, sorted by year and month.

- Lives on the [[nas]] in `/tank/photos/YYYY/MM/`.
- Phone uploads land in `/tank/photos/inbox/`. A script sorts them nightly by EXIF date.
- About `310 GB` in `86000` files, growing `25 GB` a year.
- The one dataset that has to survive a house fire: [[offsite-backup]].
- Duplicates found by hash with `rmlint`, reviewed by hand. Last pass `2026-11-19`: `1412` removed.
