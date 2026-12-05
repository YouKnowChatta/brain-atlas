---
type: system
tags: [hardware, containers]
updated: 2026-11-21
aliases: [mini-pc]
---

# nimbus

Mini PC that runs every container. Quiet enough for the bookshelf.

- Address `10.0.0.11`. `4` cores, `32 GB` RAM, `1 TB` NVMe.
- Runs the stacks in [[containers]]: [[media-server]], recipes, dashboard, monitoring.
- Container data stays on the local NVMe. Media and photos come over NFS from [[atlas]].
- Caddy terminates TLS with certificates from [[certificates|the internal CA]].
- Volumes are copied nightly at `03:30` to `/tank/backups/nimbus/` on atlas.
- Draws `9 W` idle, about `24 W` while transcoding.
