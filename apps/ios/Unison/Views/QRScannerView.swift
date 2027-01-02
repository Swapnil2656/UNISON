import AVFoundation
import SwiftUI

struct QRScannerSheet: View {
    let onCode: (String) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ZStack(alignment: .topTrailing) {
            QRCameraRepresentable(onCode: onCode)
                .ignoresSafeArea()

            VStack {
                HStack {
                    Text("SCAN UNISON ROOM QR")
                        .font(UnisonTheme.mono(11, weight: .bold))
                        .tracking(1.4)
                        .foregroundStyle(.white)
                    Spacer()
                    Button("CLOSE") { dismiss() }
                        .buttonStyle(WireOutlineButtonStyle())
                }
                .padding(16)
                .background(Color.black.opacity(0.72))
                Spacer()
            }
        }
        .background(Color.black)
    }
}

private struct QRCameraRepresentable: UIViewControllerRepresentable {
    let onCode: (String) -> Void

    func makeUIViewController(context: Context) -> ScannerVC {
        let vc = ScannerVC()
        vc.onCode = onCode
        return vc
    }

    func updateUIViewController(_ uiViewController: ScannerVC, context: Context) {}

    final class ScannerVC: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
        var onCode: ((String) -> Void)?
        private let session = AVCaptureSession()
        private var previewLayer: AVCaptureVideoPreviewLayer?
        private var reticleView: UIView?
        private var sent = false

        override func viewDidLoad() {
            super.viewDidLoad()
            view.backgroundColor = .black
            let status = AVCaptureDevice.authorizationStatus(for: .video)
            if status == .denied || status == .restricted {
                showPermissionMessage("Camera access is off. Turn on Settings → Apps → Unison → Camera to scan room QR codes.")
                return
            }
            guard let device = AVCaptureDevice.default(for: .video),
                  let input = try? AVCaptureDeviceInput(device: device),
                  session.canAddInput(input) else {
                showPermissionMessage("Camera is not available on this device or simulator. Enter the 5-digit room code instead.")
                return
            }
            session.addInput(input)

            let output = AVCaptureMetadataOutput()
            guard session.canAddOutput(output) else { return }
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: .main)
            output.metadataObjectTypes = [.qr]

            let preview = AVCaptureVideoPreviewLayer(session: session)
            preview.videoGravity = .resizeAspectFill
            preview.frame = view.bounds
            view.layer.addSublayer(preview)
            self.previewLayer = preview

            // Show green reticle only when a live camera feed is actually active.
            let reticle = UIView()
            reticle.layer.borderColor = UIColor(UnisonTheme.emerald).cgColor
            reticle.layer.borderWidth = 2
            reticle.isUserInteractionEnabled = false
            reticle.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(reticle)
            NSLayoutConstraint.activate([
                reticle.centerXAnchor.constraint(equalTo: view.centerXAnchor),
                reticle.centerYAnchor.constraint(equalTo: view.centerYAnchor),
                reticle.widthAnchor.constraint(equalToConstant: 240),
                reticle.heightAnchor.constraint(equalToConstant: 240),
            ])
            self.reticleView = reticle

            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                self?.session.startRunning()
            }
        }

        override func viewDidLayoutSubviews() {
            super.viewDidLayoutSubviews()
            previewLayer?.frame = view.bounds
        }

        private func showPermissionMessage(_ text: String) {
            let label = UILabel()
            label.text = text
            label.textColor = .white
            label.font = .monospacedSystemFont(ofSize: 13, weight: .medium)
            label.numberOfLines = 0
            label.textAlignment = .center
            label.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(label)
            NSLayoutConstraint.activate([
                label.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 32),
                label.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -32),
                label.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            ])
        }

        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            session.stopRunning()
        }

        func metadataOutput(
            _ output: AVCaptureMetadataOutput,
            didOutput metadataObjects: [AVMetadataObject],
            from connection: AVCaptureConnection
        ) {
            guard !sent,
                  let obj = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
                  let str = obj.stringValue else { return }
            sent = true
            session.stopRunning()
            onCode?(str)
        }
    }
}
