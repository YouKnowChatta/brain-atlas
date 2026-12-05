---
type: project
tags: [sensors, web, containers]
updated: 2026-11-22
---

What the wall tablet in the hall shows, and where each number comes from.

- Old `10"` tablet in kiosk mode, opens `https://dash.home.arpa` on [[nimbus]].
- Tab 1: weather from the [[weather-station]], soil moisture from [[plant-sensors]].
- Tab 2: the [[monitoring]] board, red tiles only.
- Data path: sensors to MQTT on pantry, a bridge to the time-series store on nimbus, then the page.
- Refreshes every `30` s. The screen dims at `22:00`.
- Trusts the internal root, see the certificates page.
