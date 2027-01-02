import Darwin
import Foundation
import Network

/// Native iOS Bonjour (`NWBrowser` + `NetService` resolver) discovery for `_unison._tcp` hosts.
/// Resolves each host's real IPv4 address + port so `unison-core` connects directly over TCP
/// without requiring Apple's restricted multicast networking entitlement.
@MainActor
final class DiscoveryManager: ObservableObject {
    @Published var rooms: [DiscoveredRoom] = []
    @Published var scanning = false

    private var browser: NWBrowser?
    private var resolvers: [String: ServiceResolver] = [:]
    private var scanStopTask: Task<Void, Never>?

    func scan() {
        scanning = true
        scanStopTask?.cancel()

        // Start a fresh browser if none is running; otherwise keep the live browser active.
        if browser == nil {
            let params = NWParameters()
            params.includePeerToPeer = true
            let browser = NWBrowser(
                for: .bonjourWithTXTRecord(type: "_unison._tcp", domain: nil),
                using: params
            )
            browser.browseResultsChangedHandler = { [weak self] results, _ in
                Task { @MainActor in
                    self?.handleResults(results)
                }
            }
            browser.stateUpdateHandler = { [weak self] state in
                Task { @MainActor in
                    if case .failed = state {
                        self?.scanning = false
                        self?.browser = nil
                    }
                }
            }
            browser.start(queue: .main)
            self.browser = browser
        }

        scanStopTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 5_000_000_000)
            await MainActor.run {
                self?.scanning = false
            }
        }
    }

    private func handleResults(_ results: Set<NWBrowser.Result>) {
        var activeKeys = Set<String>()
        var nextRooms: [DiscoveredRoom] = []

        for res in results {
            guard case let .service(name, type, domain, _) = res.endpoint else { continue }
            var code = ""
            var hostName = name
            if case let .bonjour(txt) = res.metadata {
                if let c = txt.dictionary["code"], !c.isEmpty { code = c }
                if let n = txt.dictionary["name"], !n.isEmpty {
                    hostName = n
                } else if let h = txt.dictionary["host"], !h.isEmpty {
                    hostName = h
                }
            }
            if code.isEmpty {
                let digits = name.filter(\.isNumber)
                if digits.count >= 4 { code = String(digits.prefix(6)) }
            }
            guard !code.isEmpty else { continue }

            let key = "\(code)|\(name)"
            activeKeys.insert(key)

            if let existing = rooms.first(where: { $0.code == code && $0.port > 0 && $0.address != "LAN" }) {
                nextRooms.append(DiscoveredRoom(code: code, host_name: hostName, address: existing.address, port: existing.port))
            } else {
                nextRooms.append(DiscoveredRoom(code: code, host_name: hostName, address: "LAN", port: 4953))
            }

            if resolvers[key] == nil {
                let fullType = type.hasSuffix(".") ? type : "\(type)."
                let resolver = ServiceResolver(name: name, type: fullType, domain: domain) { [weak self] ip, port in
                    Task { @MainActor in
                        guard let self else { return }
                        if let ip, port > 0 {
                            if let idx = self.rooms.firstIndex(where: { $0.code == code }) {
                                let cur = self.rooms[idx]
                                self.rooms[idx] = DiscoveredRoom(code: code, host_name: cur.host_name, address: ip, port: port)
                            } else {
                                self.rooms.append(DiscoveredRoom(code: code, host_name: hostName, address: ip, port: port))
                            }
                        }
                        self.resolvers.removeValue(forKey: key)
                    }
                }
                resolvers[key] = resolver
                resolver.start()
            }
        }

        // Remove stale entries and keep deduplicated rooms.
        var seen = Set<String>()
        rooms = nextRooms.filter { seen.insert($0.code).inserted }
        for (k, r) in resolvers where !activeKeys.contains(k) {
            r.cancel()
            resolvers.removeValue(forKey: k)
        }
    }

    func stop() {
        scanStopTask?.cancel()
        browser?.cancel()
        browser = nil
        for (_, r) in resolvers { r.cancel() }
        resolvers.removeAll()
        scanning = false
    }
}

/// Resolves a Bonjour service record into a concrete IPv4 address and TCP port.
private final class ServiceResolver: NSObject, NetServiceDelegate {
    private let service: NetService
    private var completion: ((String?, UInt16) -> Void)?

    init(name: String, type: String, domain: String, completion: @escaping (String?, UInt16) -> Void) {
        self.service = NetService(domain: domain, type: type, name: name)
        self.completion = completion
        super.init()
        self.service.delegate = self
    }

    func start() {
        service.schedule(in: .main, forMode: .common)
        service.resolve(withTimeout: 4.0)
    }

    func cancel() {
        completion = nil
        service.stop()
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        let port = sender.port > 0 ? UInt16(sender.port) : 4953
        var firstIPv4: String?
        if let addresses = sender.addresses {
            for data in addresses {
                if let ip = Self.ipv4String(from: data) {
                    if !ip.hasPrefix("127.") {
                        finish(ip: ip, port: port)
                        return
                    }
                    firstIPv4 = ip
                }
            }
        }
        finish(ip: firstIPv4, port: port)
    }

    func netService(_ sender: NetService, didNotResolve errorDict: [String: NSNumber]) {
        finish(ip: nil, port: 0)
    }

    private func finish(ip: String?, port: UInt16) {
        let cb = completion
        completion = nil
        service.stop()
        cb?(ip, port)
    }

    private static func ipv4String(from data: Data) -> String? {
        data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress, raw.count >= MemoryLayout<sockaddr_in>.size else { return nil }
            let sa = base.assumingMemoryBound(to: sockaddr.self).pointee
            guard sa.sa_family == UInt8(AF_INET) else { return nil }
            var sin = base.assumingMemoryBound(to: sockaddr_in.self).pointee
            var buf = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
            guard inet_ntop(AF_INET, &sin.sin_addr, &buf, socklen_t(INET_ADDRSTRLEN)) != nil else { return nil }
            return String(cString: buf)
        }
    }
}
