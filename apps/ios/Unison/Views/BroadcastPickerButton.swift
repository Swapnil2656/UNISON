import ReplayKit
import SwiftUI

/// Native iOS ReplayKit Broadcast picker wrapped with a crisp visible SwiftUI icon overlay.
/// Keeps the real `RPSystemBroadcastPickerView` as the interactive tap target while ensuring
/// the broadcast glyph is always bright and visible on dark Liquid Glass backgrounds.
struct BroadcastPickerButton: View {
    var preferredExtension: String = "com.unison.ios.UnisonBroadcast"
    var onTap: (() -> Void)? = nil

    var body: some View {
        ZStack {
            BroadcastPickerRepresentable(preferredExtension: preferredExtension, onTap: onTap)
                .opacity(0.02)
            Image(systemName: "record.circle")
                .font(.system(size: 19, weight: .semibold))
                .foregroundStyle(.white)
                .allowsHitTesting(false)
        }
        .contentShape(Circle())
    }
}

private struct BroadcastPickerRepresentable: UIViewRepresentable {
    var preferredExtension: String
    var onTap: (() -> Void)?

    func makeUIView(context: Context) -> UIView {
        let container = UIView(frame: .zero)
        container.backgroundColor = .clear

        let picker = RPSystemBroadcastPickerView(frame: CGRect(x: 0, y: 0, width: 48, height: 46))
        picker.preferredExtension = preferredExtension
        picker.showsMicrophoneButton = false
        picker.translatesAutoresizingMaskIntoConstraints = false
        if let btn = picker.subviews.compactMap({ $0 as? UIButton }).first {
            btn.addTarget(context.coordinator, action: #selector(Coordinator.didTap), for: .touchUpInside)
        }
        container.addSubview(picker)
        NSLayoutConstraint.activate([
            picker.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            picker.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            picker.topAnchor.constraint(equalTo: container.topAnchor),
            picker.bottomAnchor.constraint(equalTo: container.bottomAnchor),
        ])
        return container
    }

    func updateUIView(_ uiView: UIView, context: Context) {
        context.coordinator.onTap = onTap
    }

    func makeCoordinator() -> Coordinator { Coordinator(onTap: onTap) }

    final class Coordinator: NSObject {
        var onTap: (() -> Void)?
        init(onTap: (() -> Void)?) { self.onTap = onTap }
        @objc func didTap() { onTap?() }
    }
}
