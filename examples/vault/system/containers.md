---
type: system
tags: [containers]
updated: 2026-11-21
---

Answers: which compose stacks run on nimbus and where their files are.

- One folder per stack under `/srv/stacks/` on [[nimbus]]. Rule: [[decisions/one-compose-file-per-stack]].
- `media/`: [[media-server]].
- `recipes/`: [[recipe-box]].
- `dash/`: [[dashboard]] and its MQTT bridge.
- `watch/`: [[monitoring]].
- `proxy/`: Caddy on ports `80` and `443`, certificates from [[certificates]].
- Update with `docker compose pull && docker compose up -d`, one stack at a time. See [[one-change-at-a-time]].
