---
type: decision
tags: [containers]
updated: 2026-11-02
---

# One compose file per stack

- Decided `2026-03`, after one big file took down every service during an update.
- Each stack in [[containers]] has its own folder, `.env` and compose file.
- Updates go stack by stack, per [[one-change-at-a-time]].
- Shared things, the proxy network and the certificates, are external. Nothing is copied.
- Cost: some repeated lines. Fine.
