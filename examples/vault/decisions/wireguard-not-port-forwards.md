---
type: decision
tags: [network, vpn]
updated: 2026-10-30
---

# WireGuard instead of port forwards

- Decided `2025-05`, after the router log showed `3000` login attempts a day on the old forwarded SSH port.
- One UDP port open on [[kettle]]. Nothing answers without a key.
- Every service stays LAN-only and is reached through [[remote-access]].
- Cost: guests cannot reach the [[media-server]]. Acceptable.
- Revisit if a second person needs regular access.
