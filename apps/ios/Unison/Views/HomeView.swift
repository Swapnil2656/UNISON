import CoreImage.CIFilterBuiltins
import SwiftUI

struct HomeView: View {
    @EnvironmentObject private var app: AppState
    @State private var trimDraft: Double = 0
    @State private var showCustomRelay = false
    @FocusState private var focusedField: Field?

    private enum Field: Hashable {
        case joinCode
        case relayURL
    }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(spacing: 14) {
                if app.snapshot.mode == "client" {
                    listeningView
                } else if app.snapshot.mode == "host" {
                    hostingView
                } else {
                    idleView
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 6)
        }
        .scrollDismissesKeyboard(.interactively)
        .onAppear {
            trimDraft = Double(app.snapshot.trim_ms)
        }
        .onDisappear {
            focusedField = nil
        }
    }

    private var idleView: some View {
        VStack(spacing: 10) {
            // 01 // Receive — Join a Room (Liquid Glass)
            WirePanel(padding: 13) {
                VStack(alignment: .leading, spacing: 10) {
                    SectionTag(index: "01", label: "LISTEN", title: "JOIN A ROOM")

                    Text("Enter the 5-digit code from another device, or scan its QR code to play the same music together.")
                        .font(.system(size: 12))
                        .foregroundStyle(UnisonTheme.textMuted)

                    VStack(alignment: .leading, spacing: 6) {
                        Text("ROOM CODE")
                            .font(UnisonTheme.mono(9.5))
                            .tracking(1.4)
                            .foregroundStyle(UnisonTheme.textMuted)
                        TextField("48213", text: $app.joinCode)
                            .keyboardType(.numberPad)
                            .focused($focusedField, equals: .joinCode)
                            .font(UnisonTheme.mono(28, weight: .bold))
                            .tracking(8)
                            .multilineTextAlignment(.center)
                            .foregroundStyle(.white)
                            .frame(maxWidth: .infinity)
                            .frame(height: 50)
                            .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.black.opacity(0.42)))
                            .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(focusedField == .joinCode ? UnisonTheme.emerald.opacity(0.75) : UnisonTheme.borderStrong, lineWidth: 0.9))
                            .contentShape(Rectangle())
                            .simultaneousGesture(TapGesture().onEnded {
                                focusedField = .joinCode
                            })
                    }

                    // Collapsed optional server setting
                    DisclosureGroup(isExpanded: $showCustomRelay) {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Only change this if you use your own server.")
                                .font(.system(size: 10.5))
                                .foregroundStyle(UnisonTheme.textDim)
                            TextField("wss://syncspeaker-relay.onrender.com", text: $app.customRelayURL)
                                .focused($focusedField, equals: .relayURL)
                                .autocorrectionDisabled()
                                .textInputAutocapitalization(.never)
                                .font(UnisonTheme.mono(10.5))
                                .foregroundStyle(UnisonTheme.textMuted)
                                .padding(.horizontal, 12)
                                .frame(maxWidth: .infinity)
                                .frame(height: 36)
                                .background(Capsule().fill(Color.black.opacity(0.38)))
                                .overlay(Capsule().stroke(focusedField == .relayURL ? UnisonTheme.emerald.opacity(0.75) : UnisonTheme.border, lineWidth: 0.8))
                                .contentShape(Rectangle())
                                .simultaneousGesture(TapGesture().onEnded {
                                    focusedField = .relayURL
                                })
                        }
                        .padding(.top, 8)
                    } label: {
                        Text("ADVANCED CONNECTION")
                            .font(UnisonTheme.mono(9.5, weight: .semibold))
                            .tracking(1.3)
                            .foregroundStyle(UnisonTheme.textDim)
                    }
                    .tint(UnisonTheme.textMuted)

                    if let err = app.snapshot.error {
                        Text(err)
                            .font(UnisonTheme.mono(10.5))
                            .foregroundStyle(UnisonTheme.danger)
                    }

                    HStack(spacing: 10) {
                        Button {
                            focusedField = nil
                            dismissKeyboard()
                            app.joinRoom()
                        } label: {
                            HStack(spacing: 6) {
                                Text(app.snapshot.mode == "starting" ? "CONNECTING…" : "JOIN ROOM")
                                Image(systemName: "arrow.up.right")
                            }
                        }
                        .buttonStyle(WirePrimaryButtonStyle())

                        Button {
                            focusedField = nil
                            dismissKeyboard()
                            app.showQRScanner = true
                        } label: {
                            Image(systemName: "qrcode.viewfinder")
                                .font(.system(size: 19))
                                .foregroundStyle(.white)
                                .frame(width: 48, height: 46)
                                .liquidGlass(cornerRadius: 23, tintOpacity: 0.45, rimOpacity: 0.3)
                        }
                    }
                }
            }

            // Rooms Near You (Bonjour + mDNS)
            WirePanel(padding: 0) {
                VStack(spacing: 0) {
                    HStack {
                        Text("NEARBY ROOMS (\(app.allRooms.count))")
                            .font(UnisonTheme.mono(9.5, weight: .bold))
                            .tracking(1.4)
                            .foregroundStyle(UnisonTheme.textMuted)
                        Spacer()
                        Button {
                            app.scanLAN()
                        } label: {
                            HStack(spacing: 4) {
                                Image(systemName: "arrow.clockwise")
                                Text(app.discovery.scanning ? "SCANNING" : "SCAN")
                            }
                            .font(UnisonTheme.mono(9.5, weight: .semibold))
                            .foregroundStyle(.white)
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 13)
                    .overlay(Rectangle().fill(UnisonTheme.border).frame(height: 0.7), alignment: .bottom)

                    if app.allRooms.isEmpty {
                        Text("No rooms found on your Wi-Fi yet.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(UnisonTheme.textDim)
                            .padding(.vertical, 12)
                            .frame(maxWidth: .infinity)
                    } else {
                        ForEach(app.allRooms) { room in
                            Button {
                                app.joinRoom(code: room.code, forceRelay: false)
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(room.host_name)
                                            .font(.system(size: 13.5, weight: .semibold))
                                            .foregroundStyle(.white)
                                        Text("CODE \(UnisonTheme.spacedCode(room.code)) · \(room.address)")
                                            .font(UnisonTheme.mono(9.5))
                                            .foregroundStyle(UnisonTheme.textMuted)
                                    }
                                    Spacer()
                                    Text("JOIN ↗")
                                        .font(UnisonTheme.mono(10, weight: .bold))
                                        .foregroundStyle(UnisonTheme.emerald)
                                }
                                .padding(.horizontal, 16)
                                .padding(.vertical, 12)
                            }
                            .overlay(Rectangle().fill(UnisonTheme.border).frame(height: 0.7), alignment: .bottom)
                        }
                    }
                }
            }

            // 02 // Host a Room (simple everyday language)
            WirePanel(padding: 13) {
                VStack(alignment: .leading, spacing: 9) {
                    SectionTag(index: "02", label: "SHARE", title: "HOST A ROOM")

                    Text("Play a song from YouTube Music or another supported app on this iPhone, and every connected device plays it together.")
                        .font(.system(size: 12.5))
                        .foregroundStyle(UnisonTheme.textMuted)

                    Button {
                        focusedField = nil
                        dismissKeyboard()
                        app.startBroadcastHost(nonDrmMode: false)
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "dot.radiowaves.left.and.right")
                            Text("START HOSTING")
                        }
                    }
                    .buttonStyle(WirePrimaryButtonStyle(color: UnisonTheme.emerald, fg: .black))
                }
            }
        }
    }

    private var listeningView: some View {
        VStack(spacing: 14) {
            WirePanel {
                HStack(alignment: .center) {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 6) {
                            Circle()
                                .fill(app.snapshot.ready ? UnisonTheme.emerald : UnisonTheme.midAmber)
                                .frame(width: 7, height: 7)
                            Text(app.snapshot.ready ? "PLAYING IN SYNC" : "GETTING IN SYNC")
                                .font(UnisonTheme.mono(9.5, weight: .bold))
                                .tracking(1.3)
                                .foregroundStyle(app.snapshot.ready ? UnisonTheme.emerald : UnisonTheme.midAmber)
                        }
                        Text(app.snapshot.host_name.isEmpty ? "Unison Host" : app.snapshot.host_name)
                            .font(.system(size: 20, weight: .bold))
                            .foregroundStyle(.white)
                        Text("Code \(UnisonTheme.spacedCode(app.snapshot.code))")
                            .font(UnisonTheme.mono(10))
                            .foregroundStyle(UnisonTheme.textMuted)
                    }
                    Spacer()
                    Button("LEAVE") {
                        app.leaveSession()
                    }
                    .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.danger, fg: UnisonTheme.danger))
                }
            }

            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                metricCell("TIMING MATCH", String(format: "%.2f ms", app.snapshot.offset_ms), "Auto-synced")
                metricCell("NETWORK SPEED", String(format: "%.1f ms", app.snapshot.rtt_ms), "Delay to host")
                metricCell("STAYING LOCKED", String(format: "%.3f ms/s", app.snapshot.drift_ms_per_s), "Auto-adjusted")
                metricCell("AUDIO BUFFER", String(format: "%.0f ms", app.snapshot.buffer_ms), "Keeps sound smooth", accent: UnisonTheme.emerald)
            }

            WirePanel {
                VStack(alignment: .leading, spacing: 14) {
                    Text("THIS SPEAKER · \(app.routeName.uppercased())")
                        .font(UnisonTheme.mono(10, weight: .bold))
                        .tracking(1.2)
                        .foregroundStyle(UnisonTheme.textMuted)

                    HStack {
                        Button { app.setMuted(!app.snapshot.local_muted) } label: {
                            Image(systemName: app.snapshot.local_muted ? "speaker.slash.fill" : "speaker.wave.2.fill")
                                .foregroundStyle(app.snapshot.local_muted ? UnisonTheme.danger : .white)
                        }
                        Slider(
                            value: Binding(
                                get: { Double(app.localVolume * 100) },
                                set: { v in app.setVolume(Float(v / 100.0)) }
                            ),
                            in: 0...100,
                            step: 1
                        )
                        .tint(UnisonTheme.emerald)
                        Text("\(Int(app.localVolume * 100))%")
                            .font(UnisonTheme.mono(11))
                            .foregroundStyle(.white)
                            .frame(width: 40, alignment: .trailing)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("FIX ECHO OR DELAY")
                                .font(UnisonTheme.mono(9.5))
                                .foregroundStyle(UnisonTheme.textMuted)
                            Spacer()
                            Text(Int(trimDraft) == 0 ? "ALIGNED" : "\(Int(trimDraft)) ms")
                                .font(UnisonTheme.mono(10, weight: .bold))
                                .foregroundStyle(UnisonTheme.emerald)
                        }
                        Slider(
                            value: Binding(
                                get: { trimDraft },
                                set: { v in
                                    trimDraft = v
                                    app.setTrimMs(Int64(v))
                                }
                            ),
                            in: -250...250,
                            step: 5
                        )
                        .tint(UnisonTheme.emerald)
                        HStack {
                            Text("Play sooner")
                            Spacer()
                            Text("Play later")
                        }
                        .font(UnisonTheme.mono(9))
                        .foregroundStyle(UnisonTheme.textDim)
                    }
                    Text("Slide this if Bluetooth speakers sound slightly ahead or behind.")
                        .font(.system(size: 10.5))
                        .foregroundStyle(UnisonTheme.textDim)
                }
            }
        }
    }

    private var hostingView: some View {
        VStack(spacing: 14) {
            WirePanel {
                VStack(alignment: .leading, spacing: 14) {
                    SectionTag(
                        index: "LIVE",
                        label: "BROADCASTING",
                        title: "ROOM \(UnisonTheme.spacedCode(app.snapshot.code))",
                        badge: "\(app.snapshot.host_clients) SPKRS",
                        badgeColor: UnisonTheme.emerald
                    )

                    Text("Tap the circle button below, pick Unison Broadcast, and play your song. Friends can scan this QR code or enter the code to join.")
                        .font(.system(size: 12.5))
                        .foregroundStyle(UnisonTheme.textMuted)

                    // Instant scannable QR code for the active room (LAN-first with automatic relay fallback)
                    if let qr = makeQRCodeImage(from: "unison://join?code=\(app.snapshot.code)") {
                        HStack {
                            Spacer()
                            Image(uiImage: qr)
                                .interpolation(.none)
                                .resizable()
                                .scaledToFit()
                                .frame(width: 156, height: 156)
                                .padding(10)
                                .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.white))
                            Spacer()
                        }
                    }

                    HStack(spacing: 10) {
                        BroadcastPickerButton()
                            .frame(width: 52, height: 46)
                            .liquidGlass(cornerRadius: 23, tintOpacity: 0.35, rimOpacity: 0.35)

                        Button {
                            UIPasteboard.general.string = app.snapshot.code
                            app.showNotice("Copied room code \(UnisonTheme.spacedCode(app.snapshot.code))")
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "doc.on.doc")
                                Text("COPY CODE")
                            }
                        }
                        .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.emerald, fg: UnisonTheme.emerald))

                        Button("STOP") {
                            app.leaveSession()
                        }
                        .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.danger, fg: UnisonTheme.danger))
                    }

                    Button {
                        app.activeTab = .queue
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "play.circle.fill")
                            Text("PLAY FROM YOUTUBE IN APP")
                        }
                    }
                    .buttonStyle(WirePrimaryButtonStyle(color: UnisonTheme.emerald, fg: .black))
                }
            }
        }
    }

    private func makeQRCodeImage(from payload: String) -> UIImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(payload.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage else { return nil }
        let scaled = output.transformed(by: CGAffineTransform(scaleX: 8, y: 8))
        let ctx = CIContext()
        guard let cg = ctx.createCGImage(scaled, from: scaled.extent) else { return nil }
        return UIImage(cgImage: cg)
    }

    private func metricCell(_ title: String, _ value: String, _ sub: String, accent: Color = .white) -> some View {
        WirePanel(padding: 13, cornerRadius: 18) {
            VStack(alignment: .leading, spacing: 4) {
                Text(title)
                    .font(UnisonTheme.mono(9))
                    .tracking(1.1)
                    .foregroundStyle(UnisonTheme.textMuted)
                Text(value)
                    .font(UnisonTheme.mono(17, weight: .bold))
                    .foregroundStyle(accent)
                Text(sub)
                    .font(UnisonTheme.mono(8.5))
                    .foregroundStyle(UnisonTheme.textDim)
            }
        }
    }
}
