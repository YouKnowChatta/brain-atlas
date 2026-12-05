---
type: system
tags: [network]
updated: 2026-11-03
aliases: [pihole]
---

Answers: how names resolve at home and where to add a new one.

- Pi-hole on [[pantry]] at `10.0.0.21`, port `53`.
- Upstream: two public resolvers over DNS-over-TLS.
- Local zone `home.arpa`. Add a host in `/etc/pihole/custom.list`, then `pihole restartdns`.
- Every static lease in [[network]] has a matching name.
- If pantry is down, [[kettle]] falls back to the ISP resolver after `5` s.
- Blocklists update on Sunday at `04:00`.
