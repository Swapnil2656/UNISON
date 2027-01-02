import Foundation
import Network

/// Receives 48 kHz interleaved stereo f32 PCM frames from the `UnisonBroadcast`
/// ReplayKit Broadcast Upload Extension over local loopback TCP (`127.0.0.1:43829`)
/// and feeds them directly into `unison_core_push_host_audio`.
final class ReplayKitAudioReceiver {
    static let port: NWEndpoint.Port = 43829
    private var listener: NWListener?
    private var activeConnection: NWConnection?
    private let queue = DispatchQueue(label: "com.unison.ios.replaykit-rx")
    private var remainder = Data()
    private let onAudio: ([Float]) -> Void

    init(onAudio: @escaping ([Float]) -> Void) {
        self.onAudio = onAudio
    }

    func start() {
        stop()
        guard let listener = try? NWListener(using: .tcp, on: Self.port) else { return }
        listener.newConnectionHandler = { [weak self] conn in
            self?.handle(conn)
        }
        listener.start(queue: queue)
        self.listener = listener
    }

    func stop() {
        activeConnection?.cancel()
        activeConnection = nil
        listener?.cancel()
        listener = nil
        remainder.removeAll(keepingCapacity: false)
    }

    private func handle(_ conn: NWConnection) {
        activeConnection?.cancel()
        activeConnection = conn
        remainder.removeAll(keepingCapacity: false)
        conn.start(queue: queue)
        receiveLoop(conn)
    }

    private func receiveLoop(_ conn: NWConnection) {
        conn.receive(minimumIncompleteLength: 4, maximumLength: 16384) { [weak self] data, _, isComplete, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.remainder.append(data)
                let floatBytes = MemoryLayout<Float>.size
                let frameBytes = floatBytes * 2
                let usable = (self.remainder.count / frameBytes) * frameBytes
                if usable > 0 {
                    let count = usable / floatBytes
                    let chunk = self.remainder.prefix(usable)
                    var floats = [Float](repeating: 0, count: count)
                    _ = floats.withUnsafeMutableBytes { dest in
                        chunk.copyBytes(to: dest)
                    }
                    self.remainder.removeFirst(usable)
                    self.onAudio(floats)
                }
            }
            if isComplete || error != nil {
                conn.cancel()
                return
            }
            self.receiveLoop(conn)
        }
    }
}
