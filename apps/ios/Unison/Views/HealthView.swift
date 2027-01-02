import SwiftUI

struct HealthView: View {
    @EnvironmentObject private var app: AppState

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(spacing: 14) {
                WirePanel {
                    VStack(alignment: .leading, spacing: 10) {
                        SectionTag(index: "05", label: "STATUS", title: "CONNECTION INFO", badge: app.snapshot.connected ? "ONLINE" : "READY")

                        Text("Quick details about your speaker connection and sound quality.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(UnisonTheme.textMuted)
                            .padding(.bottom, 4)

                        row("STATUS", app.snapshot.mode == "client" ? "Listening" : app.snapshot.mode == "host" ? "Hosting" : "Ready")
                        if !app.snapshot.code.isEmpty && (app.snapshot.mode == "client" || app.snapshot.mode == "host") {
                            row("ROOM CODE", UnisonTheme.spacedCode(app.snapshot.code))
                        }
                        if app.snapshot.mode == "host" {
                            row("CONNECTED SPEAKERS", "\(app.snapshot.host_clients)")
                        }
                        row("CONNECTION", app.snapshot.transport.isEmpty ? "Not connected" : (app.snapshot.transport == "relay" ? "Internet (Relay)" : "Same Wi-Fi"))
                        row("SYNC STATE", app.snapshot.mode == "host" ? "Host Clock (Master)" : app.snapshot.sync_state.capitalized)
                        row("PRIVACY LOCK", app.snapshot.encrypted ? "Protected (Encrypted)" : "Off")
                        if app.snapshot.mode != "host" {
                            row("TIMING MATCH", String(format: "%.2f ms", app.snapshot.offset_ms))
                            row("NETWORK DELAY", String(format: "%.1f ms", app.snapshot.rtt_ms))
                            row("AUDIO BUFFER", String(format: "%.0f ms", app.snapshot.buffer_ms))
                        }
                        row("SPEAKER OUTPUT", app.routeName)
                        row("SPEAKER DELAY", String(format: "%.1f ms", app.outputLatencyMs))
                        if app.snapshot.mode != "host" {
                            row("AUDIO RECEIVED", "\(app.snapshot.packets_received) chunks")
                            row("SKIPPED AUDIO", "\(app.snapshot.packets_dropped)")
                        }
                        row("SOUND QUALITY", "Studio Stereo (48 kHz)")
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
        }
    }

    private func row(_ key: String, _ val: String) -> some View {
        HStack {
            Text(key)
                .font(UnisonTheme.mono(9.5))
                .foregroundStyle(UnisonTheme.textMuted)
            Spacer()
            Text(val)
                .font(UnisonTheme.mono(10, weight: .bold))
                .foregroundStyle(.white)
        }
        .padding(.vertical, 7)
        .overlay(Rectangle().fill(UnisonTheme.border).frame(height: 0.7), alignment: .bottom)
    }
}
