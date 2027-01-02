import SwiftUI

struct RootView: View {
    @EnvironmentObject private var app: AppState
    @State private var dragTabX: CGFloat? = nil
    @State private var lastHapticTab: UnisonTab? = nil
    @State private var keyboardOpen = false

    private var isPlaying: Bool {
        if let np = app.snapshot.now_playing { return np.playing }
        return app.snapshot.rms > 0.015
    }

    var body: some View {
        ZStack {
            UnisonTheme.bg.ignoresSafeArea()

            // Universal macOS green wave ribbon clearly visible behind every transparent glass surface
            VStack(spacing: 0) {
                RibbonWaveView(
                    spectrum: app.snapshot.spectrum,
                    rms: app.snapshot.rms,
                    playing: isPlaying
                )
                .frame(height: 220)
                .padding(.top, 24)
                Spacer()
            }
            .ignoresSafeArea(edges: .top)

            // Universal macOS bottom 50% dynamic album-artwork ambient glow
            AmbientGlowView(
                rgb: app.artworkColor,
                rms: app.snapshot.rms,
                playing: isPlaying
            )

            VStack(spacing: 0) {
                // Clean borderless floating header — zero capsule, zero border, zero tint
                HStack(spacing: 10) {
                    Image("UnisonMark")
                        .resizable()
                        .scaledToFit()
                        .frame(width: 28, height: 28)
                    Text("UNISON")
                        .font(.system(size: 19, weight: .bold))
                        .tracking(1.1)
                        .foregroundStyle(.white)
                    Spacer()
                    statusChip
                }
                .padding(.horizontal, 18)
                .frame(height: 46)
                .padding(.top, 4)

                // Swipeable native paging tabs (HOME ⇄ QUEUE ⇄ SOUND ⇄ COMM ⇄ HEALTH)
                TabView(selection: $app.activeTab) {
                    HomeView().tag(UnisonTab.home)
                    QueueView().tag(UnisonTab.queue)
                    SoundView().tag(UnisonTab.sound)
                    CommunityView().tag(UnisonTab.community)
                    HealthView().tag(UnisonTab.health)
                }
                .tabViewStyle(.page(indexDisplayMode: .never))
                .animation(.easeOut(duration: 0.22), value: app.activeTab)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.bottom, keyboardOpen ? 0 : 152)

                // Floating notice toast
                if let msg = app.statusNotice {
                    Text(msg)
                        .font(UnisonTheme.mono(10.5))
                        .foregroundStyle(UnisonTheme.emerald)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 9)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .liquidGlass(cornerRadius: 16, tintOpacity: 0.55, rimOpacity: 0.35)
                        .padding(.horizontal, 14)
                        .padding(.bottom, 6)
                }
            }

