//! Tiny loopback HTTP server (`http://127.0.0.1:43822/player`) that hosts
//! YouTube's official IFrame Player API on a real HTTP origin.
//!
//! Why: macOS WKWebView runs Tauri's main UI from `tauri://localhost`, which
//! does not send an HTTP `Referer` header. YouTube rejects referer-less embeds
//! with **Error 153 ("Video player configuration error")**. Serving the embed
//! wrapper from `127.0.0.1` provides a valid HTTP `Referer` while keeping the
//! main app and Tauri IPC untouched on `tauri://localhost`.

use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const YT_EMBED_PORT: u16 = 43822;
static STARTED: AtomicBool = AtomicBool::new(false);

const PLAYER_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="referrer" content="strict-origin-when-cross-origin" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <style>
    html, body, #player {
      margin: 0;
      padding: 0;
      width: 100%;
      height: 100%;
      background: #000;
      overflow: hidden;
    }
    iframe {
      border: 0;
      width: 100%;
      height: 100%;
    }
  </style>
</head>
<body>
  <div id="player"></div>
  <script>
    (function () {
      var params = new URLSearchParams(window.location.search);
      var initialId = params.get("v") || "";
      var validId = function (id) { return /^[A-Za-z0-9_-]{11}$/.test(id || ""); };
      var player = null;
      var ready = false;
      var pendingId = validId(initialId) ? initialId : null;
      var timer = null;

      function post(msg) {
        try { window.parent.postMessage(msg, "*"); } catch (_) {}
      }

      function startPolling() {
        if (timer) return;
        timer = setInterval(function () {
          if (!player || !ready) return;
          try {
            var cur = player.getCurrentTime();
            var dur = player.getDuration();
            var st = player.getPlayerState();
            post({
              type: "time",
              positionMs: Number.isFinite(cur) ? Math.max(0, Math.round(cur * 1000)) : 0,
              durationMs: Number.isFinite(dur) ? Math.max(0, Math.round(dur * 1000)) : 0,
              playing: st === 1 || st === 3
            });
          } catch (_) {}
        }, 400);
      }

      function createPlayer() {
        if (!window.YT || !window.YT.Player || player) return;
        var opts = {
          width: "100%",
          height: "100%",
          host: "https://www.youtube.com",
          playerVars: {
            autoplay: 1,
            playsinline: 1,
            rel: 0,
            modestbranding: 1,
            controls: 1,
            origin: window.location.origin
          },
          events: {
            onReady: function () {
              ready = true;
              post({ type: "ready" });
              startPolling();
              if (pendingId) {
                var id = pendingId;
                pendingId = null;
                try {
                  player.loadVideoById(id);
                  player.playVideo();
                } catch (_) {}
              }
            },
            onStateChange: function (e) {
              post({ type: "state", data: e.data });
            },
            onError: function (e) {
              post({ type: "error", code: e.data });
            }
          }
        };
        if (validId(initialId)) {
          opts.videoId = initialId;
          pendingId = null;
        }
        player = new window.YT.Player("player", opts);
      }

      window.onYouTubeIframeAPIReady = createPlayer;
      var s = document.createElement("script");
      s.src = "https://www.youtube.com/iframe_api";
      s.async = true;
      s.onerror = function () { post({ type: "error", code: -1 }); };
      document.head.appendChild(s);

      window.addEventListener("message", function (ev) {
        var msg = ev.data;
        if (!msg || typeof msg !== "object") return;
        if (msg.type === "load" && validId(msg.videoId)) {
          if (player && ready) {
            try {
              player.loadVideoById(msg.videoId);
              player.playVideo();
            } catch (_) {}
          } else {
            pendingId = msg.videoId;
          }
        } else if (msg.type === "toggle" && player && ready) {
          try {
            var st = player.getPlayerState();
            if (st === 1 || st === 3) player.pauseVideo();
            else player.playVideo();
          } catch (_) {}
        } else if (msg.type === "pause" && player && ready) {
          try { player.pauseVideo(); } catch (_) {}
        } else if (msg.type === "play" && player && ready) {
          try { player.playVideo(); } catch (_) {}
        } else if (msg.type === "stop" && player && ready) {
          try { player.stopVideo(); } catch (_) {}
        } else if (msg.type === "seek" && player && ready) {
          var sec = Number(msg.seconds);
          if (Number.isFinite(sec) && sec >= 0) {
            try { player.seekTo(sec, true); } catch (_) {}
          }
        }
      });
    })();
  </script>
</body>
</html>
"#;

/// Spawn the loopback-only HTTP server once for the lifetime of the app.
pub fn start_server() {
    if STARTED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }

    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind(("127.0.0.1", YT_EMBED_PORT)).await {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("Could not bind YouTube embed server on 127.0.0.1:{YT_EMBED_PORT}: {e}");
                return;
            }
        };
        tracing::info!("YouTube embed proxy listening at http://127.0.0.1:{YT_EMBED_PORT}/player");

        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Content-Type: text/html; charset=utf-8\r\n\
                     Referrer-Policy: strict-origin-when-cross-origin\r\n\
                     Cache-Control: no-store\r\n\
                     X-Content-Type-Options: nosniff\r\n\
                     Content-Length: {}\r\n\
                     Connection: close\r\n\r\n{}",
                    PLAYER_HTML.len(),
                    PLAYER_HTML
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });
}
