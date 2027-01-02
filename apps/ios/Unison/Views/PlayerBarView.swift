import SwiftUI

struct PlayerBarView: View {
    @EnvironmentObject private var app: AppState

    private var np: NowPlayingInfo? { app.snapshot.now_playing }
    private var inSession: Bool { app.snapshot.mode == "client" || app.snapshot.mode == "host" }
    private var hasLocalYt: Bool { app.snapshot.mode != "client" && app.activeYouTubeVideoId != nil }
    private var canControl: Bool { inSession || hasLocalYt }
    private var isPlaying: Bool {
        if hasLocalYt { return app.activeYouTubePlaying }
        return np?.playing ?? (app.snapshot.rms > 0.015)
    }

    private var title: String {
        if let t = np?.title, !t.isEmpty { return t }
        return inSession ? "Live Audio" : "Nothing playing"
    }

    private var subtitle: String {
        if let np {
            let parts = [np.artist, UnisonTheme.sourceLabel(np.source)].compactMap { s -> String? in
                guard let s, !s.isEmpty else { return nil }
                return s
            }
            if !parts.isEmpty { return parts.joined(separator: " · ") }
        }
        return inSession ? app.snapshot.host_name : "Join a room to play"
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            SpectrumBarView(
                spectrum: app.snapshot.spectrum,
                playing: isPlaying,
                rgb: app.artworkColor,
                barCount: 38,
                opacity: 0.65
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))

            HStack(spacing: 11) {
                // Artwork
                Group {
                    if let urlStr = np?.artwork_url, let url = URL(string: urlStr) {
                        AsyncImage(url: url) { img in
                            img.resizable().scaledToFill()
                        } placeholder: {
                            Image(systemName: "music.note").foregroundStyle(UnisonTheme.textMuted)
                        }
                    } else {
                        Image(systemName: inSession ? "waveform" : "music.note")
                            .foregroundStyle(inSession ? UnisonTheme.emerald : UnisonTheme.textDim)
                    }
                }
                .frame(width: 44, height: 44)
                .background(Color.black.opacity(0.55))
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(UnisonTheme.borderStrong, lineWidth: 0.8))

                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 13, weight: .bold))
                        .foregroundStyle(.white)
                        .lineLimit(1)
                    Text(subtitle.uppercased())
                        .font(UnisonTheme.mono(9))
                        .tracking(0.8)
                        .foregroundStyle(UnisonTheme.textMuted)
                        .lineLimit(1)
                }

                Spacer(minLength: 4)

                HStack(spacing: 6) {
                    Button { app.remoteControl(action: "prev") } label: {
                        Image(systemName: "backward.fill")
                            .font(.system(size: 13))
                            .foregroundStyle(canControl ? .white : UnisonTheme.textDim)
                            .frame(width: 30, height: 36)
                    }
                    .disabled(!canControl)

                    Button { app.remoteControl(action: "play_pause") } label: {
                        Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                            .font(.system(size: 14))
                            .foregroundStyle(.black)
                            .frame(width: 38, height: 36)
                            .background(Capsule(style: .continuous).fill(canControl ? Color.white : Color.white.opacity(0.28)))
                    }
                    .disabled(!canControl)

                    Button { app.remoteControl(action: "next") } label: {
                        Image(systemName: "forward.fill")
                            .font(.system(size: 13))
                            .foregroundStyle(canControl ? .white : UnisonTheme.textDim)
                            .frame(width: 30, height: 36)
                    }
                    .disabled(!canControl)
                }
            }
            .padding(.horizontal, 12)
            .frame(height: 68)
        }
        .frame(height: 68)
        .liquidGlass(cornerRadius: 24, tintOpacity: 0.34, rimOpacity: 0.28)
    }
}
