# SyncSpeaker WebSocket Relay (`ws://` / `wss://` on port 443)

A self-hostable relay server for strict college, hostel, and office Wi-Fi networks that block peer-to-peer LAN traffic and high ephemeral ports (`bore.pub`).

Both host and joined speakers connect **outbound** over standard HTTPS/WebSocket (`wss://your-relay.example.com`), and when session encryption is enabled, the relay only sees opaque `X25519 + ChaCha20-Poly1305` frames.

## Run Locally

```bash
PORT=8080 cargo run -p syncspeaker-relay
```

Then enter `ws://127.0.0.1:8080` in **Audio & network options → Custom WSS relay URL** on both the host and joining device.

## Deploy Behind HTTPS (`wss://` on port 443)

- **Fly.io / Railway / Render:** Deploy the included `Dockerfile` (it honors `PORT=8080` automatically). Your platform terminates TLS on port `443` and gives you a `wss://<app>.fly.dev` / `wss://<app>.up.railway.app` URL.
- **Any VPS with Caddy:**
  ```caddyfile
  relay.yourdomain.com {
      reverse_proxy 127.0.0.1:8080
  }
  ```

## Community Playlists Database (Neon Free Postgres)

Saved playlists stay local on each listener's device (no account required). To make the **Community** tab permanently persistent across Render spin-downs and redeploys:

1. Create a free project at [neon.tech](https://neon.tech) (**512 MB free forever**, ~100,000+ playlists).
2. Copy your Postgres connection string (`postgresql://...`).
3. On your relay host (e.g., Render → Environment), add:
   - `DATABASE_URL` = your Neon connection string
4. Redeploy — the relay automatically creates the `community_playlists` table on startup and reports `"storage": "postgres"` in `GET /api/playlists`.

When `DATABASE_URL` is not set (local dev), the relay falls back to `community_playlists.json`.

> **Note:** Unison does not hardcode any database credentials in the desktop app. Only the relay server holds `DATABASE_URL`.
