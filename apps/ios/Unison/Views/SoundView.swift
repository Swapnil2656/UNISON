import SwiftUI

/// Exact macOS Sound Deck (`DjModeView.tsx`):
/// - 3-Band Vertical EQ Mixer (Bass 150Hz, Mid 1kHz, Treble 6.5kHz) + Vol fader
/// - Exact macOS Preset strip (FLAT | BASS | CLUB | VOCAL | LIM | MUTE)
/// - Exact macOS 32-band color-coded FFT Spectrum Analyzer pinned at bottom
struct SoundView: View {
    @EnvironmentObject private var app: AppState

    private var isLiveSession: Bool {
        app.snapshot.mode == "client" || app.snapshot.mode == "host"
    }

    private var isPlaying: Bool {
        (app.snapshot.now_playing?.playing ?? false) || app.snapshot.rms > 0.015
    }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(spacing: 10) {
                WirePanel(padding: 13) {
                    VStack(alignment: .leading, spacing: 11) {
                        SectionTag(index: "03", label: "TONE & VOLUME", title: "SOUND CONTROLS", badge: isLiveSession || isPlaying ? "LIVE" : "READY")

                        Text("Slide up to boost or down to soften. Double-tap any slider to reset.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(UnisonTheme.textMuted)

                        // Exact 4-column Vertical Club Mixer matching macOS
                        HStack(spacing: 0) {
                            VerticalEQFader(
                                label: "BASS",
                                sub: "150Hz",
                                value: Binding(
                                    get: { app.eqSettings.low_db },
                                    set: { v in
                                        var next = app.eqSettings
                                        next.low_db = v
                                        app.applyEq(next, preset: "CUSTOM")
                                    }
                                ),
                                range: -15...15,
                                step: 0.5,
                                color: UnisonTheme.bassRed,
                                bipolar: true,
                                formatValue: { $0 > 0 ? String(format: "+%.1f", $0) : String(format: "%.1f", $0) },
                                onReset: {
                                    var next = app.eqSettings
                                    next.low_db = 0
                                    app.applyEq(next, preset: "CUSTOM")
                                }
                            )
                            Divider().overlay(UnisonTheme.border)
                            VerticalEQFader(
                                label: "MID",
                                sub: "1kHz",
                                value: Binding(
                                    get: { app.eqSettings.mid_db },
                                    set: { v in
                                        var next = app.eqSettings
                                        next.mid_db = v
                                        app.applyEq(next, preset: "CUSTOM")
                                    }
                                ),
                                range: -15...15,
                                step: 0.5,
                                color: UnisonTheme.midAmber,
                                bipolar: true,
                                formatValue: { $0 > 0 ? String(format: "+%.1f", $0) : String(format: "%.1f", $0) },
                                onReset: {
                                    var next = app.eqSettings
                                    next.mid_db = 0
                                    app.applyEq(next, preset: "CUSTOM")
                                }
                            )
                            Divider().overlay(UnisonTheme.border)
                            VerticalEQFader(
                                label: "TREBLE",
                                sub: "6.5kHz",
                                value: Binding(
                                    get: { app.eqSettings.high_db },
                                    set: { v in
                                        var next = app.eqSettings
                                        next.high_db = v
                                        app.applyEq(next, preset: "CUSTOM")
                                    }
                                ),
                                range: -15...15,
                                step: 0.5,
                                color: UnisonTheme.emerald,
                                bipolar: true,
                                formatValue: { $0 > 0 ? String(format: "+%.1f", $0) : String(format: "%.1f", $0) },
                                onReset: {
                                    var next = app.eqSettings
                                    next.high_db = 0
                                    app.applyEq(next, preset: "CUSTOM")
                                }
                            )
                            Divider().overlay(UnisonTheme.border)
                            VerticalEQFader(
                                label: "VOL",
                                sub: "SPKR",
                                value: Binding(
                                    get: { app.localVolume * 100 },
                                    set: { v in
                                        app.setVolume(v / 100)
                                    }
                                ),
                                range: 0...100,
                                step: 1,
                                color: .white,
                                bipolar: false,
                                formatValue: { "\(Int($0))%" },
                                onReset: {
                                    app.setVolume(1.0)
                                }
                            )
                        }
                        .frame(height: 196)

                        // Exact macOS Preset strip: FLAT | BASS | CLUB | VOCAL | LIM | MUTE
                        HStack(spacing: 5) {
                            ForEach(EqSettings.presets, id: \.0) { preset in
                                let selected = app.activePreset == preset.0
                                Button {
                                    app.applyEq(preset.1, preset: preset.0)
                                } label: {
                                    Text(preset.0)
                                        .font(UnisonTheme.mono(9.5, weight: .bold))
                                        .foregroundStyle(selected ? .black : .white.opacity(0.85))
                                        .frame(maxWidth: .infinity)
                                        .frame(height: 34)
                                        .background(Capsule().fill(selected ? Color.white : Color.black.opacity(0.4)))
                                        .overlay(Capsule().stroke(selected ? Color.white : UnisonTheme.borderStrong, lineWidth: 0.8))
                                }
                            }
                            Button {
                                var next = app.eqSettings
                                next.limiter_enabled.toggle()
                                app.applyEq(next, preset: app.activePreset)
                            } label: {
                                Text("LIM")
                                    .font(UnisonTheme.mono(9.5, weight: .bold))
                                    .foregroundStyle(app.eqSettings.limiter_enabled ? .black : UnisonTheme.textMuted)
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 34)
                                    .background(Capsule().fill(app.eqSettings.limiter_enabled ? UnisonTheme.emerald : Color.black.opacity(0.4)))
                                    .overlay(Capsule().stroke(app.eqSettings.limiter_enabled ? UnisonTheme.emerald : UnisonTheme.borderStrong, lineWidth: 0.8))
                            }
                            Button {
                                app.setMuted(!app.snapshot.local_muted)
                            } label: {
                                Image(systemName: app.snapshot.local_muted ? "speaker.slash.fill" : "speaker.wave.2.fill")
                                    .font(.system(size: 12))
                                    .foregroundStyle(app.snapshot.local_muted ? UnisonTheme.bassRed : .white)
                                    .frame(width: 38, height: 34)
                                    .background(Capsule().fill(Color.black.opacity(0.4)))
                                    .overlay(Capsule().stroke(app.snapshot.local_muted ? UnisonTheme.bassRed : UnisonTheme.borderStrong, lineWidth: 0.8))
                            }
                        }
                    }
                }

                // Bottom pinned Spectrum Analyzer (exact macOS styling)
                WirePanel(padding: 12) {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text("LIVE SOUND LEVELS")
                                .font(UnisonTheme.mono(9.5, weight: .bold))
                                .tracking(1.3)
                                .foregroundStyle(UnisonTheme.textMuted)
                            Spacer()
                            Text("Bass · Voice · Treble")
                                .font(.system(size: 10))
                                .foregroundStyle(UnisonTheme.textDim)
                        }
                        MacSpectrumAnalyzerView(
                            spectrum: app.snapshot.spectrum,
                            playing: isPlaying
                        )
                        .frame(height: 124)
                        .padding(8)
                        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.black.opacity(0.48)))
                        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(UnisonTheme.border, lineWidth: 0.7))
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
        }
    }
}

