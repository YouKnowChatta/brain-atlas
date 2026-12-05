---
type: project
tags: [keyboard, hardware]
updated: 2026-11-30
---

Where the split keyboard build stands and what is still missing.

- `36` keys, `18` a side, column stagger. Case printed on the [[printer]].
- Low-profile switches, see [[choc-switches]].
- One RP2040 board per half, TRRS cable between them.
- Firmware is QMK. Layers in [[keymap]].
- Left half: soldered, flashed, works.
- Right half: waiting on the second controller, ordered `2026-11-26`.
- Diodes `1N4148`, `36` of them, through-hole. Do not reverse the last row again.