            // Keep PlayerBar + 5-tab capsule pinned to screen bottom (tucked under keyboard when typing so search results stay wide open!)
            VStack(spacing: 0) {
                Spacer(minLength: 0)

                // Floating Liquid Glass Player Bar (with rounded artwork-colored FFT spectrum)
                PlayerBarView()
                    .padding(.horizontal, 14)
                    .padding(.bottom, 8)

                // Interactive Liquid Glass 5-tab capsule bar (tap OR hold & drag across tabs!)
                GeometryReader { geo in
                    let count = CGFloat(UnisonTab.allCases.count)
                    let innerW = max(1, geo.size.width - 10)
                    let segW = innerW / count
                    let activeCenter = (CGFloat(app.activeTab.rawValue) + 0.5) * segW + 5
                    let pillCenter = dragTabX.map { min(max(segW * 0.5 + 5, $0), innerW - segW * 0.5 + 5) } ?? activeCenter

                    ZStack(alignment: .leading) {
                        // Sliding glowing Liquid Glass selection pill
                        Capsule(style: .continuous)
                            .fill(Color.white)
                            .shadow(color: .white.opacity(dragTabX != nil ? 0.42 : 0.22), radius: dragTabX != nil ? 12 : 8, y: 2)
                            .frame(width: segW, height: dragTabX != nil ? 52 : 48)
                            .position(x: pillCenter, y: geo.size.height / 2)
                            .scaleEffect(x: dragTabX != nil ? 1.06 : 1.0, y: dragTabX != nil ? 1.05 : 1.0)
                            .animation(.interactiveSpring(response: 0.26, dampingFraction: 0.78), value: app.activeTab)
                            .animation(.interactiveSpring(response: 0.16, dampingFraction: 0.8), value: dragTabX != nil)

                        HStack(spacing: 0) {
                            ForEach(UnisonTab.allCases) { tab in
                                let selected = app.activeTab == tab
                                VStack(spacing: 3) {
                                    Image(systemName: tab.systemImage)
                                        .font(.system(size: 14.5, weight: selected ? .bold : .regular))
                                    Text(tab.label)
                                        .font(UnisonTheme.mono(8.5, weight: selected ? .bold : .medium))
                                        .tracking(0.8)
                                }
                                .foregroundStyle(selected ? .black : UnisonTheme.textMuted)
                                .frame(maxWidth: .infinity)
                                .frame(height: 50)
                                .contentShape(Rectangle())
                            }
                        }
                        .padding(.horizontal, 5)
                    }
                    .contentShape(Rectangle())
                    .gesture(
                        DragGesture(minimumDistance: 0)
                            .onChanged { g in
                                dragTabX = g.location.x
                                let rel = max(0, min(innerW - 1, g.location.x - 5))
                                let idx = max(0, min(UnisonTab.allCases.count - 1, Int(rel / segW)))
                                let target = UnisonTab.allCases[idx]
                                if target != app.activeTab {
                                    app.activeTab = target
                                    if lastHapticTab != target {
                                        lastHapticTab = target
                                        UIImpactFeedbackGenerator(style: .light).impactOccurred()
                                    }
                                }
                            }
                            .onEnded { _ in
                                withAnimation(.spring(response: 0.28, dampingFraction: 0.82)) {
                                    dragTabX = nil
                                }
                                lastHapticTab = nil
                            }
                    )
                }
                .frame(height: 58)
                .liquidGlass(cornerRadius: 30, tintOpacity: 0.36, rimOpacity: 0.28)
                .padding(.horizontal, 14)
                .padding(.bottom, 6)
            }
            .ignoresSafeArea(.keyboard, edges: .bottom)
        }
        .sheet(isPresented: $app.showQRScanner) {
            QRScannerSheet { code in
                app.handleScannedQR(code)
            }
        }
        .onChange(of: app.activeTab) { _, _ in
            dismissKeyboard()
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in
            keyboardOpen = true
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            keyboardOpen = false
        }
        .toolbar {
            ToolbarItemGroup(placement: .keyboard) {
                Spacer()
                Button("Done") {
                    dismissKeyboard()
                }
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(UnisonTheme.emerald)
            }
        }
    }

    private var statusChip: some View {
        let mode = app.snapshot.mode
        let ready = app.snapshot.ready
        let color: Color = mode == "host" ? UnisonTheme.emerald : (mode == "client" ? (ready ? UnisonTheme.emerald : UnisonTheme.midAmber) : UnisonTheme.textDim)
        let label = mode == "host" ? "LIVE · \(UnisonTheme.spacedCode(app.snapshot.code))"
            : mode == "client" ? (ready ? "SYNCED · \(UnisonTheme.spacedCode(app.snapshot.code))" : "JOINING")
            : mode == "starting" ? "JOINING"
            : "READY"
        return HStack(spacing: 6) {
            Circle().fill(color).frame(width: 7, height: 7)
            Text(label)
                .font(UnisonTheme.mono(9.5, weight: .bold))
                .tracking(1.0)
                .foregroundStyle(.white)
            if app.snapshot.encrypted && (mode == "client" || mode == "host") {
                Image(systemName: "lock.fill")
                    .font(.system(size: 9))
                    .foregroundStyle(UnisonTheme.emerald)
            }
        }
        .foregroundStyle(.white)
    }
}
