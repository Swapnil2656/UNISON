import SwiftUI

/// Rounded-pill FFT spectrum bars inside the bottom Player Bar matching macOS `PlayerVisualizer`
/// (dynamically colored from the playing song's album banner).
struct SpectrumBarView: View {
    let spectrum: [Float]
    let playing: Bool
    let rgb: (Double, Double, Double)
    var barCount: Int = 54
    var opacity: Double = 0.54

    var body: some View {
        Canvas { ctx, size in
            guard playing else { return }
            let w = size.width
            let h = size.height
            let gap: CGFloat = 3
            let bw = max(2.2, (w - gap * CGFloat(barCount - 1)) / CGFloat(barCount))
            let color = Color(red: rgb.0 / 255, green: rgb.1 / 255, blue: rgb.2 / 255).opacity(opacity)

            for i in 0..<barCount {
                let pos = Float(i) / Float(max(1, barCount - 1))
                let val: Float
                if spectrum.isEmpty {
                    val = 0
                } else {
                    let f = pos * Float(spectrum.count - 1)
                    let lo = Int(floor(f))
                    let hi = min(spectrum.count - 1, lo + 1)
                    let frac = f - Float(lo)
                    val = spectrum[lo] * (1 - frac) + spectrum[hi] * frac
                }
                let bh = max(0, CGFloat(val) * (h - 2))
                guard bh >= 0.8 else { continue }
                let r = min(bw * 0.5, bh)
                let rect = CGRect(x: CGFloat(i) * (bw + gap), y: h - bh, width: bw, height: bh)
                let path = Path(roundedRect: rect, cornerRadii: .init(topLeading: r, topTrailing: r))
                ctx.fill(path, with: .color(color))
            }
        }
        .allowsHitTesting(false)
    }
}

/// Exact macOS 32-band logarithmic FFT Spectrum Analyzer (`DjModeView.tsx` bottom card):
/// dB gridlines (0..-60), color-coded Bass (#ff2d55) / Mid (#ff9f0a) / High (#22e58b),
/// rounded pill bars + white peak-hold caps + exact EQ frequency axis labels.
struct MacSpectrumAnalyzerView: View {
    let spectrum: [Float]
    let playing: Bool

    @State private var peaks: [Float] = Array(repeating: 0, count: 32)
    @State private var smooth: [Float] = Array(repeating: 0, count: 32)

    private static let freqLabels: [(Int, String)] = [
        (0, "30"), (5, "80"), (8, "150"), (14, "500"),
        (18, "1k"), (23, "3k"), (27, "6.5k"), (31, "16k"),
    ]

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30.0)) { _ in
            Canvas { ctx, size in
                let padL: CGFloat = 28
                let padB: CGFloat = 18
                let top: CGFloat = 4
                let plotW = max(1, size.width - padL - 4)
                let plotH = max(1, size.height - padB - 6)

                // dB reference gridlines
                for db in [0, -15, -30, -45, -60] {
                    let y = top + CGFloat(0 - db) / 60.0 * plotH
                    var line = Path()
                    line.move(to: CGPoint(x: padL, y: y))
                    line.addLine(to: CGPoint(x: padL + plotW, y: y))
                    ctx.stroke(line, with: .color(Color.white.opacity(db == 0 ? 0.22 : 0.08)), lineWidth: 1)

                    let label = db == 0 ? "0dB" : "\(db)"
                    ctx.draw(
                        Text(label).font(UnisonTheme.mono(8)).foregroundColor(UnisonTheme.textDim),
                        at: CGPoint(x: padL - 4, y: y),
                        anchor: .trailing
                    )
                }

                // 32 rounded pill bars with white peak-hold caps
                let bands = 32
                let gap: CGFloat = 2.5
                let bw = max(2, (plotW - gap * CGFloat(bands - 1)) / CGFloat(bands))
                for i in 0..<bands {
                    let level = max(0, min(1, smooth[i]))
                    let x = padL + CGFloat(i) * (bw + gap)
                    let bh = CGFloat(level) * plotH
                    if bh >= 1 {
                        let color: Color = i < 10 ? UnisonTheme.bassRed : (i < 22 ? UnisonTheme.midAmber : UnisonTheme.emerald)
                        let r = min(bw * 0.5, bh)
                        let rect = CGRect(x: x, y: top + plotH - bh, width: bw, height: bh)
                        ctx.fill(Path(roundedRect: rect, cornerRadii: .init(topLeading: r, topTrailing: r)), with: .color(color))
                    }
                    let ph = CGFloat(max(level, peaks[i])) * plotH
                    if ph >= 1.5 {
                        let cap = CGRect(x: x, y: top + plotH - ph - 2, width: bw, height: 1.5)
                        ctx.fill(Path(roundedRect: cap, cornerRadius: 0.75), with: .color(.white.opacity(0.9)))
                    }
                }

                // Frequency labels
                for (pos, text) in Self.freqLabels {
                    let x = padL + CGFloat(pos) * (bw + gap) + bw * 0.5
                    ctx.draw(
                        Text(text).font(UnisonTheme.mono(8)).foregroundColor(UnisonTheme.textDim),
                        at: CGPoint(x: x, y: top + plotH + 4),
                        anchor: .top
                    )
                }
            }
        }
        .onChange(of: spectrum) { _, next in
            for i in 0..<min(32, next.count) {
                let target = playing ? max(0, min(1, next[i])) : 0
                smooth[i] += (target - smooth[i]) * (target > smooth[i] ? 0.55 : 0.22)
                peaks[i] = max(smooth[i], max(0, peaks[i] - 0.018))
            }
        }
        .onChange(of: playing) { _, isNowPlaying in
            if !isNowPlaying {
                for i in 0..<32 {
                    smooth[i] *= 0.25
                    peaks[i] *= 0.25
                }
            }
        }
        .allowsHitTesting(false)
    }
}
