import React, { useEffect, useState } from "react";
import { Check, Copy, Link2, Music, Plus, Search, Unlink, X } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import * as api from "../lib/api";
import { formatTime, useAppStore } from "../store/useAppStore";

interface Props {
  onClose: () => void;
}

export const AddTrackModal: React.FC<Props> = ({ onClose }) => {
  const { musicApps, refreshMusicApps, addMusicTrackToQueue, busy } = useAppStore();
  const [linkInput, setLinkInput] = useState("");
  const [searchInput, setSearchInput] = useState("");
  const [searchSource, setSearchSource] = useState<"spotify" | "apple_music" | "youtube_music">("spotify");
  const [searchResults, setSearchResults] = useState<api.MusicTrackInfo[]>([]);
  const [searching, setSearching] = useState(false);
  const [hasSearched, setHasSearched] = useState(false);
  const [resolving, setResolving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [spotifyAuth, setSpotifyAuth] = useState<api.SpotifyAuthStatus | null>(null);
  const [clientIdInput, setClientIdInput] = useState("");
  const [showSpotifySetup, setShowSpotifySetup] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [copiedUri, setCopiedUri] = useState(false);

  const [ytAuth, setYtAuth] = useState<api.YoutubeAuthStatus | null>(null);
  const [ytKeyInput, setYtKeyInput] = useState("");
  const [showYtSetup, setShowYtSetup] = useState(false);
  const [savingYt, setSavingYt] = useState(false);

  useEffect(() => {
    refreshMusicApps();
    api
      .spotifyStatus()
      .then((st) => {
        setSpotifyAuth(st);
        if (st.client_id) setClientIdInput(st.client_id);
        setSearchSource(st.connected ? "spotify" : "apple_music");
      })
      .catch(() => {});
    api
      .youtubeStatus()
      .then((st) => setYtAuth(st))
      .catch(() => {});
  }, [refreshMusicApps]);

  const runSearch = async (
    query: string,
    source: "spotify" | "apple_music" | "youtube_music" = searchSource,
  ) => {
    const q = query.trim();
    if (q.length < 2) {
      setSearchResults([]);
      setHasSearched(false);
      return;
    }
    setError(null);
    setSearching(true);
    try {
      const hits =
        source === "spotify" && spotifyAuth?.connected
          ? await api.spotifySearchTracks(q)
          : source === "youtube_music" && ytAuth?.configured
            ? await api.youtubeSearchTracks(q)
            : await api.searchAppleMusicLibrary(q);
      setSearchResults(hits);
      setHasSearched(true);
    } catch (err) {
      setError(api.errorText(err));
    } finally {
      setSearching(false);
    }
  };

  // Live debounced song suggestions as the user types
  useEffect(() => {
    const q = searchInput.trim();
    if (q.length < 2) {
      setSearchResults([]);
      setHasSearched(false);
      return;
    }
    const id = setTimeout(() => {
      runSearch(q, searchSource);
    }, 280);
    return () => clearTimeout(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [searchInput, searchSource, spotifyAuth?.connected, ytAuth?.configured]);

  const playableApps = musicApps.filter((a) => a.title && a.running);

  const handleConnectSpotify = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setConnecting(true);
    try {
      const st = await api.spotifyConnect(clientIdInput);
      setSpotifyAuth(st);
      setShowSpotifySetup(false);
      setSearchSource("spotify");
      if (searchInput.trim().length >= 2) runSearch(searchInput, "spotify");
    } catch (err) {
      setError(api.errorText(err));
    } finally {
      setConnecting(false);
    }
  };

  const handleDisconnectSpotify = async () => {
    try {
      const st = await api.spotifyDisconnect();
      setSpotifyAuth(st);
      setSearchSource("apple_music");
    } catch (err) {
      setError(api.errorText(err));
    }
  };

  const handleSaveYtKey = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setSavingYt(true);
    try {
      const st = await api.youtubeSaveKey(ytKeyInput);
      setYtAuth(st);
      setYtKeyInput("");
      setShowYtSetup(false);
      setSearchSource("youtube_music");
      if (searchInput.trim().length >= 2) runSearch(searchInput, "youtube_music");
    } catch (err) {
      setError(api.errorText(err));
    } finally {
      setSavingYt(false);
    }
  };

  const handleClearYtKey = async () => {
    try {
      const st = await api.youtubeClearKey();
      setYtAuth(st);
      setSearchSource(spotifyAuth?.connected ? "spotify" : "apple_music");
    } catch (err) {
      setError(api.errorText(err));
    }
  };

  const handleAddNowPlaying = async (app: api.MusicAppState) => {
    setError(null);
    const source = app.app_name === "Spotify" ? "spotify" : "apple_music";
    const ok = await addMusicTrackToQueue({
      title: app.title ?? app.app_name,
      artist: app.artist,
      source,
      uri: app.track_uri ?? "",
      duration_ms: app.duration_ms ?? 0,
    });
    if (ok) onClose();
  };

  const handleAddLink = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = linkInput.trim();
    if (!trimmed) return;
    setError(null);
    setResolving(true);
    try {
      const resolved = await api.resolveMusicLink(trimmed);
      const ok = await addMusicTrackToQueue(resolved);
      if (ok) onClose();
    } catch (err) {
      setError(api.errorText(err));
    } finally {
      setResolving(false);
    }
  };

  const handleAddTrack = async (track: api.MusicTrackInfo) => {
    const ok = await addMusicTrackToQueue(track);
    if (ok) onClose();
  };

  const copyRedirect = async () => {
    const uri = spotifyAuth?.redirect_uri ?? "http://127.0.0.1:43821/callback";
    await api.copyText(uri);
    setCopiedUri(true);
    setTimeout(() => setCopiedUri(false), 1600);
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/80 flex items-center justify-center p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="w-full max-w-[560px] max-h-[86vh] bg-black border border-[#333333] flex flex-col animate-modal-pop">
        {/* Pinned Header */}
        <div className="px-5 py-3.5 border-b border-[#262626] flex items-center justify-between gap-3 shrink-0">
          <div>
            <div className="font-mono text-[9.5px] uppercase tracking-[0.16em] text-[#22e58b]">
              Queue // Music Apps
            </div>
            <h2 className="text-[18px] font-bold text-white uppercase tracking-tight">Add Track</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close"
            className="w-8 h-8 border border-[#333333] flex items-center justify-center text-white/70 hover:text-white hover:border-white"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Scrollable Body */}
        <div className="p-5 overflow-y-auto min-h-0 flex-1 flex flex-col gap-5">
          {error && (
            <div className="px-3 py-2 border border-[#ff2d55] bg-[#140004] text-[12px] text-rose-100">
              {error}
            </div>
          )}

          {/* Spotify PKCE Connection Strip */}
          <div className="border border-[#262626] bg-[#060606]">
            <div className="px-3.5 py-2.5 flex items-center justify-between gap-3">
              <div className="flex items-center gap-2 min-w-0">
                <span
                  className={`keep-round w-2 h-2 rounded-full shrink-0 ${
                    spotifyAuth?.connected ? "bg-[#22e58b]" : "bg-[#666666]"
                  }`}
                />
                <span className="font-mono text-[10.5px] uppercase tracking-wider text-white truncate">
                  {spotifyAuth?.connected
                    ? "Spotify Connected · 1-Click Search & Auto-Play"
                    : "Connect Spotify for 1-Click Full-Song Search"}
                </span>
              </div>
              {spotifyAuth?.connected ? (
                <button
                  type="button"
                  onClick={handleDisconnectSpotify}
                  className="h-7 px-2.5 border border-[#333333] text-white/65 hover:text-white font-mono text-[9.5px] uppercase flex items-center gap-1 shrink-0"
                >
                  <Unlink className="w-3 h-3" />
                  Disconnect
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => setShowSpotifySetup((v) => !v)}
                  className="h-7 px-3 bg-[#22e58b] text-black font-mono text-[9.5px] font-bold uppercase shrink-0 hover:brightness-105"
                >
                  {showSpotifySetup ? "Hide" : "Connect Spotify"}
                </button>
              )}
            </div>

            {showSpotifySetup && !spotifyAuth?.connected && (
              <form
                onSubmit={handleConnectSpotify}
                className="px-3.5 py-3 border-t border-[#262626] flex flex-col gap-2.5"
              >
                <div className="text-[11.5px] text-white/65 leading-relaxed">
                  1. Open the{" "}
                  <button
                    type="button"
                    onClick={() => openUrl("https://developer.spotify.com/dashboard").catch(() => {})}
                    className="text-[#22e58b] underline hover:text-white"
                  >
                    Spotify Developer Dashboard
                  </button>
                  , create a free app, and add this Redirect URI:
                </div>
                <div className="flex items-center gap-2 border border-[#303030] bg-black px-2.5 h-8">
                  <code className="font-mono text-[10.5px] text-white/85 flex-1 truncate selectable">
                    {spotifyAuth?.redirect_uri ?? "http://127.0.0.1:43821/callback"}
                  </code>
                  <button
                    type="button"
                    onClick={copyRedirect}
                    className="font-mono text-[9.5px] uppercase text-[#22e58b] hover:text-white flex items-center gap-1 shrink-0"
                  >
                    {copiedUri ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
                    {copiedUri ? "Copied" : "Copy"}
                  </button>
                </div>
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={clientIdInput}
                    onChange={(e) => setClientIdInput(e.target.value)}
                    placeholder="Paste your Spotify Client ID…"
                    className="lg-input flex-1 h-9 px-3 font-mono text-[11px] placeholder:text-white/30"
                  />
                  <button
                    type="submit"
                    disabled={connecting || clientIdInput.trim().length < 16}
                    className="h-9 px-4 bg-[#22e58b] text-black font-mono text-[10.5px] font-bold uppercase shrink-0"
                  >
                    {connecting ? "Waiting…" : "Sign In"}
                  </button>
                </div>
              </form>
            )}
          </div>

          {/* Optional YouTube Data API v3 Key Strip */}
          <div className="border border-[#262626] bg-[#060606]">
            <div className="px-3.5 py-2.5 flex items-center justify-between gap-3">
              <div className="flex items-center gap-2 min-w-0">
                <span
                  className={`keep-round w-2 h-2 rounded-full shrink-0 ${
                    ytAuth?.configured ? "bg-[#ff2d55]" : "bg-[#666666]"
                  }`}
                />
                <span className="font-mono text-[10.5px] uppercase tracking-wider text-white truncate">
                  {ytAuth?.configured
                    ? `YT Music Ready (${ytAuth.key_preview})`
                    : "Connect YT Music Search (Free API Key)"}
                </span>
              </div>
              {ytAuth?.configured ? (
                <button
                  type="button"
                  onClick={handleClearYtKey}
                  className="h-7 px-2.5 border border-[#333333] text-white/65 hover:text-white font-mono text-[9.5px] uppercase flex items-center gap-1 shrink-0"
                >
                  <Unlink className="w-3 h-3" />
                  Remove
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => setShowYtSetup((v) => !v)}
                  className="h-7 px-3 border border-[#404040] bg-black text-white font-mono text-[9.5px] font-bold uppercase shrink-0 hover:border-white"
                >
                  {showYtSetup ? "Hide" : "Add Key"}
                </button>
              )}
            </div>

            {showYtSetup && !ytAuth?.configured && (
              <form
                onSubmit={handleSaveYtKey}
                className="px-3.5 py-3 border-t border-[#262626] flex flex-col gap-2.5"
              >
                <div className="text-[11.5px] text-white/65 leading-relaxed">
                  Create a free key in{" "}
                  <button
                    type="button"
                    onClick={() =>
                      openUrl("https://console.cloud.google.com/apis/library/youtube.googleapis.com").catch(
                        () => {},
                      )
                    }
                    className="text-[#22e58b] underline hover:text-white"
                  >
                    Google Cloud Console
                  </button>
                  , enable <strong>YouTube Data API v3</strong>, then create an API key and paste it below:
                </div>
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={ytKeyInput}
                    onChange={(e) => setYtKeyInput(e.target.value)}
                    placeholder="Paste YouTube Data API v3 key…"
                    className="lg-input flex-1 h-9 px-3 font-mono text-[11px] placeholder:text-white/30"
                  />
                  <button
                    type="submit"
                    disabled={savingYt || ytKeyInput.trim().length < 16}
                    className="h-9 px-4 bg-white text-black font-mono text-[10.5px] font-bold uppercase hover:bg-[#22e58b] shrink-0"
                  >
                    {savingYt ? "Saving…" : "Save Key"}
                  </button>
                </div>
              </form>
            )}
          </div>

          {/* 1. Live Song Search */}
          <form
            onSubmit={(e) => {
              e.preventDefault();
              runSearch(searchInput, searchSource);
            }}
            className="flex flex-col gap-2"
          >
            <div className="flex items-center justify-between gap-2">
              <label
                htmlFor="music-search-input"
                className="font-mono text-[10px] uppercase tracking-[0.14em] text-white/50 flex items-center gap-1.5"
              >
                <Search className="w-3.5 h-3.5" />
                Search Song
              </label>
              <div className="flex border border-[#333333] divide-x divide-[#333333]">
                <button
                  type="button"
                  onClick={() => {
                    if (spotifyAuth?.connected) setSearchSource("spotify");
                    else setShowSpotifySetup(true);
                  }}
                  className={`h-6 px-2.5 font-mono text-[9.5px] font-bold uppercase ${
                    searchSource === "spotify" && spotifyAuth?.connected
                      ? "bg-[#22e58b] text-black"
                      : "bg-black text-white/55 hover:text-white"
                  }`}
                >
                  Spotify
                </button>
                <button
                  type="button"
                  onClick={() => setSearchSource("apple_music")}
                  className={`h-6 px-2.5 font-mono text-[9.5px] font-bold uppercase ${
                    searchSource === "apple_music"
                      ? "bg-white text-black"
                      : "bg-black text-white/55 hover:text-white"
                  }`}
                >
                  Apple Music
                </button>
                <button
                  type="button"
                  onClick={() => {
                    if (ytAuth?.configured) setSearchSource("youtube_music");
                    else setShowYtSetup(true);
                  }}
                  className={`h-6 px-2.5 font-mono text-[9.5px] font-bold uppercase ${
                    searchSource === "youtube_music" && ytAuth?.configured
                      ? "bg-[#ff2d55] text-white"
                      : "bg-black text-white/55 hover:text-white"
                  }`}
                >
                  YT Music
                </button>
              </div>
            </div>

            <div className="flex gap-2">
              <input
                id="music-search-input"
                type="text"
                value={searchInput}
                onChange={(e) => setSearchInput(e.target.value)}
                placeholder={
                  searchSource === "spotify" && spotifyAuth?.connected
                    ? "Search any Spotify song or artist…"
                    : searchSource === "youtube_music" && ytAuth?.configured
                      ? "Search YouTube Music songs…"
                      : "Search song name or artist…"
                }
                className="lg-input flex-1 h-9 px-3 text-[12.5px] placeholder:text-white/30"
              />
              <button
                type="submit"
                disabled={searching || searchInput.trim().length < 2}
                className="h-9 px-3 border border-[#404040] bg-black text-white font-mono text-[10.5px] font-bold uppercase hover:border-white shrink-0"
              >
                {searching ? "…" : "Search"}
              </button>
            </div>

            {searching && (
              <div className="px-3 py-2 border border-[#262626] font-mono text-[10.5px] text-white/45">
                Searching{" "}
                {searchSource === "spotify" && spotifyAuth?.connected
                  ? "Spotify"
                  : searchSource === "youtube_music" && ytAuth?.configured
                    ? "YouTube Music"
                    : "song catalog"}
                …
              </div>
            )}

            {!searching && searchResults.length > 0 && (
              <div className="mt-1 border border-[#262626] divide-y divide-[#262626] max-h-56 overflow-y-auto">
                {searchResults.map((track) => {
                  const isDirectSpotify = track.uri.startsWith("spotify:track:");
                  const isDirectMusic = track.uri.startsWith("music:track:");
                  const isYt = track.source === "youtube_music";
                  return (
                    <div
                      key={track.uri}
                      className="px-3 py-2.5 flex items-center justify-between gap-3 bg-[#060606]"
                    >
                      <div className="min-w-0">
                        <div className="text-[12.5px] font-semibold text-white truncate">
                          {track.title}
                        </div>
                        <div className="font-mono text-[10px] text-white/45 truncate">
                          {track.artist ?? "Unknown artist"}
                          {track.duration_ms > 0 ? ` · ${formatTime(track.duration_ms)}` : ""}
                          {isDirectSpotify
                            ? " · SPOTIFY"
                            : isYt
                              ? " · YT MUSIC"
                              : isDirectMusic
                                ? " · IN LIBRARY"
                                : " · APPLE MUSIC"}
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={busy === "queue"}
                        onClick={() => handleAddTrack(track)}
                        className={`h-7 px-3 font-mono text-[9.5px] font-bold uppercase flex items-center gap-1 shrink-0 ${
                          isDirectSpotify
                            ? "bg-[#22e58b] text-black hover:brightness-105"
                            : "bg-white text-black hover:bg-[#22e58b]"
                        }`}
                      >
                        <Plus className="w-3 h-3" />
                        Add
                      </button>
                    </div>
                  );
                })}
              </div>
            )}

            {!searching && hasSearched && searchResults.length === 0 && (
              <div className="px-3 py-2 border border-[#262626] font-mono text-[10.5px] text-white/45">
                No song suggestions found for “{searchInput.trim()}”.
              </div>
            )}
          </form>

          {/* 2. Currently Playing in Spotify / Apple Music */}
          {playableApps.length > 0 && (
            <div className="flex flex-col gap-2">
              <div className="font-mono text-[10px] uppercase tracking-[0.14em] text-white/50">
                Now Playing on This Mac
              </div>
              {playableApps.map((app) => (
                <div
                  key={app.app_name}
                  className="p-2.5 border border-[#262626] bg-[#060606] flex items-center justify-between gap-3"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    {app.artwork_url ? (
                      <img
                        src={app.artwork_url}
                        alt={app.title ?? app.app_name}
                        className="w-10 h-10 object-cover border border-[#333333] shrink-0"
                      />
                    ) : (
                      <div className="w-10 h-10 border border-[#333333] flex items-center justify-center shrink-0">
                        <Music className="w-4 h-4 text-white/40" />
                      </div>
                    )}
                    <div className="min-w-0">
                      <div className="text-[13px] font-semibold text-white truncate">{app.title}</div>
                      <div className="font-mono text-[10px] text-white/50 truncate">
                        {app.app_name === "Music" ? "APPLE MUSIC" : "SPOTIFY"}
                        {app.artist ? ` · ${app.artist}` : ""}
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={busy === "queue"}
                    onClick={() => handleAddNowPlaying(app)}
                    className="h-8 px-3 bg-[#22e58b] text-black font-mono text-[10.5px] font-bold uppercase flex items-center gap-1 shrink-0 hover:brightness-105"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    Add
                  </button>
                </div>
              ))}
            </div>
          )}

          {/* 3. Paste Link Fallback */}
          <form onSubmit={handleAddLink} className="flex flex-col gap-2">
            <label
              htmlFor="music-link-input"
              className="font-mono text-[10px] uppercase tracking-[0.14em] text-white/50 flex items-center gap-1.5"
            >
              <Link2 className="w-3.5 h-3.5" />
              Or Paste Song Link
            </label>
            <div className="flex gap-2">
              <input
                id="music-link-input"
                type="text"
                value={linkInput}
                onChange={(e) => setLinkInput(e.target.value)}
                placeholder="https://open.spotify.com/track/…"
                className="lg-input flex-1 h-9 px-3 font-mono text-[11.5px] placeholder:text-white/30"
              />
              <button
                type="submit"
                disabled={resolving || busy === "queue" || !linkInput.trim()}
                className="h-9 px-4 bg-white text-black font-mono text-[10.5px] font-bold uppercase hover:bg-[#22e58b] shrink-0"
              >
                {resolving ? "Adding…" : "Add Link"}
              </button>
            </div>
          </form>
        </div>

        {/* Pinned Footer */}
        <div className="px-5 py-3 border-t border-[#262626] flex items-center justify-between gap-3 shrink-0">
          <span className="font-mono text-[9.5px] text-white/45 tracking-wide">
            Plays silently in the background — Unison stays in front.
          </span>
          <button
            type="button"
            onClick={onClose}
            className="h-8 px-4 border border-[#404040] text-white font-mono text-[10.5px] font-bold uppercase hover:border-white"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
};
