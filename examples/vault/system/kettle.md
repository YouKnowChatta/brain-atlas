---
type: system
tags: [network, hardware]
updated: 2026-10-24
aliases: [router]
---

# kettle

The router. Small fanless box with four `2.5 GbE` ports.

- Address `10.0.0.1`, web UI on `https://kettle.home.arpa:8443`.
- WAN on port `1`, LAN on port `2`. Ports `3` and `4` unused.
- Firewall: default deny inbound. The only open port is `51820/udp` for [[remote-access]].
- Hands out [[pantry]] as DNS through the DHCP option. Port `53` is not redirected.
- Config export goes weekly to atlas at `/tank/backups/kettle/`.
- Why no port forwards: [[wireguard-not-port-forwards]].
