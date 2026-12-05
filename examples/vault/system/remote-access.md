---
type: system
tags: [network, vpn]
updated: 2026-10-30
aliases: [wireguard, vpn]
---

# Remote access

WireGuard on [[kettle]], port `51820/udp`.

- Peers: phone `10.0.0.201`, [[quill]] `10.0.0.202`, spare slot `.203`.
- Split tunnel: only `10.0.0.0/24` goes through it.
- DNS over the tunnel points at [[dns]], so `home.arpa` names work away from home.
- Keys rotated `2026-06`. Next rotation `2027-06`.
- Decision: [[wireguard-not-port-forwards]].
