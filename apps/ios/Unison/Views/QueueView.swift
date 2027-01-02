import SwiftUI

struct QueueView: View {
    @EnvironmentObject private var app: AppState
    @State private var searchText = ""
    @State private var suggestions: [MusicTrackSuggestion] = []
    @State private var searching = false
    @State private var saveName = ""
    @State private var showSavePrompt = false
    @State private var showYtKey = false
    @State private var ytKeyDraft = ""
    @State private var searchTask: Task<Void, Never>? = nil
    @FocusState private var focusedField: Field?

    private enum Field: Hashable {
        case search
        case ytKey
    }

    private var looksLikeYouTubeLink: Bool {
        app.extractYouTubeVideoId(searchText) != nil
    }

    private var isRemoteQueue: Bool { app.snapshot.mode == "client" }
    private var totalQueueCount: Int { isRemoteQueue ? app.snapshot.queue.items.count : app.localYtQueue.count }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(spacing: 14) {
                WirePanel {
                    VStack(alignment: .leading, spacing: 11) {
                        SectionTag(index: "02", label: "UP NEXT", title: "SONG QUEUE", badge: "\(totalQueueCount)")

                        Text("Search a song or paste a YouTube link to play and queue it inside Unison.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(UnisonTheme.textMuted)

                        HStack(spacing: 8) {
                            TextField("Search song or paste YouTube link…", text: $searchText)
                                .focused($focusedField, equals: .search)
                                .font(UnisonTheme.mono(11.5))
                                .foregroundStyle(.white)
                                .autocorrectionDisabled()
                                .textInputAutocapitalization(.never)
                                .submitLabel(.search)
                                .onSubmit {
                                    focusedField = nil
                                    dismissKeyboard()
                                    if looksLikeYouTubeLink {
                                        let link = searchText
                                        Task {
                                            if await app.playYouTubeLink(link) {
                                                searchText = ""
                                                suggestions = []
                                            }
                                        }
                                    } else {
                                        triggerSearch(searchText, immediate: true)
                                    }
                                }
                                .padding(.horizontal, 12)
                                .frame(maxWidth: .infinity)
                                .frame(height: 40)
                                .background(Capsule().fill(Color.black.opacity(0.45)))
                                .overlay(Capsule().stroke(focusedField == .search ? UnisonTheme.emerald.opacity(0.75) : UnisonTheme.borderStrong, lineWidth: 0.8))
                                .contentShape(Rectangle())
                                .simultaneousGesture(TapGesture().onEnded {
                                    focusedField = .search
                                })
                                .onChange(of: searchText) { _, newValue in
                                    triggerSearch(newValue, immediate: app.extractYouTubeVideoId(newValue) != nil)
                                }

                            if looksLikeYouTubeLink {
                                Button("PLAY") {
                                    focusedField = nil
                                    dismissKeyboard()
                                    let link = searchText
                                    Task {
                                        if await app.playYouTubeLink(link, playNow: true) {
                                            searchText = ""
                                            suggestions = []
                                        }
                                    }
                                }
                                .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.emerald, fg: UnisonTheme.emerald))

                                Button("+ Q") {
                                    focusedField = nil
                                    dismissKeyboard()
                                    let link = searchText
                                    Task {
                                        if await app.playYouTubeLink(link, playNow: false) {
                                            searchText = ""
                                            suggestions = []
                                        }
                                    }
                                }
                                .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.borderStrong, fg: .white))
                            } else if !searchText.isEmpty {
                                Button("CLR") {
                                    focusedField = nil
                                    dismissKeyboard()
                                    searchTask?.cancel()
                                    searchText = ""
                                    suggestions = []
                                    searching = false
                                }
                                .buttonStyle(WireOutlineButtonStyle())
                            }
                        }

                        // Live search suggestions ALWAYS appear directly under the search bar!
                        if searching {
                            Text("SEARCHING YOUTUBE MUSIC…")
                                .font(UnisonTheme.mono(9.5))
                                .foregroundStyle(UnisonTheme.textDim)
                        }

