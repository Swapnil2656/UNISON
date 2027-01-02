import SwiftUI

/// Exact macOS `AmbientBottomGlow` — covers bottom 50% of screen behind glass UI,
/// dynamically tinted by the active song's album artwork color and pulsing to live RMS/bass.
struct AmbientGlowView: View {
    let rgb: (Double, Double, Double)
    let rms: Float
    let playing: Bool

    var body: some View {
        let level = playing ? max(0.32, min(1.0, Double(rms) * 1.9)) : 0.0
        let color = Color(red: rgb.0 / 255, green: rgb.1 / 255, blue: rgb.2 / 255)
        GeometryReader { geo in
            let halfH = geo.size.height * 0.52
            ZStack(alignment: .bottom) {
                LinearGradient(
                    stops: [
                        .init(color: color.opacity(0.20 + level * 0.24), location: 0.0),
                        .init(color: color.opacity(0.08 + level * 0.14), location: 0.42),
                        .init(color: .clear, location: 1.0),
                    ],
                    startPoint: .bottom,
                    endPoint: .top
                )
                .frame(width: geo.size.width, height: halfH)

                EllipticalGradient(
                    stops: [
                        .init(color: color.opacity(0.28 + level * 0.36), location: 0.0),
                        .init(color: color.opacity(0.14 + level * 0.20), location: 0.42),
                        .init(color: .clear, location: 0.96),
                    ],
                    center: .bottom,
                    startRadiusFraction: 0.0,
                    endRadiusFraction: 0.98
                )
                .frame(width: geo.size.width, height: halfH)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
        }
        .opacity(playing ? 1 : 0)
        .animation(.easeOut(duration: 0.28), value: playing)
        .allowsHitTesting(false)
        .ignoresSafeArea()
    }
}
