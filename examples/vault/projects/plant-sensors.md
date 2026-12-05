---
type: project
tags: [sensors]
updated: 2026-11-27
---

Answers: which plants have sensors and what the numbers mean.

- Four capacitive soil sensors on ESP32 boards, `10.0.0.30` to `10.0.0.33`.
- Each wakes every `15` min, publishes to MQTT on [[pantry]], and sleeps again.
- Two AA cells last about `5` months.
- Raw `2900` is dry air, `1300` is a glass of water. Water the plant below `2300`.
- Shown on the [[dashboard]]. No cloud, same rule as [[local-only-sensors]].
- Cases printed on the [[printer]].
