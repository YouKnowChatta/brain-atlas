---
type: system
tags: [hardware, sensors]
updated: 2026-11-29
---

What runs on the Raspberry Pi in the pantry, and why it lives there.

- Pi 4 with `4 GB`, booting from a `128 GB` USB SSD. Address `10.0.0.21`.
- Sits against the outside wall, so the `433 MHz` receiver hears the [[weather-station]] mast.
- Runs [[dns]] for the whole house.
- Runs the MQTT broker on port `1883` for [[plant-sensors]] and the weather station.
- Pushes readings to [[nimbus]] every `60` s for the dashboard.
- The SD card died once in `2025`. Since then: SSD only, and a weekly image to atlas.
