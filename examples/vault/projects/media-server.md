---
type: project
tags: [containers, media]
updated: 2026-11-06
---

Answers: how films and music get from the NAS to the TV.

- Jellyfin in the `media/` stack on [[nimbus]], port `8096`.
- Library is read only over NFS from [[atlas]]: `/tank/media/films` and `/tank/media/music`.
- Hardware transcoding on the iGPU. One `4K` stream down to `1080p` costs about `15 %` CPU.
- The TV app talks to `https://media.home.arpa`. Certificate from the internal CA.
- Not exposed outside. Away from home it goes through [[remote-access]].