                        ForEach(suggestions) { track in
                            HStack(spacing: 10) {
                                Group {
                                    if let art = track.artwork_url, let url = URL(string: art) {
                                        AsyncImage(url: url) { img in
                                            img.resizable().scaledToFill()
                                        } placeholder: {
                                            Color.black.opacity(0.5)
                                        }
                                    } else {
                                        Color.black.opacity(0.5)
                                    }
                                }
                                .frame(width: 44, height: 34)
                                .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                                .overlay(RoundedRectangle(cornerRadius: 6).stroke(UnisonTheme.border, lineWidth: 0.6))

                                VStack(alignment: .leading, spacing: 2) {
                                    Text(track.title)
                                        .font(.system(size: 13, weight: .semibold))
                                        .foregroundStyle(.white)
                                        .lineLimit(1)
                                    Text("\(track.artist) · YouTube Music")
                                        .font(UnisonTheme.mono(9.5))
                                        .foregroundStyle(UnisonTheme.textMuted)
                                        .lineLimit(1)
                                }
                                Spacer()
                                HStack(spacing: 6) {
                                    Button(isRemoteQueue ? "+ ADD" : "PLAY") {
                                        focusedField = nil
                                        dismissKeyboard()
                                        app.addTrackToQueue(track, playNow: true)
                                        searchTask?.cancel()
                                        searchText = ""
                                        suggestions = []
                                    }
                                    .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.emerald, fg: UnisonTheme.emerald))

                                    if !isRemoteQueue {
                                        Button("+ Q") {
                                            focusedField = nil
                                            dismissKeyboard()
                                            app.addTrackToQueue(track, playNow: false)
                                            searchTask?.cancel()
                                            searchText = ""
                                            suggestions = []
                                        }
                                        .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.borderStrong, fg: .white))
                                    }
                                }
                            }
                            .padding(.vertical, 6)
                            .overlay(Rectangle().fill(UnisonTheme.border).frame(height: 0.7), alignment: .bottom)
                        }

                        if let vid = app.activeYouTubeVideoId {
                            VStack(alignment: .leading, spacing: 6) {
                                YouTubeEmbedView(
                                    videoId: vid,
                                    commandToken: app.ytCommandToken,
                                    commandAction: app.ytCommandAction,
                                    onPlayingChange: { playing in
                                        app.updateYouTubePlaying(playing)
                                    },
                                    onEnded: {
                                        if app.snapshot.mode == "client" {
                                            app.queueNext()
                                        } else {
                                            app.ytNext()
                                        }
                                    }
                                )
                                .frame(height: 190)
                                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(UnisonTheme.borderStrong, lineWidth: 0.8))
                                HStack {
                                    Text(app.activeYouTubeTitle ?? "Playing in Unison")
                                        .font(UnisonTheme.mono(10, weight: .bold))
                                        .foregroundStyle(UnisonTheme.emerald)
                                        .lineLimit(1)
                                    Spacer()
                                    Button("CLOSE") {
                                        app.closeInAppYouTube()
                                    }
                                    .font(UnisonTheme.mono(9.5))
                                    .foregroundStyle(UnisonTheme.textMuted)
                                }
                            }
                            .padding(.top, 4)
                        }

                        // Collapsed YouTube Data API v3 Key setting (saved securely in Keychain)
                        DisclosureGroup(isExpanded: $showYtKey) {
                            VStack(alignment: .leading, spacing: 8) {
                                Text("Paste your free YouTube Data API v3 key to search and play full songs inside Unison (just like macOS).")
                                    .font(.system(size: 10.5))
                                    .foregroundStyle(UnisonTheme.textDim)
                                HStack(spacing: 8) {
                                    SecureField("AIza…", text: $ytKeyDraft)
                                        .focused($focusedField, equals: .ytKey)
                                        .font(UnisonTheme.mono(11))
                                        .foregroundStyle(.white)
                                        .padding(.horizontal, 12)
                                        .frame(maxWidth: .infinity)
                                        .frame(height: 36)
                                        .background(Capsule().fill(Color.black.opacity(0.42)))
                                        .overlay(Capsule().stroke(focusedField == .ytKey ? UnisonTheme.emerald.opacity(0.75) : UnisonTheme.border, lineWidth: 0.8))
                                        .contentShape(Rectangle())
                                        .simultaneousGesture(TapGesture().onEnded {
                                            focusedField = .ytKey
                                        })
                                    Button("SAVE") {
                                        focusedField = nil
                                        dismissKeyboard()
                                        app.saveYouTubeApiKey(ytKeyDraft)
                                        showYtKey = false
                                    }
                                    .buttonStyle(WireOutlineButtonStyle(border: UnisonTheme.emerald, fg: UnisonTheme.emerald))
                                }
                            }
                            .padding(.top, 6)
                        } label: {
                            HStack {
                                Text("YOUTUBE API KEY")
                                    .font(UnisonTheme.mono(9.5, weight: .semibold))
                                    .tracking(1.2)
                                    .foregroundStyle(UnisonTheme.textDim)
                                Spacer()
                                Text(app.youtubeApiKey.isEmpty ? "NOT SET" : "SAVED")
                                    .font(UnisonTheme.mono(9, weight: .bold))
                                    .foregroundStyle(app.youtubeApiKey.isEmpty ? UnisonTheme.textDim : UnisonTheme.emerald)
                            }
                        }
                        .tint(UnisonTheme.textMuted)
                        .onAppear { ytKeyDraft = app.youtubeApiKey }
                    }
                }

                WirePanel(padding: 0) {
                    VStack(spacing: 0) {
                        HStack {
                            Text("UP NEXT")
                                .font(UnisonTheme.mono(9.5, weight: .bold))
                                .tracking(1.4)
                                .foregroundStyle(UnisonTheme.textMuted)
                            Spacer()
                            if totalQueueCount > 0 {
                                Button("SAVE PLAYLIST") {
                                    focusedField = nil
                                    dismissKeyboard()
                                    showSavePrompt = true
                                }
                                    .font(UnisonTheme.mono(9.5, weight: .bold))
                                    .foregroundStyle(UnisonTheme.emerald)
                            }
                        }
                        .padding(.horizontal, 16)
                        .padding(.vertical, 13)
                        .overlay(Rectangle().fill(UnisonTheme.border).frame(height: 0.7), alignment: .bottom)

                        if totalQueueCount == 0 {
                            Text("No songs queued yet. Search above to add one.")
                                .font(.system(size: 11.5))
                                .foregroundStyle(UnisonTheme.textDim)
                                .padding(.vertical, 26)
                                .frame(maxWidth: .infinity)
                        } else if isRemoteQueue {
                            ForEach(app.snapshot.queue.items) { item in
                                let current = item.id == app.snapshot.queue.current_id
                                HStack(spacing: 10) {
                                    Button { app.queueJump(item.id) } label: {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(item.title)
                                                .font(.system(size: 13, weight: current ? .bold : .regular))
                                                .foregroundStyle(current ? UnisonTheme.emerald : .white)
                                                .lineLimit(1)
                                            Text("\(UnisonTheme.sourceLabel(item.source)) · \(item.added_by) · \(UnisonTheme.formatTime(item.duration_ms))")
                                                .font(UnisonTheme.mono(9.5))
                                                .foregroundStyle(UnisonTheme.textMuted)
                                        }
                                    }
                                    Spacer()
                                    Button { app.queueRemove(item.id) } label: {
                                        Image(systemName: "xmark")
                                            .font(.system(size: 11))
                                            .foregroundStyle(UnisonTheme.textDim)
                                            .padding(6)
                                    }
                                }
                                .padding(.horizontal, 16)
                                .padding(.vertical, 12)
                                .overlay(Rectangle().fill(UnisonTheme.border).frame(height: 0.7), alignment: .bottom)
                            }
                        } else {
                            ForEach(Array(app.localYtQueue.enumerated()), id: \.offset) { idx, track in
                                let current = idx == app.localYtIndex
                                HStack(spacing: 10) {
                                    Button { app.playLocalQueueIndex(idx) } label: {
                                        HStack(spacing: 10) {
                                            if let art = track.artwork_url, let url = URL(string: art) {
                                                AsyncImage(url: url) { img in
                                                    img.resizable().scaledToFill()
                                                } placeholder: {
                                                    Color.black.opacity(0.5)
                                                }
                                                .frame(width: 40, height: 30)
                                                .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
                                            }
                                            VStack(alignment: .leading, spacing: 2) {
                                                Text(track.title)
                                                    .font(.system(size: 13, weight: current ? .bold : .regular))
                                                    .foregroundStyle(current ? UnisonTheme.emerald : .white)
                                                    .lineLimit(1)
                                                Text("\(track.artist) · YouTube Music")
                                                    .font(UnisonTheme.mono(9.5))
                                                    .foregroundStyle(UnisonTheme.textMuted)
                                                    .lineLimit(1)
                                            }
                                        }
                                    }
                                    Spacer()
                                    Button { app.removeLocalQueueIndex(idx) } label: {
                                        Image(systemName: "xmark")
                                            .font(.system(size: 11))
                                            .foregroundStyle(UnisonTheme.textDim)
                                            .padding(6)
                                    }
                                }
                                .padding(.horizontal, 16)
                                .padding(.vertical, 10)
                                .overlay(Rectangle().fill(UnisonTheme.border).frame(height: 0.7), alignment: .bottom)
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
        }
        .scrollDismissesKeyboard(.interactively)
        .onDisappear {
            focusedField = nil
        }
        .alert("Save Queue as Playlist", isPresented: $showSavePrompt) {
            TextField("Playlist name", text: $saveName)
            Button("Save") {
                app.saveCurrentQueue(name: saveName)
                saveName = ""
            }
            Button("Cancel", role: .cancel) {}
        }
    }

    private func triggerSearch(_ query: String, immediate: Bool) {
        searchTask?.cancel()
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.count >= 2 else {
            suggestions = []
            searching = false
            return
        }
        searchTask = Task {
            if !immediate {
                try? await Task.sleep(nanoseconds: 350_000_000)
                if Task.isCancelled { return }
            }
            searching = true
            let results = await app.searchTracks(query: trimmed)
            guard !Task.isCancelled else { return }
            suggestions = results
            searching = false
        }
    }
}
