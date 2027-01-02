import Foundation

enum UnisonTab: Int, CaseIterable, Identifiable {
    case home = 0
    case queue = 1
    case sound = 2
    case community = 3
    case health = 4

    var id: Int { rawValue }

    var label: String {
        switch self {
        case .home: return "HOME"
        case .sound: return "SOUND"
        case .queue: return "QUEUE"
        case .community: return "COMM"
        case .health: return "HEALTH"
        }
    }

    var systemImage: String {
        switch self {
        case .home: return "waveform.path.ecg"
        case .sound: return "slider.horizontal.3"
        case .queue: return "list.bullet"
        case .community: return "safari"
        case .health: return "gauge.with.needle"
        }
    }
}

enum MusicSourcePlatform: String, CaseIterable, Identifiable {
    case spotify = "spotify"
    case appleMusic = "apple_music"
    case youtubeMusic = "youtube_music"

    var id: String { rawValue }

    var title: String {
        switch self {
        case .spotify: return "Spotify"
        case .appleMusic: return "Apple Music"
        case .youtubeMusic: return "YouTube Music"
        }
    }

    var appSchemeURL: String {
        switch self {
        case .spotify: return "spotify://"
        case .appleMusic: return "music://"
        case .youtubeMusic: return "youtubemusic://"
        }
    }

    var webFallbackURL: String {
        switch self {
        case .spotify: return "https://open.spotify.com"
        case .appleMusic: return "https://music.apple.com"
        case .youtubeMusic: return "https://music.youtube.com"
        }
    }
}

struct NowPlayingInfo: Codable, Equatable {
    var title: String
    var artist: String?
    var source: String
    var playing: Bool
    var position_ms: UInt64
    var duration_ms: UInt64
    var artwork_url: String?
}

struct QueueItem: Codable, Identifiable, Equatable {
    var id: String
    var title: String
    var file_name: String
    var duration_ms: UInt64
    var added_by: String
    var added_by_id: String
    var source: String
}

struct QueueSnapshot: Codable, Equatable {
    var items: [QueueItem] = []
    var current_id: String? = nil
}

struct CoreSnapshot: Codable {
    var mode: String = "idle"
    var connected: Bool = false
    var ready: Bool = false
    var encrypted: Bool = false
    var transport: String = ""
    var code: String = ""
    var host_name: String = ""
    var error: String? = nil
    var sync_state: String = "unsynchronized"
    var offset_ms: Double = 0
    var rtt_ms: Double = 0
    var drift_ms_per_s: Double = 0
    var buffer_ms: Double = 0
    var output_latency_ms: Float = 20
    var packets_received: UInt64 = 0
    var packets_dropped: UInt64 = 0
    var local_volume: Float = 1
    var local_muted: Bool = false
    var trim_ms: Int64 = 0
    var peak_left: Float = 0
    var peak_right: Float = 0
    var rms: Float = 0
    var spectrum: [Float] = Array(repeating: 0, count: 32)
    var now_playing: NowPlayingInfo? = nil
    var queue: QueueSnapshot = QueueSnapshot()
    var host_clients: Int = 0
    var host_playing: Bool = false
    var host_port: UInt16 = 0
    var host_position_ms: UInt64 = 0
    var host_duration_ms: UInt64 = 0
}

struct DiscoveredRoom: Codable, Identifiable, Equatable {
    var id: String { "\(code)-\(address)-\(port)" }
    var code: String
    var host_name: String
    var address: String
    var port: UInt16
}

/// Exact same 3-band EQ + Soft Limiter as macOS Unison (`DjModeView.tsx`).
struct EqSettings: Codable, Equatable {
    var low_db: Float = 0
    var mid_db: Float = 0
    var high_db: Float = 0
    var limiter_enabled: Bool = false

    static let presets: [(String, EqSettings)] = [
        ("FLAT", EqSettings(low_db: 0, mid_db: 0, high_db: 0, limiter_enabled: false)),
        ("BASS", EqSettings(low_db: 6.0, mid_db: -0.5, high_db: 1.5, limiter_enabled: true)),
        ("CLUB", EqSettings(low_db: 4.5, mid_db: -1.5, high_db: 4.5, limiter_enabled: true)),
        ("VOCAL", EqSettings(low_db: -2.0, mid_db: 4.0, high_db: 2.0, limiter_enabled: false)),
    ]
}

struct MusicTrackSuggestion: Identifiable, Equatable {
    var id: String { "\(source):\(uri)" }
    var title: String
    var artist: String
    var source: String
    var uri: String
    var duration_ms: UInt64
    var artwork_url: String?
}

struct PlaylistTrack: Codable, Identifiable, Equatable {
    var id: String { "\(source)-\(uri)-\(title)" }
    var title: String
    var artist: String?
    var source: String
    var uri: String
    var duration_ms: UInt64
}

struct SavedPlaylist: Codable, Identifiable, Equatable {
    var id: String
    var name: String
    var author: String
    var description: String?
    var tracks: [PlaylistTrack]
    var created_at: String?
    var created_at_unix: UInt64?
    var tags: [String]?
    var likes: Int?
    var liked: Bool?
    var liked_by_me: Bool?
}

struct CommunityListResponse: Codable {
    var playlists: [SavedPlaylist]
    var storage: String?
}

struct HostControlEvent: Codable {
    var action: String
    var position_ms: UInt64?
    var id: String?
    var title: String?
    var artist: String?
    var source: String?
    var uri: String?
    var duration_ms: UInt64?
}
