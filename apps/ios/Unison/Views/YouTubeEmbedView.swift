import SwiftUI
import WebKit

/// In-app YouTube Music player using `WKWebView` + IFrame Player API so songs
/// play cleanly inside Unison on iOS with two-way Play/Pause/Ended control.
struct YouTubeEmbedView: UIViewRepresentable {
    let videoId: String
    let commandToken: Int
    let commandAction: String // "play" | "pause" | "toggle"
    var onPlayingChange: ((Bool) -> Void)? = nil
    var onEnded: (() -> Void)? = nil

    func makeCoordinator() -> Coordinator {
        Coordinator(onPlayingChange: onPlayingChange, onEnded: onEnded)
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.allowsInlineMediaPlayback = true
        config.mediaTypesRequiringUserActionForPlayback = []
        config.userContentController.add(context.coordinator, name: "unisonYt")

        let web = WKWebView(frame: .zero, configuration: config)
        web.isOpaque = false
        web.backgroundColor = .black
        web.scrollView.isScrollEnabled = false
        context.coordinator.loadedId = videoId
        context.coordinator.lastCommandToken = commandToken
        web.loadHTMLString(Self.playerHTML(videoId: videoId), baseURL: URL(string: "https://unison.app"))
        return web
    }

    func updateUIView(_ web: WKWebView, context: Context) {
        context.coordinator.onPlayingChange = onPlayingChange
        context.coordinator.onEnded = onEnded
        if context.coordinator.loadedId != videoId {
            context.coordinator.loadedId = videoId
            context.coordinator.lastCommandToken = commandToken
            web.loadHTMLString(Self.playerHTML(videoId: videoId), baseURL: URL(string: "https://unison.app"))
            return
        }
        if context.coordinator.lastCommandToken != commandToken {
            context.coordinator.lastCommandToken = commandToken
            let js: String
            if commandAction.hasPrefix("seek:"), let sec = Double(commandAction.dropFirst(5)) {
                js = "window.__unisonSeek && window.__unisonSeek(\(sec));"
            } else {
                switch commandAction {
                case "play": js = "window.__unisonPlay && window.__unisonPlay();"
                case "pause": js = "window.__unisonPause && window.__unisonPause();"
                default: js = "window.__unisonToggle && window.__unisonToggle();"
                }
            }
            web.evaluateJavaScript(js, completionHandler: nil)
        }
    }

    static func playerHTML(videoId: String) -> String {
        let safeId = videoId.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
        return """
        <!DOCTYPE html>
        <html>
        <head>
          <meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1">
          <meta name="referrer" content="strict-origin-when-cross-origin">
          <style>
            html,body,#player{margin:0;padding:0;width:100%;height:100%;background:#000;overflow:hidden;}
          </style>
        </head>
        <body>
          <div id="player"></div>
          <script src="https://www.youtube.com/iframe_api"></script>
          <script>
            var player = null;
            function send(msg) {
              try { if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.unisonYt) window.webkit.messageHandlers.unisonYt.postMessage(msg); } catch(_) {}
            }
            window.__unisonPlay = function() { try { if (player) player.playVideo(); } catch(_) {} };
            window.__unisonPause = function() { try { if (player) player.pauseVideo(); } catch(_) {} };
            window.__unisonSeek = function(sec) { try { if (player && isFinite(sec) && sec >= 0) player.seekTo(sec, true); } catch(_) {} };
            window.__unisonToggle = function() {
              try {
                if (!player) return;
                if (player.getPlayerState() === YT.PlayerState.PLAYING) player.pauseVideo();
                else player.playVideo();
              } catch(_) {}
            };
            function onYouTubeIframeAPIReady() {
              player = new YT.Player('player', {
                videoId: '\(safeId)',
                playerVars: {
                  autoplay: 1,
                  playsinline: 1,
                  rel: 0,
                  modestbranding: 1,
                  origin: 'https://unison.app'
                },
                events: {
                  onReady: function(e){ try{ e.target.playVideo(); }catch(_){} },
                  onStateChange: function(e){
                    if (e.data === YT.PlayerState.PLAYING) send('playing');
                    else if (e.data === YT.PlayerState.PAUSED) send('paused');
                    else if (e.data === YT.PlayerState.ENDED) send('ended');
                  }
                }
              });
            }
          </script>
        </body>
        </html>
        """
    }

    final class Coordinator: NSObject, WKScriptMessageHandler {
        var loadedId: String = ""
        var lastCommandToken: Int = 0
        var onPlayingChange: ((Bool) -> Void)?
        var onEnded: (() -> Void)?

        init(onPlayingChange: ((Bool) -> Void)?, onEnded: (() -> Void)?) {
            self.onPlayingChange = onPlayingChange
            self.onEnded = onEnded
        }

        func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
            guard let s = message.body as? String else { return }
            DispatchQueue.main.async { [weak self] in
                if s == "playing" { self?.onPlayingChange?(true) }
                else if s == "paused" { self?.onPlayingChange?(false) }
                else if s == "ended" { self?.onEnded?() }
            }
        }
    }
}
