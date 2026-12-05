---
type: system
tags: [network, tls]
updated: 2026-11-11
aliases: [tls]
---

# Certificates

How internal TLS works and when each part expires.

- Root CA made with `step` in `2025`, valid `10` years. Its key is offline on a USB stick in the drawer.
- Intermediate on [[nimbus]], valid `5` years, expires `2030-04`.
- Leaf certificates last `30` days and renew themselves through Caddy.
- The root is installed on quill, both phones and the wall tablet.
- Why not public certificates: [[decisions/internal-ca]].
