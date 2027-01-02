import SwiftUI

/// Continuous acid-lime → emerald parallel wave ribbon matching desktop `HeroGraffiti`.
/// Idle: rounded-U Unison wave mark. Playing: live 32-band FFT sculpted ribbons.
struct RibbonWaveView: View {
    let spectrum: [Float]
    let rms: Float
    let playing: Bool

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30.0)) { timeline in
            let now = timeline.date.timeIntervalSinceReferenceDate
            Canvas { ctx, size in
                let w = size.width
                let h = size.height
                let strands = 6
                let steps = 96
                let amp = playing ? max(0.18, min(1.0, Double(rms) * 1.6)) : 0.0
                let baselineY = h * 0.56
                let logoW = min(w * 0.52, 260)
                let logoH = min(h * 0.52, 110)
                let centerX = w - logoW * 0.58

                for k in 0..<strands {
                    let frac = Double(k) / Double(strands - 1)
                    let phase = Double(k) * 0.42
                    var path = Path()
                    for i in 0...steps {
                        let u = Double(i) / Double(steps)
                        let x = u * w
                        let s = (x - centerX) / (logoW * 0.5)
                        let a = abs(s)
                        let valley = exp(-pow(a / 0.28, 2.4))
                        let crestPos = 0.42 + frac * 0.14
                        let crestWidth = 0.31 + frac * 0.08
                        let crest = exp(-pow((a - crestPos) / crestWidth, 2))
                        let baseShift = (frac - 0.5) * 30
                        let logoEnv = exp(-pow(a / 1.05, 4))
                        let logoY = baselineY + baseShift * (0.28 + 0.72 * logoEnv) + ((0.52 - frac * 0.12) * logoH * valley - (0.68 - frac * 0.32) * logoH * crest) * logoEnv

                        let specIdx = min(max(0, Int(u * Double(max(1, spectrum.count - 1)))), max(0, spectrum.count - 1))
                        let fft = spectrum.isEmpty ? amp : Double(spectrum[specIdx])
                        let localEnergy = max(0.08, min(1.1, fft * 0.8 + amp * 0.45))
                        let waveAmp = (0.55 + 0.45 * sin(frac * .pi)) * (h * 0.38) * localEnergy
                        let waveY = h * 0.5 + (frac - 0.5) * 22 + (sin(u * (4.0 + frac * 1.4) - now * 2.8 + phase) * 0.72 + cos(u * 7.2 + now * 1.8 - phase) * 0.28) * waveAmp * (0.35 + 0.65 * pow(u, 0.72))

                        let y = playing ? waveY : (logoY + sin(now * 1.4 + frac) * 1.2)
                        if i == 0 { path.move(to: CGPoint(x: x, y: y)) }
                        else { path.addLine(to: CGPoint(x: x, y: y)) }
                    }

                    let color: Color = k == 0 ? UnisonTheme.lime : (k < 3 ? Color(red: 110/255, green: 245/255, blue: 78/255) : UnisonTheme.emerald)
                    let alpha = 0.88 - frac * 0.42
                    ctx.stroke(
                        path,
                        with: .linearGradient(
                            Gradient(colors: [color.opacity(alpha * 0.3), color.opacity(alpha), color.opacity(alpha * 0.65)]),
                            startPoint: .zero,
                            endPoint: CGPoint(x: w, y: 0)
                        ),
                        style: StrokeStyle(lineWidth: 2.8 - frac * 1.2, lineCap: .round, lineJoin: .round)
                    )
                }
            }
        }
        .allowsHitTesting(false)
    }
}
