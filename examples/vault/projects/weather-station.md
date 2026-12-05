---
type: project
tags: [sensors, outdoors]
updated: 2026-12-03
aliases: [weather]
---

# Weather station

A mast on the garage roof that reports wind, rain and temperature to the [[pantry]] Pi.

- Sensors: cup anemometer, wind vane, tipping-bucket rain gauge at `0.28 mm` per tip, SHT31 in a printed shield.
- Radio: `433 MHz` to pantry, one packet every `16` s.
- Data: MQTT topic `weather/garage/#`, stored on [[nimbus]], drawn on the [[dashboard]].
- Shield and mast clamps are printed on the [[printer]] in PETG, see [[petg-outdoors]].
- Stays local by design: [[local-only-sensors]].

## Wiring

- Anemometer reed switch to GPIO `17`, pull-up `10 kΩ`.
- Rain gauge to GPIO `27`.
- Known bug: wind reads `0.0` above `40 km/h`. Probably contact bounce. Try a `100 nF` capacitor.

## Log

- `2026-11-14`: mast up, `3.2 m` above the roof.
- `2026-12-03`: rain gauge checked against a measuring jug, off by `4 %`.
