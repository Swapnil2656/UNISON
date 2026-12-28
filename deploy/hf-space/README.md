---
title: SyncSpeaker Relay
emoji: 🔊
colorFrom: blue
colorTo: indigo
sdk: docker
app_port: 7860
pinned: false
---

Self-hosted WebSocket (`wss://` on port 443) relay for [SyncSpeaker](https://github.com/Swapnil2656/SyncSpeaker).

- Health check: `GET /` (or `/health`) → `200 OK`
- Host socket: `wss://<space-host>/host/<code>`
- Client socket: `wss://<space-host>/join/<code>`

When session encryption is enabled in SyncSpeaker, this relay only forwards opaque encrypted frames.
