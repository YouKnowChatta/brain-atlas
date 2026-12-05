---
type: decision
tags: [sensors, privacy]
updated: 2026-11-10
---

Why no sensor in the house talks to a cloud service.

- Decided `2025-09`, when a plug vendor shut its servers and the plugs stopped working.
- Every sensor speaks MQTT to [[pantry]]. Nothing needs the internet to work.
- The router blocks outbound traffic from `10.0.0.30` to `10.0.0.39`.
- Applies to [[weather-station]] and [[plant-sensors]].
- Comes from [[principles/local-first]].
