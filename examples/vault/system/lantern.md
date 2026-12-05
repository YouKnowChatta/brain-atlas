---
type: system
tags: [hardware, printing]
updated: 2026-11-08
---

Answers: what the Pi next to the 3D printer does and how to reach it.

- Pi 3 B+ at `10.0.0.22`, on the shelf above the [[printer]].
- Runs Klipper and its web UI on port `80`.
- USB camera on `/dev/video0`, `1280x720` at `15` fps.
- Print files come from [[quill]] through the web UI. No SD card shuffling.
- Powered from the printer supply through a `5 V` buck converter, so it boots with the printer.
