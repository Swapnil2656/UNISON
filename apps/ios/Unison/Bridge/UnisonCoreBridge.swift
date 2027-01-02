import Foundation
import UnisonCore

/// Thin Swift wrapper over the cross-platform Rust `unison-core` C-ABI library.
final class UnisonCoreBridge {
    private let handle: OpaquePointer

    init?() {
        guard let ptr = unison_core_new() else { return nil }
        self.handle = ptr
    }

    deinit {
        unison_core_disconnect(handle)
        unison_core_free(handle)
    }

    func pullAudio(into buffer: UnsafeMutablePointer<Float>, floatCount: Int) -> Int {
        unison_core_pull_audio(handle, buffer, floatCount)
    }

    func connectLAN(joinInput: String, deviceName: String) {
        joinInput.withCString { inputPtr in
            deviceName.withCString { namePtr in
                unison_core_connect_lan(handle, inputPtr, namePtr)
            }
        }
    }

    func connectRelay(relayURL: String, code: String, deviceName: String) {
        relayURL.withCString { urlPtr in
            code.withCString { codePtr in
                deviceName.withCString { namePtr in
                    unison_core_connect_relay(handle, urlPtr, codePtr, namePtr)
                }
            }
        }
    }

    func startFileHost(path: String, deviceName: String, code: String = "", relayURL: String = "") -> Result<String, Error> {
        let rawPtr: UnsafeMutablePointer<CChar>? = path.withCString { pPtr in
            deviceName.withCString { nPtr in
                code.withCString { cPtr in
                    relayURL.withCString { rPtr in
                        unison_core_start_file_host(handle, pPtr, nPtr, cPtr, rPtr)
                    }
                }
            }
        }
        guard let ptr = rawPtr else {
            return .failure(NSError(domain: "UnisonCore", code: -1, userInfo: [NSLocalizedDescriptionKey: "Failed to start host"]))
        }
        defer { unison_core_string_free(ptr) }
        let json = String(cString: ptr)
        if let data = json.data(using: .utf8),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            if let err = obj["error"] as? String {
                return .failure(NSError(domain: "UnisonCore", code: -2, userInfo: [NSLocalizedDescriptionKey: err]))
            }
            if let roomCode = obj["code"] as? String {
                return .success(roomCode)
            }
        }
        return .failure(NSError(domain: "UnisonCore", code: -3, userInfo: [NSLocalizedDescriptionKey: "Invalid host response"]))
    }

    func startLiveHost(deviceName: String, code: String = "", relayURL: String = "", defaultTitle: String = "YouTube Music", defaultSource: String = "youtube_music") -> Result<String, Error> {
        let rawPtr: UnsafeMutablePointer<CChar>? = deviceName.withCString { nPtr in
            code.withCString { cPtr in
                relayURL.withCString { rPtr in
                    defaultTitle.withCString { tPtr in
                        defaultSource.withCString { sPtr in
                            unison_core_start_live_host(handle, nPtr, cPtr, rPtr, tPtr, sPtr)
                        }
                    }
                }
            }
        }
        guard let ptr = rawPtr else {
            return .failure(NSError(domain: "UnisonCore", code: -1, userInfo: [NSLocalizedDescriptionKey: "Failed to start live host"]))
        }
        defer { unison_core_string_free(ptr) }
        let json = String(cString: ptr)
        if let data = json.data(using: .utf8),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            if let err = obj["error"] as? String {
                return .failure(NSError(domain: "UnisonCore", code: -2, userInfo: [NSLocalizedDescriptionKey: err]))
            }
            if let roomCode = obj["code"] as? String {
                return .success(roomCode)
            }
        }
        return .failure(NSError(domain: "UnisonCore", code: -3, userInfo: [NSLocalizedDescriptionKey: "Invalid live host response"]))
    }

    @discardableResult
    func pushHostAudio(_ samples: [Float]) -> Bool {
        samples.withUnsafeBufferPointer { buf in
            guard let base = buf.baseAddress else { return false }
            return unison_core_push_host_audio(handle, base, buf.count)
        }
    }

    func setHostNowPlaying(_ info: NowPlayingInfo) {
        guard let data = try? JSONEncoder().encode(info),
              let json = String(data: data, encoding: .utf8) else { return }
        json.withCString { unison_core_set_host_now_playing(handle, $0) }
    }

    func disconnect() {
        unison_core_disconnect(handle)
    }

    func snapshot() -> CoreSnapshot {
        guard let ptr = unison_core_snapshot_json(handle) else { return CoreSnapshot() }
        defer { unison_core_string_free(ptr) }
        let data = Data(String(cString: ptr).utf8)
        return (try? JSONDecoder().decode(CoreSnapshot.self, from: data)) ?? CoreSnapshot()
    }

    func discoverLAN(timeoutMs: UInt64 = 1800) -> [DiscoveredRoom] {
        guard let ptr = unison_core_discover_lan_json(handle, timeoutMs) else { return [] }
        defer { unison_core_string_free(ptr) }
        let data = Data(String(cString: ptr).utf8)
        return (try? JSONDecoder().decode([DiscoveredRoom].self, from: data)) ?? []
    }

    func setVolume(_ volume: Float) { unison_core_set_volume(handle, volume) }
    func setMuted(_ muted: Bool) { unison_core_set_muted(handle, muted) }
    func setTrimMs(_ ms: Int64) { unison_core_set_trim_ms(handle, ms) }
    func setOutputLatencyMs(_ ms: Float) { unison_core_set_output_latency_ms(handle, ms) }

    func setEq(_ settings: EqSettings) {
        guard let data = try? JSONEncoder().encode(settings),
              let json = String(data: data, encoding: .utf8) else { return }
        json.withCString { unison_core_set_eq_json(handle, $0) }
    }

    @discardableResult
    func remoteControl(action: String, positionMs: UInt64 = 0) -> Bool {
        action.withCString { unison_core_remote_control(handle, $0, positionMs) }
    }

    @discardableResult
    func queueAddMusic(title: String, artist: String?, source: String, uri: String, durationMs: UInt64) -> Bool {
        let payload: [String: Any?] = [
            "title": title,
            "artist": artist,
            "source": source,
            "uri": uri,
            "duration_ms": durationMs,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: payload.compactMapValues { $0 }),
              let json = String(data: data, encoding: .utf8) else { return false }
        return json.withCString { unison_core_queue_add_music(handle, $0) }
    }

    @discardableResult
    func queueAction(_ action: String, id: String = "") -> Bool {
        action.withCString { aPtr in
            id.withCString { iPtr in
                unison_core_queue_action(handle, aPtr, iPtr)
            }
        }
    }

    @discardableResult
    func queueRemove(id: String) -> Bool {
        id.withCString { unison_core_queue_remove(handle, $0) }
    }

    func popHostEvent() -> HostControlEvent? {
        guard let ptr = unison_core_pop_host_event_json(handle) else { return nil }
        defer { unison_core_string_free(ptr) }
        let s = String(cString: ptr)
        guard !s.isEmpty, let data = s.data(using: .utf8) else { return nil }
        return try? JSONDecoder().decode(HostControlEvent.self, from: data)
    }
}
