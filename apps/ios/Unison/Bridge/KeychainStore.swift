import Foundation
import Security

/// Secure Keychain storage for the anonymous per-device Community voter ID,
/// plus Application Support JSON storage for local Saved Playlists & Favourites.
enum KeychainStore {
    private static let service = "com.unison.ios"
    private static let voterKey = "community_voter_id"
    private static let ytApiKey = "youtube_api_key"
    private static let savedFile = "playlists.json"
    private static let favKey = "unison.favourites"

    static var youtubeApiKey: String {
        get { read(key: ytApiKey) ?? "" }
        set { save(key: ytApiKey, value: newValue.trimmingCharacters(in: .whitespacesAndNewlines)) }
    }

    static var voterId: String {
        if let existing = read(key: voterKey), !existing.isEmpty {
            return existing
        }
        let fresh = UUID().uuidString.lowercased()
        save(key: voterKey, value: fresh)
        return fresh
    }

    private static func read(key: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        if SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
           let data = result as? Data,
           let str = String(data: data, encoding: .utf8), !str.isEmpty {
            return str
        }
        // Fallback for unsigned simulator builds where Keychain returns errSecMissingEntitlement (-34018)
        return UserDefaults.standard.string(forKey: "\(service).\(key)")
    }

    private static func save(key: String, value: String) {
        let data = Data(value.utf8)
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
        ]
        SecItemDelete(query as CFDictionary)
        var attrs = query
        attrs[kSecValueData as String] = data
        attrs[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        let status = SecItemAdd(attrs as CFDictionary, nil)
        if status != errSecSuccess {
            UserDefaults.standard.set(value, forKey: "\(service).\(key)")
        } else {
            UserDefaults.standard.removeObject(forKey: "\(service).\(key)")
        }
    }

    private static var savedURL: URL {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Unison", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent(savedFile)
    }

    static func loadSavedPlaylists() -> [SavedPlaylist] {
        guard let data = try? Data(contentsOf: savedURL),
              let list = try? JSONDecoder().decode([SavedPlaylist].self, from: data) else {
            return []
        }
        return list
    }

    static func persistSavedPlaylists(_ list: [SavedPlaylist]) {
        if let data = try? JSONEncoder().encode(list) {
            try? data.write(to: savedURL, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        }
    }

    static func loadFavourites() -> Set<String> {
        let arr = UserDefaults.standard.stringArray(forKey: favKey) ?? []
        return Set(arr)
    }

    static func persistFavourites(_ set: Set<String>) {
        UserDefaults.standard.set(Array(set), forKey: favKey)
    }
}
