import SwiftUI

/// Unison Dark Liquid Glass design tokens preserving the exact macOS color identity:
/// pure black `#000000`, acid-lime `#b8ff00`, emerald `#22e58b`, bass `#ff2d55`, mid `#ff9f0a`.
enum UnisonTheme {
    static let bg = Color.black
    static let border = Color.white.opacity(0.14)
    static let borderStrong = Color.white.opacity(0.24)
    static let emerald = Color(red: 34/255, green: 229/255, blue: 139/255) // #22e58b
    static let lime = Color(red: 184/255, green: 255/255, blue: 0)         // #b8ff00
    static let bassRed = Color(red: 1.0, green: 45/255, blue: 85/255)      // #ff2d55
    static let midAmber = Color(red: 1.0, green: 159/255, blue: 10/255)    // #ff9f0a
    static let danger = bassRed
    static let textPrimary = Color.white
    static let textMuted = Color.white.opacity(0.62)
    static let textDim = Color.white.opacity(0.40)

    static let defaultRgb: (Double, Double, Double) = (34, 229, 139)

    static func mono(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight, design: .monospaced)
    }

    static func formatTime(_ ms: UInt64) -> String {
        let total = Int(ms / 1000)
        return String(format: "%02d:%02d", total / 60, total % 60)
    }

    static func spacedCode(_ code: String) -> String {
        let clean = code.filter { !$0.isWhitespace }
        guard clean.count >= 4 else { return clean }
        let split = (clean.count + 1) / 2
        let idx = clean.index(clean.startIndex, offsetBy: split)
        return "\(clean[..<idx]) \(clean[idx...])"
    }

    static func sourceLabel(_ src: String) -> String {
        switch src {
        case "spotify": return "Spotify"
        case "apple_music": return "Apple Music"
        case "youtube_music": return "YT Music"
        case "youtube_embed": return "YouTube Music"
        case "youtube": return "YouTube"
        case "soundcloud": return "SoundCloud"
        case "vlc": return "VLC"
        case "quicktime": return "QuickTime"
        case "system_audio": return "System Audio"
        case "file": return "Local File"
        case "upload": return "Shared"
        case "link": return "Link"
        default: return src.isEmpty ? "Host" : src
        }
    }
}

/// Reusable Liquid Glass surface modifier (frosted refraction + obsidian tint + specular rim).
struct LiquidGlassModifier: ViewModifier {
    var cornerRadius: CGFloat = 22
    var tintOpacity: Double = 0.24
    var rimOpacity: Double = 0.22

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        content
            .background {
                ZStack {
                    shape.fill(Color.black.opacity(tintOpacity))
                    shape.fill(
                        LinearGradient(
                            colors: [Color.white.opacity(0.07), Color.clear, Color.white.opacity(0.02)],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                    )
                }
            }
            .clipShape(shape)
            .overlay {
                shape.stroke(
                    LinearGradient(
                        colors: [
                            Color.white.opacity(rimOpacity * 1.35),
                            Color.white.opacity(rimOpacity * 0.45),
                            Color.white.opacity(rimOpacity * 0.18),
                            Color.white.opacity(rimOpacity * 0.7),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    ),
                    lineWidth: 0.9
                )
            }
            .shadow(color: Color.black.opacity(0.35), radius: 14, x: 0, y: 6)
    }
}

extension View {
    func liquidGlass(cornerRadius: CGFloat = 22, tintOpacity: Double = 0.28, rimOpacity: Double = 0.22) -> some View {
        modifier(LiquidGlassModifier(cornerRadius: cornerRadius, tintOpacity: tintOpacity, rimOpacity: rimOpacity))
    }
}

func dismissKeyboard() {
    UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
}

struct WirePanel<Content: View>: View {
    var padding: CGFloat = 16
    var cornerRadius: CGFloat = 22
    @ViewBuilder var content: () -> Content

    var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .liquidGlass(cornerRadius: cornerRadius)
    }
}

struct WirePrimaryButtonStyle: ButtonStyle {
    var color: Color = UnisonTheme.emerald
    var fg: Color = .black

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(UnisonTheme.mono(12, weight: .bold))
            .tracking(1.4)
            .foregroundStyle(fg)
            .frame(maxWidth: .infinity)
            .frame(height: 46)
            .background {
                Capsule(style: .continuous)
                    .fill(configuration.isPressed ? color.opacity(0.82) : color)
                    .overlay(
                        Capsule(style: .continuous)
                            .stroke(Color.white.opacity(0.35), lineWidth: 0.7)
                    )
            }
            .shadow(color: color.opacity(0.28), radius: 12, x: 0, y: 4)
            .scaleEffect(configuration.isPressed ? 0.98 : 1.0)
            .animation(.easeOut(duration: 0.14), value: configuration.isPressed)
    }
}

struct WireOutlineButtonStyle: ButtonStyle {
    var border: Color = UnisonTheme.borderStrong
    var fg: Color = .white

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(UnisonTheme.mono(10.5, weight: .semibold))
            .tracking(1.1)
            .foregroundStyle(fg)
            .padding(.horizontal, 14)
            .frame(height: 36)
            .background {
                Capsule(style: .continuous)
                    .fill(.ultraThinMaterial)
                    .overlay(Capsule(style: .continuous).fill(Color.black.opacity(0.32)))
                    .overlay(Capsule(style: .continuous).stroke(border, lineWidth: 0.9))
            }
            .scaleEffect(configuration.isPressed ? 0.97 : 1.0)
            .animation(.easeOut(duration: 0.12), value: configuration.isPressed)
    }
}

struct SectionTag: View {
    let index: String
    let label: String
    let title: String
    var badge: String? = nil
    var badgeColor: Color = UnisonTheme.emerald

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text("\(index) // \(label)")
                    .font(UnisonTheme.mono(9.5, weight: .semibold))
                    .tracking(1.6)
                    .foregroundStyle(UnisonTheme.textMuted)
                Spacer()
                if let badge {
                    Text(badge)
                        .font(UnisonTheme.mono(9, weight: .bold))
                        .tracking(1.2)
                        .foregroundStyle(badgeColor)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 3.5)
                        .background(Capsule().fill(badgeColor.opacity(0.14)))
                        .overlay(Capsule().stroke(badgeColor.opacity(0.55), lineWidth: 0.8))
                }
            }
            Text(title)
                .font(.system(size: 19, weight: .bold))
                .foregroundStyle(.white)
        }
    }
}
