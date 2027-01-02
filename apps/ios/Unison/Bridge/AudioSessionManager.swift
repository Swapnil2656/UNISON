import AVFoundation
import MediaPlayer
import UIKit

/// Native iOS real-time audio engine (`AVAudioEngine` + `AVAudioSession`) with:
/// - Background audio playback (`UIBackgroundModes: audio`)
/// - Automatic interruption recovery (calls / Siri / alarms)
/// - Live route-change latency reporting (AirPods / Bluetooth / Speaker)
/// - Lock Screen, Control Center, and Dynamic Island controls
final class AudioSessionManager {
    private let engine = AVAudioEngine()
    private var sourceNode: AVAudioSourceNode?
    private var scratch = [Float](repeating: 0, count: 4096 * 2)
    private var running = false
    private weak var bridge: UnisonCoreBridge?

    var onLatencyChanged: ((Float, String) -> Void)?
    var onRemoteCommand: ((String, UInt64) -> Void)?

    private var lastArtworkURL: String?
    private var lastNowPlayingSignature: String = ""
    private var cachedArtwork: MPMediaItemArtwork?

    init(bridge: UnisonCoreBridge?) {
        self.bridge = bridge
        observeNotifications()
        configureRemoteCommands()
    }

    deinit {
        stop()
        NotificationCenter.default.removeObserver(self)
    }

    func start() {
        if running {
            if !engine.isRunning {
                try? AVAudioSession.sharedInstance().setActive(true)
                try? engine.start()
            }
            return
        }
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .default, options: [])
            try session.setPreferredSampleRate(48_000)
            try session.setPreferredIOBufferDuration(0.01)
            try session.setActive(true)
        } catch {
            print("[Unison Audio] AVAudioSession activation failed: \(error)")
            return
        }

        let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48_000, channels: 2, interleaved: false)!
        let weakBridge = bridge
        let node = AVAudioSourceNode(format: format) { [weak self] _, _, frameCount, audioBufferList -> OSStatus in
            guard let self, let weakBridge else { return noErr }
            let n = Int(frameCount)
            let needed = n * 2
            if self.scratch.count < needed {
                self.scratch = [Float](repeating: 0, count: needed)
            }
            self.scratch.withUnsafeMutableBufferPointer { buf in
                guard let base = buf.baseAddress else { return }
                _ = weakBridge.pullAudio(into: base, floatCount: needed)
            }
            let abl = UnsafeMutableAudioBufferListPointer(audioBufferList)
            if abl.count >= 2,
               let left = abl[0].mData?.assumingMemoryBound(to: Float.self),
               let right = abl[1].mData?.assumingMemoryBound(to: Float.self) {
                for i in 0..<n {
                    left[i] = self.scratch[i * 2]
                    right[i] = self.scratch[i * 2 + 1]
                }
            }
            return noErr
        }

        engine.attach(node)
        engine.connect(node, to: engine.mainMixerNode, format: format)
        sourceNode = node
        do {
            try engine.start()
            running = true
            reportCurrentRoute()
        } catch {
            running = false
        }
    }

    func stop() {
        guard running else { return }
        engine.stop()
        if let node = sourceNode {
            engine.detach(node)
            sourceNode = nil
        }
        running = false
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
    }

    func updateNowPlaying(_ info: NowPlayingInfo?, fallbackHost: String) {
        guard let info, !info.title.isEmpty else {
            if !lastNowPlayingSignature.isEmpty {
                lastNowPlayingSignature = ""
                MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            }
            return
        }
        let sec = Int(info.position_ms / 1000)
        let sig = "\(info.title)|\(info.artist ?? "")|\(fallbackHost)|\(info.playing)|\(sec)|\(info.duration_ms)|\(info.artwork_url ?? "")"
        guard sig != lastNowPlayingSignature else { return }
        lastNowPlayingSignature = sig
        var dict: [String: Any] = [
            MPMediaItemPropertyTitle: info.title,
            MPMediaItemPropertyArtist: info.artist ?? fallbackHost,
            MPNowPlayingInfoPropertyPlaybackRate: info.playing ? 1.0 : 0.0,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(info.position_ms) / 1000.0,
        ]
        if info.duration_ms > 0 {
            dict[MPMediaItemPropertyPlaybackDuration] = Double(info.duration_ms) / 1000.0
        }
        if let artURL = info.artwork_url, !artURL.isEmpty {
            if artURL == lastArtworkURL, let cached = cachedArtwork {
                dict[MPMediaItemPropertyArtwork] = cached
            } else if let url = URL(string: artURL), artURL.hasPrefix("https://") {
                lastArtworkURL = artURL
                Task.detached { [weak self] in
                    guard let (data, _) = try? await URLSession.shared.data(from: url),
                          let image = UIImage(data: data) else { return }
                    let art = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
                    await MainActor.run {
                        self?.cachedArtwork = art
                        var updated = MPNowPlayingInfoCenter.default().nowPlayingInfo ?? [:]
                        updated[MPMediaItemPropertyArtwork] = art
                        MPNowPlayingInfoCenter.default().nowPlayingInfo = updated
                    }
                }
            }
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = dict
    }

    private func reportCurrentRoute() {
        let session = AVAudioSession.sharedInstance()
        let latMs = Float(session.outputLatency * 1000.0)
        let routeName = session.currentRoute.outputs.first?.portName ?? "iPhone Speaker"
        bridge?.setOutputLatencyMs(latMs)
        onLatencyChanged?(latMs, routeName)
    }

    private func observeNotifications() {
        NotificationCenter.default.addObserver(
            forName: AVAudioSession.routeChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.reportCurrentRoute()
        }
        NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            guard let self,
                  let info = note.userInfo,
                  let rawType = info[AVAudioSessionInterruptionTypeKey] as? UInt,
                  let type = AVAudioSession.InterruptionType(rawValue: rawType) else { return }
            if type == .ended && self.running {
                try? AVAudioSession.sharedInstance().setActive(true)
                try? self.engine.start()
            }
        }
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.togglePlayPauseCommand.isEnabled = true
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            self?.onRemoteCommand?("play_pause", 0)
            return .success
        }
        center.playCommand.isEnabled = true
        center.playCommand.addTarget { [weak self] _ in
            self?.onRemoteCommand?("play_pause", 0)
            return .success
        }
        center.pauseCommand.isEnabled = true
        center.pauseCommand.addTarget { [weak self] _ in
            self?.onRemoteCommand?("play_pause", 0)
            return .success
        }
        center.nextTrackCommand.isEnabled = true
        center.nextTrackCommand.addTarget { [weak self] _ in
            self?.onRemoteCommand?("next", 0)
            return .success
        }
        center.previousTrackCommand.isEnabled = true
        center.previousTrackCommand.addTarget { [weak self] _ in
            self?.onRemoteCommand?("prev", 0)
            return .success
        }
        center.changePlaybackPositionCommand.isEnabled = true
        center.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let posEvent = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            self?.onRemoteCommand?("seek", UInt64(max(0, posEvent.positionTime) * 1000.0))
            return .success
        }
    }
}