private struct VerticalEQFader: View {
    let label: String
    let sub: String
    @Binding var value: Float
    let range: ClosedRange<Float>
    let step: Float
    let color: Color
    let bipolar: Bool
    let formatValue: (Float) -> String
    let onReset: () -> Void

    var body: some View {
        let ratio = CGFloat((value - range.lowerBound) / (range.upperBound - range.lowerBound))
        VStack(spacing: 8) {
            Text(formatValue(value))
                .font(UnisonTheme.mono(10.5, weight: .bold))
                .foregroundStyle(.white)
                .monospacedDigit()

            GeometryReader { geo in
                let h = geo.size.height
                let w = geo.size.width
                let clamped = max(0, min(1, ratio))
                let fillBottom = bipolar ? min(0.5, clamped) * h : 0
                let fillHeight = bipolar ? abs(clamped - 0.5) * h : clamped * h
                let knobY = (1 - clamped) * h

                ZStack {
                    // Tick marks
                    VStack {
                        ForEach(0..<7, id: \.self) { idx in
                            HStack {
                                Rectangle().fill(idx == 3 ? Color.white.opacity(0.6) : Color.white.opacity(0.2))
                                    .frame(width: idx == 3 ? 10 : 6, height: 1)
                                Spacer()
                                Rectangle().fill(idx == 3 ? Color.white.opacity(0.6) : Color.white.opacity(0.2))
                                    .frame(width: idx == 3 ? 10 : 6, height: 1)
                            }
                            if idx < 6 { Spacer() }
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 6)

                    // Track groove
                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                        .fill(Color.black.opacity(0.65))
                        .frame(width: 7, height: h)
                        .overlay(RoundedRectangle(cornerRadius: 4).stroke(Color.white.opacity(0.18), lineWidth: 0.7))

                    // Colored active fill
                    VStack {
                        Spacer(minLength: 0)
                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                            .fill(color)
                            .frame(width: 5, height: max(2, fillHeight))
                            .padding(.bottom, fillBottom)
                    }
                    .frame(height: h)

                    // Glass fader cap
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .fill(Color.white)
                        .frame(width: 34, height: 14)
                        .overlay(Rectangle().fill(color).frame(height: 2))
                        .shadow(color: color.opacity(0.45), radius: 6, y: 0)
                        .position(x: w / 2, y: knobY)
                }
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { g in
                            let r = Float(1 - max(0, min(1, g.location.y / max(1, h))))
                            let raw = range.lowerBound + r * (range.upperBound - range.lowerBound)
                            let snapped = (raw / step).rounded() * step
                            value = max(range.lowerBound, min(range.upperBound, snapped))
                        }
                )
                .onTapGesture(count: 2) { onReset() }
            }
            .frame(height: 128)

            VStack(spacing: 1) {
                Text(label)
                    .font(UnisonTheme.mono(10, weight: .bold))
                    .foregroundStyle(.white)
                Text(sub)
                    .font(UnisonTheme.mono(8.5))
                    .foregroundStyle(UnisonTheme.textDim)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 4)
    }
}
