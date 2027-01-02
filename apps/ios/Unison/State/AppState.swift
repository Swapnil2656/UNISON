import Foundation
import SwiftUI
import UIKit

@MainActor
final class AppState: ObservableObject {
    static let defaultRelayURL = "wss://syncspeaker-relay.onrender.com"
    static let communityAPI = "https://syncspeaker-relay.onrender.com/api/playlists"

    @Published var activeTab: UnisonTab = .home
    @Published var snapshot = CoreSnapshot()
    @Published var joinCode: String = ""
    @Published var customRelayURL: String = defaultRelayURL
    @Published var useRelay: Bool = true
    @Published var selectedSource: MusicSourcePlatform = .youtubeMusic
    @Published var routeName: String = "iPhone Speaker"
    @Published var outputLatencyMs: Float = 20
    @Published var eqSettings = EqSettings()
    @Published var activePreset: String = "FLAT"
    @Published var localVolume: Float = 1.0
    @Published var statusNotice: String? = nil

    @Published var discoveredLAN: [DiscoveredRoom] = []
    @Published var savedPlaylists: [SavedPlaylist] = KeychainStore.loadSavedPlaylists()
    @Published var communityPlaylists: [SavedPlaylist] = []
    @Published var favourites: Set<String> = KeychainStore.loadFavourites()
    @Published var communityLoading = false
    @Published var uploadingPlaylistIds: Set<String> = []
    @Published var artworkColor: (Double, Double, Double) = UnisonTheme.defaultRgb

    @Published var youtubeApiKey: String = KeychainStore.youtubeApiKey
    @Published var activeYouTubeVideoId: String? = nil
    @Published var activeYouTubeTitle: String? = nil
    @Published var activeYouTubeArtist: String? = nil
    @Published var activeYouTubePlaying: Bool = false
    @Published var ytCommandToken: Int = 0
    @Published var ytCommandAction: String = "toggle"
    @Published var localYtQueue: [MusicTrackSuggestion] = []
    @Published var localYtIndex: Int = -1

    @Published var showQRScanner = false

    let discovery = DiscoveryManager()
    let bridge: UnisonCoreBridge?
    private let audioSession: AudioSessionManager
    private var replayKitRx: ReplayKitAudioReceiver?

    private var pollTimer: Timer?
    private var lastArtworkURL: String?
    private var visualPhase: Double = 0
    private var visualSpec: [Float] = Array(repeating: 0, count: 32)
    private var pendingRelayFallback: (url: String, code: String)? = nil
    private var hostAdvertiser: NetService? = nil
    private var publishedHostPort: UInt16 = 0

    var deviceName: String { UIDevice.current.name }

    var allRooms: [DiscoveredRoom] {
        var merged = discovery.rooms
        for r in discoveredLAN where !merged.contains(where: { $0.code == r.code }) {
            merged.append(r)
        }
        return merged
    }

    init() {
        let b = UnisonCoreBridge()
        self.bridge = b
        self.audioSession = AudioSessionManager(bridge: b)
        self.audioSession.onLatencyChanged = { [weak self] lat, name in
            Task { @MainActor in
                self?.outputLatencyMs = lat
                self?.routeName = name
            }
        }
        self.audioSession.onRemoteCommand = { [weak self] action, pos in
            Task { @MainActor in
                self?.remoteControl(action: action, positionMs: pos)
            }
        }
        startPolling()
        scanLAN()
        Task { await refreshCommunity() }
    }

    deinit {
        pollTimer?.invalidate()
    }

