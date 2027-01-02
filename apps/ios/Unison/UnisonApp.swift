import SwiftUI

@main
struct UnisonApp: App {
    @StateObject private var appState = AppState()

    init() {
        UIView.appearance().overrideUserInterfaceStyle = .dark
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(appState)
                .preferredColorScheme(.dark)
                .background(UnisonTheme.bg.ignoresSafeArea())
                .onOpenURL { url in
                    appState.handleScannedQR(url.absoluteString)
                }
        }
    }
}
