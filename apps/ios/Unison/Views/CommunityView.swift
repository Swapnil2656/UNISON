import SwiftUI

struct CommunityView: View {
    @EnvironmentObject private var app: AppState
    @State private var tab: SubTab = .discover

    enum SubTab: String, CaseIterable {
        case discover = "DISCOVER"
        case saved = "SAVED"
        case favourites = "FAVOURITES"
    }

    private var favPlaylists: [SavedPlaylist] {
        app.communityPlaylists.filter { app.favourites.contains($0.id) }
    }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(spacing: 14) {
                WirePanel {
                    VStack(alignment: .leading, spacing: 12) {
                        SectionTag(index: "04", label: "PLAYLISTS", title: "COMMUNITY", badge: app.communityLoading ? "LOADING" : "\(app.communityPlaylists.count)")

                        Text("Browse playlists shared by other listeners, or save your own queue.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(UnisonTheme.textMuted)

                        HStack(spacing: 4) {
                            ForEach(SubTab.allCases, id: \.self) { t in
                                let selected = tab == t
                                Button {
                                    tab = t
                                    if t == .discover {
                                        Task { await app.refreshCommunity() }
                                    }
                                } label: {
                                    let count = t == .favourites ? " (\(favPlaylists.count))" : (t == .saved ? " (\(app.savedPlaylists.count))" : "")
                                    Text("\(t.rawValue)\(count)")
                                        .font(UnisonTheme.mono(9, weight: selected ? .bold : .medium))
                                        .foregroundStyle(selected ? .black : UnisonTheme.textMuted)
                                        .frame(maxWidth: .infinity)
                                        .frame(height: 32)
                                        .background(selected ? Capsule().fill(Color.white) : Capsule().fill(Color.clear))
                                }
                            }
                        }
                        .padding(3)
                        .background(Capsule().fill(Color.black.opacity(0.35)))
                        .overlay(Capsule().stroke(UnisonTheme.border, lineWidth: 0.7))
                    }
                }

                let list: [SavedPlaylist] = {
                    switch tab {
                    case .discover: return app.communityPlaylists
                    case .saved: return app.savedPlaylists
                    case .favourites: return favPlaylists
                    }
                }()

                if list.isEmpty {
                    WirePanel {
                        Text(tab == .saved ? "Save a queue to keep it here for later." : (tab == .favourites ? "Tap the heart on any playlist to save it here." : "No shared playlists yet. Be the first to upload one!"))
                            .font(.system(size: 12))
                            .foregroundStyle(UnisonTheme.textDim)
                            .multilineTextAlignment(.center)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 20)
                    }
                } else {
                    ForEach(list) { pl in
                        let isFav = app.favourites.contains(pl.id)
                        WirePanel {
                            VStack(alignment: .leading, spacing: 10) {
                                HStack(alignment: .top) {
                                    VStack(alignment: .leading, spacing: 3) {
                                        Text(pl.name)
                                            .font(.system(size: 15, weight: .bold))
                                            .foregroundStyle(.white)
                                        Text("BY \(pl.author.uppercased()) · \(pl.tracks.count) TRACKS")
                                            .font(UnisonTheme.mono(9.5))
                                            .foregroundStyle(UnisonTheme.textMuted)
                                    }
                                    Spacer()
                                    if tab != .saved {
                                        Button {
                                            Task { await app.toggleFavourite(pl) }
                                        } label: {
                                            HStack(spacing: 4) {
                                                Image(systemName: isFav ? "heart.fill" : "heart")
                                                Text(isFav ? "SAVED" : "FAV")
                                            }
                                            .font(UnisonTheme.mono(9.5, weight: .bold))
                                            .foregroundStyle(isFav ? UnisonTheme.bassRed : .white)
                                            .padding(.horizontal, 12)
                                            .frame(height: 30)
                                            .background(Capsule().fill(isFav ? UnisonTheme.bassRed.opacity(0.14) : Color.black.opacity(0.35)))
                                            .overlay(Capsule().stroke(isFav ? UnisonTheme.bassRed : UnisonTheme.borderStrong, lineWidth: 0.8))
                                        }
                                    }
                                }

                                HStack(spacing: 8) {
                                    Button("LOAD INTO QUEUE") {
                                        app.loadPlaylistIntoQueue(pl)
                                    }
                                    .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.emerald, fg: UnisonTheme.emerald))

                                    if tab == .saved {
                                        let uploading = app.uploadingPlaylistIds.contains(pl.id)
                                        Button(uploading ? "UPLOADING…" : "UPLOAD") {
                                            Task { await app.uploadToCommunity(pl) }
                                        }
                                        .disabled(uploading)
                                        .buttonStyle(WireOutlineButtonStyle())
                                        Spacer()
                                        Button {
                                            app.deleteSavedPlaylist(pl)
                                        } label: {
                                            Image(systemName: "trash")
                                                .foregroundStyle(UnisonTheme.danger)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
        }
        .refreshable {
            await app.refreshCommunity()
        }
    }
}
