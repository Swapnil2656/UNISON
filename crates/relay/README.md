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

> **Note:** SyncSpeaker does not hardcode a third-party public WSS relay. Deploy your own endpoint above (or use your own VPS/cloud free tier) and paste its `wss://` URL into the app.
