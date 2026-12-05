---
type: system
tags: [network]
updated: 2026-11-18
aliases: [lan]
---

# Network

Answers: how the house network is laid out and which address is which.

- One flat LAN, `10.0.0.0/24`. Router is [[kettle]] at `10.0.0.1`.
- DHCP pool `10.0.0.100` to `10.0.0.199`. Everything below `.100` is a static lease.
- `.200` to `.209` are [[remote-access|WireGuard peers]].
- Public address from the ISP: `203.0.113.47`. Changes about twice a year.
- DNS for the whole LAN is [[dns]] on [[pantry]].
- Switch is an unmanaged 8-port under the stairs. Port map on the lab rack page.

## Static leases

- `10.0.0.1` kettle, router.
- `10.0.0.10` [[atlas]], NAS.
- `10.0.0.11` [[nimbus]], containers.
- `10.0.0.21` pantry, DNS and weather.
- `10.0.0.22` lantern, printer.
- `10.0.0.30` to `10.0.0.39` sensors.
