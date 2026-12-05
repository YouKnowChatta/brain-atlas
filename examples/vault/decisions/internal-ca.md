---
type: decision
tags: [network, tls]
updated: 2026-11-11
---

Why the lab uses its own certificate authority and not public certificates.

- Decided `2025-01`. Public certificates need a public DNS name, or a DNS API token inside the lab.
- `home.arpa` names stay private and never show up in certificate logs.
- Cost: the root has to be installed on every device. Five so far.
- Setup and expiry dates in [[certificates]].
- Fits [[boring-tech]]: one `step` command a year.
