---
type: system
tags: [containers, alerts]
updated: 2026-11-15
---

What watches the lab and where the alerts go.

- Uptime checks every `60` s from [[nimbus]]: atlas, kettle, pantry, lantern.
- Disk alerts: pool above `80 %`, any SMART error, any scrub error.
- Alerts mail `lab-alerts@example.com` and push to my phone.
- The weather station gets a check for no reading in `10` min, see [[weather-station#Wiring]].
- The Grafana board is the second tab on the [[dashboard]].
- Quiet hours `23:00` to `07:00`, except disk alerts.