    private func startPolling() {
        pollTimer = Timer.scheduledTimer(withTimeInterval: 1.0 / 30.0, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self, let bridge = self.bridge else { return }
                let snap = bridge.snapshot()
                // Preserve local in-app YouTube metadata when not listening to a remote host.
                var merged = snap
                if snap.mode != "client", let vid = self.activeYouTubeVideoId, let t = self.activeYouTubeTitle {
                    merged.now_playing = NowPlayingInfo(
                        title: t,
                        artist: self.activeYouTubeArtist,
                        source: "youtube_music",
                        playing: self.activeYouTubePlaying,
                        position_ms: 0,
                        duration_ms: 0,
                        artwork_url: "https://i.ytimg.com/vi/\(vid)/hqdefault.jpg"
                    )
                }

                // Drive visualizers smoothly when playing in-app YouTube (WKWebView does not expose PCM).
                // Real PCM FFT from `unison-core` always takes priority whenever audio signal is present.
                let hasRealSignal = merged.rms > 0.008 || merged.spectrum.contains(where: { $0 > 0.02 })
                let ytActive = merged.mode != "client" && self.activeYouTubeVideoId != nil && self.activeYouTubePlaying
                if !hasRealSignal && ytActive {
                    self.visualPhase += 1.0 / 30.0
                    let t = self.visualPhase
                    // Musical kick envelope (~122 BPM) + layered harmonic band motion
                    let beatPos = (t * (122.0 / 60.0)).truncatingRemainder(dividingBy: 1.0)
                    let kick = pow(max(0.0, 1.0 - beatPos * 2.2), 2.1)
                    var sumSq: Double = 0
                    for i in 0..<32 {
                        let u = Double(i) / 31.0
                        let bassWeight = max(0.0, 1.0 - u * 2.4)
                        let midWeight = max(0.0, 1.0 - abs(u - 0.45) * 2.6)
                        let highWeight = max(0.0, (u - 0.52) * 1.9)
                        let wave = 0.42
                            + 0.28 * sin(t * 4.4 + Double(i) * 0.55)
                            + 0.18 * cos(t * 7.1 - Double(i) * 0.38)
                            + 0.12 * sin(t * 11.3 + Double(i) * 1.1)
                        let target = Float(min(0.95, max(0.08,
                            (0.24 + kick * (0.58 * bassWeight + 0.18 * midWeight + 0.12 * highWeight)) * wave
                        )))
                        let prev = self.visualSpec[i]
                        let k: Float = target > prev ? 0.52 : 0.18
                        let next = prev + (target - prev) * k
                        self.visualSpec[i] = next
                        sumSq += Double(next * next)
                    }
                    merged.spectrum = self.visualSpec
                    merged.rms = Float(min(0.85, sqrt(sumSq / 32.0) * 1.15))
                } else if !hasRealSignal {
                    for i in 0..<32 { self.visualSpec[i] *= 0.80 }
                    if self.visualSpec.contains(where: { $0 > 0.01 }) {
                        merged.spectrum = self.visualSpec
                        merged.rms = (self.visualSpec.reduce(0, +) / 32.0) * 0.7
                    }
                }
                // Auto LAN-first → Relay fallback (matches macOS join behavior seamlessly!)
                if let fallback = self.pendingRelayFallback {
                    if merged.mode == "client" {
                        self.pendingRelayFallback = nil
                    } else if merged.mode == "idle", merged.error != nil {
                        self.pendingRelayFallback = nil
                        merged.error = nil
                        merged.mode = "starting"
                        self.snapshot = merged
                        bridge.connectRelay(relayURL: fallback.url, code: fallback.code, deviceName: self.deviceName)
                        return
                    }
                }
                // Stop stale local YouTube player when listening to a remote host so audio never overlaps.
                if merged.mode == "client", self.activeYouTubeVideoId != nil {
                    self.activeYouTubeVideoId = nil
                    self.activeYouTubeTitle = nil
                    self.activeYouTubeArtist = nil
                    self.activeYouTubePlaying = false
                }
                // Publish Bonjour `_unison._tcp.` when hosting so Macs/phones discover this iPhone in Nearby Rooms.
                if merged.mode == "host", merged.host_port > 0, self.publishedHostPort != merged.host_port {
                    self.publishHostBonjour(code: merged.code, port: merged.host_port)
                } else if merged.mode != "host", self.hostAdvertiser != nil {
                    self.stopHostBonjour()
                }
                if merged.mode == "host" {
                    while let ev = bridge.popHostEvent() {
                        self.handleHostControlEvent(ev)
                    }
                }
                self.snapshot = merged
                if merged.mode == "client" || merged.mode == "host" {
                    self.audioSession.start()
                    self.audioSession.updateNowPlaying(merged.now_playing, fallbackHost: merged.host_name)
                } else {
                    self.audioSession.stop()
                }
                let nextArt = merged.now_playing?.artwork_url
                if nextArt != self.lastArtworkURL {
                    self.lastArtworkURL = nextArt
                    if let urlStr = nextArt {
                        let rgb = await ArtworkColorExtractor.extractDominantColor(from: urlStr)
                        self.artworkColor = rgb ?? UnisonTheme.defaultRgb
                    } else {
                        self.artworkColor = UnisonTheme.defaultRgb
                    }
                }
            }
        }
    }

    func scanLAN() {
        discovery.scan()
        Task.detached { [weak self] in
            guard let rooms = self?.bridge?.discoverLAN(timeoutMs: 1600) else { return }
            await MainActor.run {
                self?.discoveredLAN = rooms
            }
        }
    }

    func joinRoom(code overrideCode: String? = nil, forceRelay: Bool? = nil) {
        pendingRelayFallback = nil
        let raw = (overrideCode ?? joinCode).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty else {
            showNotice("Enter a 5-digit room code or scan a QR code.")
            return
        }
        let clean = raw.components(separatedBy: "@").first ?? raw
        joinCode = clean.filter(\.isNumber)
        let relayURL = {
            let url = customRelayURL.trimmingCharacters(in: .whitespacesAndNewlines)
            return url.isEmpty ? Self.defaultRelayURL : url
        }()

        // Explicit CODE@IP[:PORT] -> direct LAN only.
        if raw.contains("@") {
            bridge?.connectLAN(joinInput: raw, deviceName: deviceName)
            return
        }
        // Explicit relay requested (e.g. internet QR code).
        if forceRelay == true {
            bridge?.connectRelay(relayURL: relayURL, code: joinCode, deviceName: deviceName)
            return
        }
        // If discovered on LAN with a resolved IP address, connect straight over TCP (skips mDNS restriction).
        if let room = allRooms.first(where: { $0.code == joinCode }) {
            let target = (!room.address.isEmpty && room.address != "LAN" && room.port > 0)
                ? "\(room.code)@\(room.address):\(room.port)"
                : room.code
            if forceRelay == nil {
                pendingRelayFallback = (url: relayURL, code: joinCode)
            }
            bridge?.connectLAN(joinInput: target, deviceName: deviceName)
            return
        }
        // Otherwise try LAN first (port 4953 + mDNS), then automatically fall back to WSS Relay.
        if forceRelay == false {
            bridge?.connectLAN(joinInput: joinCode, deviceName: deviceName)
            return
        }
        pendingRelayFallback = (url: relayURL, code: joinCode)
        bridge?.connectLAN(joinInput: joinCode, deviceName: deviceName)
    }

    func handleScannedQR(_ payload: String) {
        showQRScanner = false
        let trimmed = payload.trimmingCharacters(in: .whitespacesAndNewlines)
        if let range = trimmed.range(of: "code=") {
            let after = String(trimmed[range.upperBound...]).split(separator: "&").first.map(String.init) ?? ""
            if !after.isEmpty {
                joinRoom(code: after, forceRelay: trimmed.contains("relay") ? true : nil)
                return
            }
        }
        let digits = trimmed.filter(\.isNumber)
        if digits.count >= 4 {
            joinRoom(code: String(digits.prefix(6)), forceRelay: trimmed.contains("relay") ? true : nil)
        } else {
            showNotice("QR code did not contain a Unison room code.")
        }
    }

    func saveYouTubeApiKey(_ key: String) {
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        youtubeApiKey = trimmed
        KeychainStore.youtubeApiKey = trimmed
        showNotice(trimmed.isEmpty ? "YouTube API key cleared." : "YouTube API key saved securely.")
    }

    func decodeHTMLEntities(_ s: String) -> String {
        s.replacingOccurrences(of: "&amp;", with: "&")
            .replacingOccurrences(of: "&quot;", with: "\"")
            .replacingOccurrences(of: "&#39;", with: "'")
            .replacingOccurrences(of: "&#x27;", with: "'")
            .replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">")
            .replacingOccurrences(of: "&nbsp;", with: " ")
    }

    func extractYouTubeVideoId(_ uri: String) -> String? {
        let s = uri.trimmingCharacters(in: .whitespacesAndNewlines)
        let isValid = { (id: String) in
            id.count == 11 && id.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
        }
        if let r = s.range(of: "youtu.be/") {
            let id = String(s[r.upperBound...]).split(whereSeparator: { $0 == "?" || $0 == "#" || $0 == "/" }).first.map(String.init) ?? ""
            if isValid(id) { return id }
        }
        for marker in ["/shorts/", "/embed/", "/live/"] {
            if let r = s.range(of: marker) {
                let id = String(s[r.upperBound...]).split(whereSeparator: { $0 == "?" || $0 == "#" || $0 == "/" }).first.map(String.init) ?? ""
                if isValid(id) { return id }
            }
        }
        if let r = s.range(of: "v=") {
            let id = String(s[r.upperBound...]).split(whereSeparator: { $0 == "&" || $0 == "#" }).first.map(String.init) ?? ""
            if isValid(id) { return id }
        }
        return nil
    }

    func playYouTubeLink(_ rawURL: String, playNow: Bool = true) async -> Bool {
        let trimmed = rawURL.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let vid = extractYouTubeVideoId(trimmed) else { return false }
        var title = "YouTube Track"
        var artist = "YouTube Music"
        if let enc = trimmed.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
           let oembedURL = URL(string: "https://www.youtube.com/oembed?url=\(enc)&format=json"),
           let (data, _) = try? await URLSession.shared.data(from: oembedURL),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            if let t = obj["title"] as? String, !t.isEmpty { title = decodeHTMLEntities(t) }
            if let a = obj["author_name"] as? String, !a.isEmpty { artist = decodeHTMLEntities(a) }
        }
        let track = MusicTrackSuggestion(
            title: title,
            artist: artist,
            source: "youtube_music",
            uri: "https://music.youtube.com/watch?v=\(vid)",
            duration_ms: 0,
            artwork_url: "https://i.ytimg.com/vi/\(vid)/hqdefault.jpg"
        )
        addTrackToQueue(track, playNow: playNow)
        return true
    }

    func playYouTubeInApp(videoId: String, title: String, artist: String? = nil) {
        activeYouTubeVideoId = videoId
        activeYouTubeTitle = title
        activeYouTubeArtist = artist
        activeYouTubePlaying = true
        let art = "https://i.ytimg.com/vi/\(videoId)/hqdefault.jpg"
        let info = NowPlayingInfo(
            title: title,
            artist: artist,
            source: "youtube_music",
            playing: true,
            position_ms: 0,
            duration_ms: 0,
            artwork_url: art
        )
        snapshot.now_playing = info
        if snapshot.mode == "host" {
            bridge?.setHostNowPlaying(info)
        }
    }

    func updateYouTubePlaying(_ playing: Bool) {
        activeYouTubePlaying = playing
        if let vid = activeYouTubeVideoId, let title = activeYouTubeTitle {
            let info = NowPlayingInfo(
                title: title,
                artist: activeYouTubeArtist,
                source: "youtube_music",
                playing: playing,
                position_ms: 0,
                duration_ms: 0,
                artwork_url: "https://i.ytimg.com/vi/\(vid)/hqdefault.jpg"
            )
            snapshot.now_playing = info
            if snapshot.mode == "host" {
                bridge?.setHostNowPlaying(info)
            }
        }
    }

    func closeInAppYouTube() {
        activeYouTubeVideoId = nil
        activeYouTubeTitle = nil
        activeYouTubeArtist = nil
        activeYouTubePlaying = false
        if snapshot.mode != "client" {
            snapshot.now_playing = nil
            // Always clear Rust SharedState.now_playing so pollTimer never resurrects the closed song!
            bridge?.setHostNowPlaying(NowPlayingInfo(
                title: "",
                artist: nil,
                source: "youtube_music",
                playing: false,
                position_ms: 0,
                duration_ms: 0,
                artwork_url: nil
            ))
            artworkColor = UnisonTheme.defaultRgb
            lastArtworkURL = nil
        }
    }

    func ytNext() {
        guard !localYtQueue.isEmpty else { return }
        for offset in 1...localYtQueue.count {
            let idx = (localYtIndex + offset) % localYtQueue.count
            let track = localYtQueue[idx]
            if let vid = extractYouTubeVideoId(track.uri) {
                localYtIndex = idx
                playYouTubeInApp(videoId: vid, title: track.title, artist: track.artist.isEmpty ? nil : track.artist)
                return
            }
        }
        showNotice("No playable YouTube tracks in queue.")
    }

    func ytPrev() {
        guard !localYtQueue.isEmpty else { return }
        for offset in 1...localYtQueue.count {
            let idx = (localYtIndex - offset + localYtQueue.count * 2) % localYtQueue.count
            let track = localYtQueue[idx]
            if let vid = extractYouTubeVideoId(track.uri) {
                localYtIndex = idx
                playYouTubeInApp(videoId: vid, title: track.title, artist: track.artist.isEmpty ? nil : track.artist)
                return
            }
        }
        showNotice("No playable YouTube tracks in queue.")
    }

    func openMusicPlatform(_ platform: MusicSourcePlatform) {
        selectedSource = platform
        if platform == .youtubeMusic {
            activeTab = .queue
            return
        }
        if let appURL = URL(string: platform.appSchemeURL), UIApplication.shared.canOpenURL(appURL) {
            UIApplication.shared.open(appURL)
        } else if let webURL = URL(string: platform.webFallbackURL) {
            UIApplication.shared.open(webURL)
        }
    }

    func startBroadcastHost(nonDrmMode: Bool = false) {
        let relay = useRelay ? (customRelayURL.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? Self.defaultRelayURL : customRelayURL) : ""
        let defaultTitle = nonDrmMode ? "Live iPhone Audio" : "YouTube Music"
        let defaultSrc = nonDrmMode ? "system_audio" : "youtube_music"
        switch bridge?.startLiveHost(deviceName: deviceName, relayURL: relay, defaultTitle: defaultTitle, defaultSource: defaultSrc) {
        case .success(let code):
            joinCode = code
            let rx = ReplayKitAudioReceiver { [weak self] samples in
                self?.bridge?.pushHostAudio(samples)
            }
            rx.start()
            replayKitRx = rx
            showNotice("Hosting room \(UnisonTheme.spacedCode(code)) — select Unison Broadcast to stream.")
        case .failure(let err):
            showNotice(err.localizedDescription)
        case .none:
            showNotice("Core engine unavailable.")
        }
    }

    func leaveSession() {
        pendingRelayFallback = nil
        stopHostBonjour()
        replayKitRx?.stop()
        replayKitRx = nil
        bridge?.disconnect()
        audioSession.stop()
    }

    private func publishHostBonjour(code: String, port: UInt16) {
        stopHostBonjour()
        guard port > 0 else { return }
        let service = NetService(domain: "local.", type: "_unison._tcp.", name: "Unison-\(code)", port: Int32(port))
        let txt: [String: Data] = [
            "code": Data(code.utf8),
            "name": Data(deviceName.utf8),
            "ver": Data("3".utf8),
        ]
        service.setTXTRecord(NetService.data(fromTXTRecord: txt))
        service.schedule(in: .main, forMode: .common)
        service.publish()
        hostAdvertiser = service
        publishedHostPort = port
    }

    private func stopHostBonjour() {
        hostAdvertiser?.stop()
        hostAdvertiser = nil
        publishedHostPort = 0
    }

    func setVolume(_ v: Float) {
        let clamped = max(0, min(1, v))
        localVolume = clamped
        bridge?.setVolume(clamped)
    }
    func setMuted(_ m: Bool) { bridge?.setMuted(m) }
    func setTrimMs(_ ms: Int64) { bridge?.setTrimMs(ms) }

    func applyEq(_ next: EqSettings, preset: String = "CUSTOM") {
        eqSettings = next
        activePreset = preset
        bridge?.setEq(next)
    }

    func remoteControl(action: String, positionMs: UInt64 = 0) {
        // When playing YouTube in-app on iOS (idle or hosting), control the embedded player directly!
        if snapshot.mode != "client", activeYouTubeVideoId != nil {
            switch action {
            case "play_pause":
                ytCommandAction = "toggle"
                ytCommandToken &+= 1
                updateYouTubePlaying(!activeYouTubePlaying)
            case "next":
                ytNext()
            case "prev":
                ytPrev()
            default:
                break
            }
            return
        }
        bridge?.remoteControl(action: action, positionMs: positionMs)
    }

    func addTrackToQueue(_ track: MusicTrackSuggestion, playNow: Bool = true) {
        if snapshot.mode != "client" {
            localYtQueue.append(track)
            if let vid = extractYouTubeVideoId(track.uri) {
                if playNow || activeYouTubeVideoId == nil {
                    localYtIndex = localYtQueue.count - 1
                    playYouTubeInApp(videoId: vid, title: track.title, artist: track.artist.isEmpty ? nil : track.artist)
                    showNotice("Playing \"\(track.title)\" inside Unison.")
                } else {
                    showNotice("Added \"\(track.title)\" to queue.")
                }
            } else {
                showNotice("Added \"\(track.title)\" to queue.")
            }
            if snapshot.mode == "host" {
                _ = bridge?.queueAddMusic(
                    title: track.title,
                    artist: track.artist.isEmpty ? nil : track.artist,
                    source: "youtube_music",
                    uri: track.uri,
                    durationMs: track.duration_ms
                )
            }
            return
        }
        let ok = bridge?.queueAddMusic(
            title: track.title,
            artist: track.artist.isEmpty ? nil : track.artist,
            source: "youtube_music",
            uri: track.uri,
            durationMs: track.duration_ms
        ) ?? false
        showNotice(ok ? "Added \"\(track.title)\" to the room queue." : "Could not add song to room queue.")
    }

    func playLocalQueueIndex(_ idx: Int) {
        guard localYtQueue.indices.contains(idx) else { return }
        localYtIndex = idx
        let track = localYtQueue[idx]
        if let vid = extractYouTubeVideoId(track.uri) {
            playYouTubeInApp(videoId: vid, title: track.title, artist: track.artist.isEmpty ? nil : track.artist)
        }
    }

    func removeLocalQueueIndex(_ idx: Int) {
        guard localYtQueue.indices.contains(idx) else { return }
        localYtQueue.remove(at: idx)
        if localYtQueue.isEmpty {
            localYtIndex = -1
        } else if localYtIndex >= localYtQueue.count {
            localYtIndex = localYtQueue.count - 1
        }
    }

    func saveCurrentQueue(name: String) {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { return }
        let tracks: [PlaylistTrack]
        if snapshot.mode == "client" {
            tracks = snapshot.queue.items.map {
                PlaylistTrack(title: $0.title, artist: nil, source: $0.source, uri: $0.file_name, duration_ms: $0.duration_ms)
            }
        } else {
            tracks = localYtQueue.map {
                PlaylistTrack(title: $0.title, artist: $0.artist.isEmpty ? nil : $0.artist, source: $0.source, uri: $0.uri, duration_ms: $0.duration_ms)
            }
        }
        guard !tracks.isEmpty else {
            showNotice("Add at least one song before saving.")
            return
        }
        let pl = SavedPlaylist(
            id: UUID().uuidString,
            name: clean,
            author: deviceName,
            description: "\(tracks.count) track\(tracks.count == 1 ? "" : "s") saved on iOS",
            tracks: tracks,
            created_at: ISO8601DateFormatter().string(from: Date()),
            created_at_unix: UInt64(Date().timeIntervalSince1970),
            tags: [],
            likes: nil,
            liked: nil,
            liked_by_me: nil
        )
        savedPlaylists.insert(pl, at: 0)
        KeychainStore.persistSavedPlaylists(savedPlaylists)
        showNotice("Saved \"\(clean)\" to Community › Saved.")
    }

    func queueNext() { bridge?.queueAction("next") }
    func queuePrev() { bridge?.queueAction("prev") }
    func queueJump(_ id: String) { bridge?.queueAction("jump", id: id) }
    func queueRemove(_ id: String) { bridge?.queueRemove(id: id) }

    func deleteSavedPlaylist(_ pl: SavedPlaylist) {
        savedPlaylists.removeAll { $0.id == pl.id }
        KeychainStore.persistSavedPlaylists(savedPlaylists)
    }

    func loadPlaylistIntoQueue(_ pl: SavedPlaylist) {
        if snapshot.mode == "client" {
            for t in pl.tracks {
                bridge?.queueAddMusic(title: t.title, artist: t.artist, source: t.source, uri: t.uri, durationMs: t.duration_ms)
            }
        } else {
            for (idx, t) in pl.tracks.enumerated() {
                let s = MusicTrackSuggestion(
                    title: t.title,
                    artist: t.artist ?? "YouTube Music",
                    source: "youtube_music",
                    uri: t.uri,
                    duration_ms: t.duration_ms,
                    artwork_url: extractYouTubeVideoId(t.uri).map { "https://i.ytimg.com/vi/\($0)/hqdefault.jpg" }
                )
                addTrackToQueue(s, playNow: idx == 0 && activeYouTubeVideoId == nil)
            }
        }
        showNotice("Loaded \(pl.tracks.count) tracks from \"\(pl.name)\".")
        activeTab = .queue
    }

    func searchTracks(query: String) async -> [MusicTrackSuggestion] {
        let raw = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard raw.count >= 2 else { return [] }

        // Direct YouTube link pasted into search box -> resolve instantly with zero API quota!
        if let vid = extractYouTubeVideoId(raw) {
            var title = "YouTube Track"
            var artist = "YouTube Music"
            if let enc = raw.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
               let oembedURL = URL(string: "https://www.youtube.com/oembed?url=\(enc)&format=json"),
               let (data, _) = try? await URLSession.shared.data(from: oembedURL),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                if let t = obj["title"] as? String, !t.isEmpty { title = decodeHTMLEntities(t) }
                if let a = obj["author_name"] as? String, !a.isEmpty { artist = decodeHTMLEntities(a) }
            }
            return [MusicTrackSuggestion(
                title: title,
                artist: artist,
                source: "youtube_music",
                uri: "https://music.youtube.com/watch?v=\(vid)",
                duration_ms: 0,
                artwork_url: "https://i.ytimg.com/vi/\(vid)/hqdefault.jpg"
            )]
        }

        // Normalize natural phrasing like "song by artist" -> "song artist" for sharper YouTube ranking.
        let cleaned = raw
            .replacingOccurrences(of: " by ", with: " ", options: .caseInsensitive)
            .replacingOccurrences(of: "  ", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard let encoded = cleaned.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) else {
            return []
        }

        // 1. Official YouTube Data API v3 filtered to MUSIC category (videoCategoryId=10) + embeddable!
        let key = youtubeApiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        if !key.isEmpty,
           let keyEnc = key.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
           let ytURL = URL(string: "https://www.googleapis.com/youtube/v3/search?part=snippet&type=video&videoCategoryId=10&videoEmbeddable=true&safeSearch=none&maxResults=12&q=\(encoded)&key=\(keyEnc)"),
           let (data, resp) = try? await URLSession.shared.data(from: ytURL),
           let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let items = obj["items"] as? [[String: Any]] {
            let results: [MusicTrackSuggestion] = items.compactMap { item in
                guard let idDict = item["id"] as? [String: Any],
                      let videoId = idDict["videoId"] as? String,
                      let snippet = item["snippet"] as? [String: Any],
                      let rawTitle = snippet["title"] as? String else { return nil }
                let title = decodeHTMLEntities(rawTitle)
                let artist = decodeHTMLEntities((snippet["channelTitle"] as? String) ?? "YouTube Music")
                let thumb = ((snippet["thumbnails"] as? [String: Any])?["medium"] as? [String: Any])?["url"] as? String
                return MusicTrackSuggestion(
                    title: title,
                    artist: artist,
                    source: "youtube_music",
                    uri: "https://music.youtube.com/watch?v=\(videoId)",
                    duration_ms: 0,
                    artwork_url: thumb ?? "https://i.ytimg.com/vi/\(videoId)/hqdefault.jpg"
                )
            }
            if !results.isEmpty { return results }
        }

        // 2. Fallback: broader YouTube search if music-category returned zero hits (e.g. indie covers/unlisted category).
        if !key.isEmpty,
           let keyEnc = key.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
           let fallbackQuery = "\(cleaned) song".addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
           let ytURL = URL(string: "https://www.googleapis.com/youtube/v3/search?part=snippet&type=video&videoEmbeddable=true&maxResults=10&q=\(fallbackQuery)&key=\(keyEnc)"),
           let (data, resp) = try? await URLSession.shared.data(from: ytURL),
           let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let items = obj["items"] as? [[String: Any]] {
            let results: [MusicTrackSuggestion] = items.compactMap { item in
                guard let idDict = item["id"] as? [String: Any],
                      let videoId = idDict["videoId"] as? String,
                      let snippet = item["snippet"] as? [String: Any],
                      let rawTitle = snippet["title"] as? String else { return nil }
                let title = decodeHTMLEntities(rawTitle)
                let artist = decodeHTMLEntities((snippet["channelTitle"] as? String) ?? "YouTube Music")
                let thumb = ((snippet["thumbnails"] as? [String: Any])?["medium"] as? [String: Any])?["url"] as? String
                return MusicTrackSuggestion(
                    title: title,
                    artist: artist,
                    source: "youtube_music",
                    uri: "https://music.youtube.com/watch?v=\(videoId)",
                    duration_ms: 0,
                    artwork_url: thumb ?? "https://i.ytimg.com/vi/\(videoId)/hqdefault.jpg"
                )
            }
            if !results.isEmpty { return results }
        }

        // 3. Zero-key fallback suggestions (iTunes Search API) so search always works.
        guard let url = URL(string: "https://itunes.apple.com/search?term=\(encoded)&entity=song&limit=10") else {
            return []
        }
        guard let (data, _) = try? await URLSession.shared.data(from: url),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let items = obj["results"] as? [[String: Any]] else { return [] }
        return items.compactMap { item in
            guard let title = item["trackName"] as? String,
                  let uri = item["trackViewUrl"] as? String else { return nil }
            let artist = (item["artistName"] as? String) ?? ""
            let dur = (item["trackTimeMillis"] as? NSNumber)?.uint64Value ?? 0
            let art = (item["artworkUrl100"] as? String)?.replacingOccurrences(of: "100x100bb", with: "300x300bb")
            return MusicTrackSuggestion(title: title, artist: artist, source: "youtube_music", uri: uri, duration_ms: dur, artwork_url: art)
        }
    }

    func refreshCommunity() async {
        communityLoading = true
        defer { communityLoading = false }
        let vid = KeychainStore.voterId
        guard let url = URL(string: "\(Self.communityAPI)?voter_id=\(vid)") else { return }
        guard let (data, resp) = try? await URLSession.shared.data(from: url),
              let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
            return
        }
        guard let decoded = try? JSONDecoder().decode(CommunityListResponse.self, from: data) else {
            showNotice("Could not read Community playlists response.")
            return
        }
        communityPlaylists = decoded.playlists
        for p in decoded.playlists where (p.liked_by_me == true || p.liked == true) {
            favourites.insert(p.id)
        }
        KeychainStore.persistFavourites(favourites)
    }

    func toggleFavourite(_ pl: SavedPlaylist) async {
        let already = favourites.contains(pl.id)
        if already { favourites.remove(pl.id) } else { favourites.insert(pl.id) }
        KeychainStore.persistFavourites(favourites)

        guard let url = URL(string: "\(Self.communityAPI)/\(pl.id)/like") else { return }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["voter_id": KeychainStore.voterId])
        _ = try? await URLSession.shared.data(for: req)
        await refreshCommunity()
    }

    func uploadToCommunity(_ pl: SavedPlaylist) async {
        guard !uploadingPlaylistIds.contains(pl.id) else { return }
        uploadingPlaylistIds.insert(pl.id)
        defer { uploadingPlaylistIds.remove(pl.id) }
        guard let url = URL(string: Self.communityAPI) else { return }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let payload: [String: Any] = [
            "name": pl.name,
            "author": pl.author.isEmpty ? deviceName : pl.author,
            "description": pl.description ?? "",
            "tracks": pl.tracks.map {
                ["title": $0.title, "artist": $0.artist ?? "", "source": $0.source, "uri": $0.uri, "duration_ms": $0.duration_ms]
            },
        ]
        req.httpBody = try? JSONSerialization.data(withJSONObject: payload)
        if let (_, resp) = try? await URLSession.shared.data(for: req),
           let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) {
            showNotice("Published \"\(pl.name)\" to Community.")
            await refreshCommunity()
        } else {
            showNotice("Upload failed — relay may be waking up. Try again in a moment.")
        }
    }

    private func handleHostControlEvent(_ ev: HostControlEvent) {
        switch ev.action {
        case "play_pause":
            if activeYouTubeVideoId != nil {
                ytCommandAction = "toggle"
                ytCommandToken &+= 1
                updateYouTubePlaying(!activeYouTubePlaying)
            }
        case "next":
            ytNext()
        case "prev":
            ytPrev()
        case "seek":
            if let ms = ev.position_ms, activeYouTubeVideoId != nil {
                ytCommandAction = "seek:\(Double(ms) / 1000.0)"
                ytCommandToken &+= 1
            }
        case "queue_add":
            guard let title = ev.title, let uri = ev.uri else { return }
            let vid = extractYouTubeVideoId(uri)
            let track = MusicTrackSuggestion(
                title: title,
                artist: ev.artist ?? "YouTube Music",
                source: ev.source ?? "youtube_music",
                uri: uri,
                duration_ms: ev.duration_ms ?? 0,
                artwork_url: vid.map { "https://i.ytimg.com/vi/\($0)/hqdefault.jpg" }
            )
            localYtQueue.append(track)
            if activeYouTubeVideoId == nil, let vid {
                localYtIndex = localYtQueue.count - 1
                playYouTubeInApp(videoId: vid, title: track.title, artist: track.artist)
            }
            showNotice("Listener added \"\(title)\" to queue.")
        case "queue_jump":
            if let targetId = ev.id,
               let item = snapshot.queue.items.first(where: { $0.id == targetId }),
               let idx = localYtQueue.firstIndex(where: { $0.uri == item.file_name || $0.title == item.title }) {
                playLocalQueueIndex(idx)
            }
        case "queue_remove":
            if let idx = localYtQueue.firstIndex(where: { (ev.uri != nil && $0.uri == ev.uri) || (ev.title != nil && $0.title == ev.title) }) {
                removeLocalQueueIndex(idx)
            }
        case "queue_clear":
            localYtQueue.removeAll()
            localYtIndex = -1
        default:
            break
        }
    }

    func showNotice(_ message: String) {
        statusNotice = message
        Task {
            try? await Task.sleep(nanoseconds: 3_000_000_000)
            await MainActor.run {
                if self.statusNotice == message { self.statusNotice = nil }
            }
        }
    }
}
