import AVFoundation
import Network
import ReplayKit

/// iOS ReplayKit Broadcast Upload Extension (`UnisonBroadcast`).
/// Captures `RPSampleBufferType.audioApp` (non-DRM app audio: Safari/YouTube,
/// SoundCloud, podcasts, games, videos), supports both interleaved & multi-buffer
/// non-interleaved formats, resamples to canonical 48 kHz stereo f32 PCM, and
/// streams over loopback TCP (`127.0.0.1:43829`) into the main Unison app.
class SampleHandler: RPBroadcastSampleHandler {
    private var conn: NWConnection?
    private let queue = DispatchQueue(label: "com.unison.ios.broadcast-tx")

    override func broadcastStarted(withSetupInfo setupInfo: [String: NSObject]?) {
        let c = NWConnection(host: "127.0.0.1", port: 43829, using: .tcp)
        c.start(queue: queue)
        conn = c
    }

    override func broadcastFinished() {
        conn?.cancel()
        conn = nil
    }

    override func processSampleBuffer(_ sampleBuffer: CMSampleBuffer, with sampleBufferType: RPSampleBufferType) {
        guard sampleBufferType == .audioApp, let conn else { return }
        guard let desc = CMSampleBufferGetFormatDescription(sampleBuffer),
              let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(desc)?.pointee else { return }

        var neededSize = 0
        let sizeStatus = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sampleBuffer,
            bufferListSizeNeededOut: &neededSize,
            bufferListOut: nil,
            bufferListSize: 0,
            blockBufferAllocator: nil,
            blockBufferMemoryAllocator: nil,
            flags: 0,
            blockBufferOut: nil
        )
        guard sizeStatus == noErr, neededSize >= MemoryLayout<AudioBufferList>.size else { return }

        let rawABL = UnsafeMutableRawPointer.allocate(byteCount: neededSize, alignment: MemoryLayout<AudioBufferList>.alignment)
        defer { rawABL.deallocate() }
        let ablPtr = rawABL.assumingMemoryBound(to: AudioBufferList.self)

        var blockBuffer: CMBlockBuffer?
        let status = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sampleBuffer,
            bufferListSizeNeededOut: nil,
            bufferListOut: ablPtr,
            bufferListSize: neededSize,
            blockBufferAllocator: nil,
            blockBufferMemoryAllocator: nil,
            flags: 0,
            blockBufferOut: &blockBuffer
        )
        guard status == noErr else { return }

        let buffers = UnsafeMutableAudioBufferListPointer(ablPtr)
        guard let first = buffers.first, let firstData = first.mData, first.mDataByteSize > 0 else { return }

        let isFloat = (asbd.mFormatFlags & kAudioFormatFlagIsFloat) != 0
        let isNonInterleaved = (asbd.mFormatFlags & kAudioFormatFlagIsNonInterleaved) != 0
        let bits = Int(asbd.mBitsPerChannel)
        let channels = max(1, Int(asbd.mChannelsPerFrame))

        var stereo = [Float]()
        if isFloat && bits == 32 {
            if isNonInterleaved && buffers.count >= 2, let d1 = buffers[1].mData {
                let frames = min(Int(first.mDataByteSize), Int(buffers[1].mDataByteSize)) / 4
                let l = firstData.assumingMemoryBound(to: Float.self)
                let r = d1.assumingMemoryBound(to: Float.self)
                stereo.reserveCapacity(frames * 2)
                for i in 0..<frames {
                    stereo.append(l[i]); stereo.append(r[i])
                }
            } else {
                let ptr = firstData.assumingMemoryBound(to: Float.self)
                let frames = (Int(first.mDataByteSize) / 4) / channels
                stereo.reserveCapacity(frames * 2)
                for i in 0..<frames {
                    if channels == 1 {
                        let s = ptr[i]
                        stereo.append(s); stereo.append(s)
                    } else if isNonInterleaved {
                        stereo.append(ptr[i]); stereo.append(ptr[frames + i])
                    } else {
                        stereo.append(ptr[i * channels]); stereo.append(ptr[i * channels + 1])
                    }
                }
            }
        } else if !isFloat && bits == 16 {
            if isNonInterleaved && buffers.count >= 2, let d1 = buffers[1].mData {
                let frames = min(Int(first.mDataByteSize), Int(buffers[1].mDataByteSize)) / 2
                let l = firstData.assumingMemoryBound(to: Int16.self)
                let r = d1.assumingMemoryBound(to: Int16.self)
                stereo.reserveCapacity(frames * 2)
                for i in 0..<frames {
                    stereo.append(Float(l[i]) / 32768.0); stereo.append(Float(r[i]) / 32768.0)
                }
            } else {
                let ptr = firstData.assumingMemoryBound(to: Int16.self)
                let frames = (Int(first.mDataByteSize) / 2) / channels
                stereo.reserveCapacity(frames * 2)
                for i in 0..<frames {
                    let s0 = Float(ptr[i * channels]) / 32768.0
                    let s1 = channels > 1 ? Float(ptr[isNonInterleaved ? (frames + i) : (i * channels + 1)]) / 32768.0 : s0
                    stereo.append(s0); stereo.append(s1)
                }
            }
        }

        guard !stereo.isEmpty else { return }

        // Resample to canonical 48 kHz if ReplayKit delivered 44.1 kHz (or another rate).
        let srcRate = asbd.mSampleRate
        let out: [Float]
        if srcRate > 1000 && abs(srcRate - 48_000.0) > 1.0 {
            let inFrames = stereo.count / 2
            let ratio = srcRate / 48_000.0
            let outFrames = max(1, Int((Double(inFrames) / ratio).rounded(.down)))
            var resampled = [Float]()
            resampled.reserveCapacity(outFrames * 2)
            for i in 0..<outFrames {
                let pos = Double(i) * ratio
                let idx = min(inFrames - 1, Int(pos))
                let next = min(inFrames - 1, idx + 1)
                let frac = Float(pos - Double(idx))
                resampled.append(stereo[idx * 2] * (1 - frac) + stereo[next * 2] * frac)
                resampled.append(stereo[idx * 2 + 1] * (1 - frac) + stereo[next * 2 + 1] * frac)
            }
            out = resampled
        } else {
            out = stereo
        }

        let payload = out.withUnsafeBufferPointer { Data(buffer: $0) }
        conn.send(content: payload, completion: .contentProcessed { _ in })
    }
}
