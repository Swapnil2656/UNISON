import React, { useCallback, useEffect, useState } from "react";
import {
  Bookmark,
  ChevronDown,
  ChevronUp,
  Compass,
  Globe,
  Heart,
  ListMusic,
  Play,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  Upload,
} from "lucide-react";
import * as api from "../lib/api";
import { formatTime, musicSourceLabel, useAppStore } from "../store/useAppStore";

const QUICK_TAGS = ["party", "chill", "bollywood", "lofi", "workout", "night"];
const FAVS_KEY = "unison.favourites";

function loadFavourites(): api.CommunityPlaylist[] {
  try {
    const raw = localStorage.getItem(FAVS_KEY);
    const parsed = raw ? (JSON.parse(raw) as api.CommunityPlaylist[]) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function saveFavourites(items: api.CommunityPlaylist[]) {
  try {
    localStorage.setItem(FAVS_KEY, JSON.stringify(items));
  } catch {
    // Ignore storage quota errors
  }
}

const totalDurationMs = (tracks: api.PlaylistTrack[]) =>
  tracks.reduce((sum, t) => sum + (t.duration_ms || 0), 0);

const TrackListPreview: React.FC<{ tracks: api.PlaylistTrack[] }> = ({ tracks }) => (
  <div className="border-t border-[#262626] divide-y divide-[#1e1e1e]">
    {tracks.map((tr, i) => (
      <div
        key={`${tr.uri}-${i}`}
        className="px-4 py-2 flex items-center justify-between gap-3 text-[12px]"
      >
        <div className="flex items-center gap-3 min-w-0">
          <span className="font-mono text-[10px] text-white/35 tabular w-5 shrink-0">
            {String(i + 1).padStart(2, "0")}
          </span>
          <div className="min-w-0">
            <div className="text-white/90 truncate">{tr.title}</div>
            {tr.artist && <div className="text-[10.5px] text-white/45 truncate">{tr.artist}</div>}
          </div>
        </div>
        <div className="flex items-center gap-2.5 shrink-0">
          <span className="px-1.5 py-0.5 border border-[#333333] font-mono text-[9.5px] uppercase text-[#22e58b]">
            {musicSourceLabel(tr.source)}
          </span>
          {tr.duration_ms > 0 && (
            <span className="font-mono text-[10.5px] text-white/50 tabular">
              {formatTime(tr.duration_ms)}
            </span>
          )}
        </div>
      </div>
    ))}
  </div>
);

export const CommunityView: React.FC = () => {
  const { relayUrl, setView, set } = useAppStore();
  const [tab, setTab] = useState<"discover" | "favourites" | "saved">("discover");
  const [query, setQuery] = useState("");
  const [activeTag, setActiveTag] = useState("");
  const [sort, setSort] = useState<"new" | "top">("new");
  const [expandedId, setExpandedId] = useState<string | null>(null);

  const [saved, setSaved] = useState<api.SavedPlaylist[]>([]);
  const [favourites, setFavourites] = useState<api.CommunityPlaylist[]>(() => loadFavourites());
  const [feed, setFeed] = useState<api.CommunityFeedResponse | null>(null);
  const [loadingFeed, setLoadingFeed] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<{ kind: "ok" | "err"; text: string } | null>(null);

  const refreshSaved = useCallback(async () => {
    try {
      setSaved(await api.listSavedPlaylists());
    } catch {
      // Ignore transient disk errors
    }
  }, []);

  const refreshFeed = useCallback(async () => {
    setLoadingFeed(true);
    try {
      const res = await api.communityListPlaylists({
        relayUrl: relayUrl || null,
        query,
        tag: activeTag,
        sort,
      });
      setFeed(res);
    } finally {
      setLoadingFeed(false);
    }
  }, [relayUrl, query, activeTag, sort]);

  useEffect(() => {
    void refreshSaved();
  }, [refreshSaved]);

  useEffect(() => {
    if (tab === "discover") {
      const id = setTimeout(() => void refreshFeed(), 180);
      return () => clearTimeout(id);
    }
  }, [tab, refreshFeed]);

  const flash = (kind: "ok" | "err", text: string) => {
    if (kind === "ok") return;
    setStatusMsg({ kind, text });
    setTimeout(() => setStatusMsg((cur) => (cur?.text === text ? null : cur)), 3800);
  };

  const playTracks = async (
    id: string,
    tracks: api.PlaylistTrack[],
    replace: boolean,
    label: string,
  ) => {
    setBusyId(id);
    try {
      const queue = await api.loadTracksToQueue(tracks, replace, replace);
      set({ queue });
      flash("ok", replace ? `Now playing "${label}"` : `Added "${label}" to queue`);
      setView("queue");
    } catch (err) {
      flash("err", api.errorText(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleSaveFromCommunity = async (pl: api.CommunityPlaylist) => {
    setBusyId(pl.id);
    try {
      await api.saveCommunityPlaylistLocally(pl);
      await refreshSaved();
      flash("ok", `Saved "${pl.name}" to your playlists`);
    } catch (err) {
      flash("err", api.errorText(err));
    } finally {
      setBusyId(null);
    }
  };

  const favIds = new Set(favourites.map((f) => f.id));

  const handleToggleFavourite = (pl: api.CommunityPlaylist) => {
    const isFav = favIds.has(pl.id);
    if (isFav) {
      const next = favourites.filter((f) => f.id !== pl.id);
      setFavourites(next);
      saveFavourites(next);
      flash("ok", `Removed "${pl.name}" from Favourites`);
    } else {
      const next = [{ ...pl, liked_by_me: true }, ...favourites.filter((f) => f.id !== pl.id)];
      setFavourites(next);
      saveFavourites(next);
      flash("ok", `Added "${pl.name}" to Favourites`);
    }
    // Toggle server-side vote in sync so Neon `TOP` sort stays accurate (1 vote max per device).
    api.communityLikePlaylist(pl.id, relayUrl || null).catch(() => {});
  };

  const handleRemoveFavourite = (id: string, name: string) => {
    const next = favourites.filter((f) => f.id !== id);
    setFavourites(next);
    saveFavourites(next);
    flash("ok", `Removed "${name}" from Favourites`);
    api.communityLikePlaylist(id, relayUrl || null).catch(() => {});
  };

  const handlePublish = async (pl: api.SavedPlaylist) => {
    setBusyId(pl.id);
    try {
      await api.communityPublishPlaylist(pl.id, relayUrl || null);
      await refreshSaved();
      flash("ok", `Uploaded "${pl.name}" to Community`);
      void refreshFeed();
    } catch (err) {
      flash("err", api.errorText(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleUnpublish = async (pl: api.SavedPlaylist) => {
    setBusyId(pl.id);
    try {
      await api.communityUnpublishPlaylist(pl.id, relayUrl || null);
      await refreshSaved();
      flash("ok", `Removed "${pl.name}" from Community`);
      void refreshFeed();
    } catch (err) {
      flash("err", api.errorText(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleDeleteSaved = async (pl: api.SavedPlaylist) => {
    setBusyId(pl.id);
    try {
      await api.deleteSavedPlaylist(pl.id);
      await refreshSaved();
      flash("ok", `Deleted "${pl.name}"`);
    } catch (err) {
      flash("err", api.errorText(err));
    } finally {
      setBusyId(null);
    }
  };

  const savedPublishedIds = new Set(saved.map((p) => p.published_id).filter(Boolean));

  return (
    <div className="flex flex-col gap-5 px-6 pt-10 pb-6 bg-transparent flex-1 animate-view-in">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-[22px] font-bold tracking-tight text-white uppercase">
            Community
          </h2>
          <p className="text-[12.5px] text-white/55 mt-0.5">
            Discover playlists shared by other Unison listeners, or replay your saved mixes anytime.
          </p>
        </div>

        <div className="flex items-center border border-[#333333] divide-x divide-[#333333]">
          <button
            type="button"
            onClick={() => setTab("discover")}
            className={`h-9 px-4 font-mono text-[11px] font-bold uppercase tracking-wider flex items-center gap-1.5 transition-colors ${
              tab === "discover"
                ? "bg-[#22e58b] text-black"
                : "bg-black/30 text-white/70 hover:text-white"
            }`}
          >
            <Compass className="w-3.5 h-3.5" />
            Discover
          </button>
          <button
            type="button"
            onClick={() => setTab("favourites")}
            className={`h-9 px-4 font-mono text-[11px] font-bold uppercase tracking-wider flex items-center gap-1.5 transition-colors ${
              tab === "favourites"
                ? "bg-[#22e58b] text-black"
                : "bg-black/30 text-white/70 hover:text-white"
            }`}
          >
            <Heart className="w-3.5 h-3.5" />
            Favourites ({favourites.length})
          </button>
          <button
            type="button"
            onClick={() => {
              setTab("saved");
              void refreshSaved();
            }}
            className={`h-9 px-4 font-mono text-[11px] font-bold uppercase tracking-wider flex items-center gap-1.5 transition-colors ${
              tab === "saved"
                ? "bg-[#22e58b] text-black"
                : "bg-black/30 text-white/70 hover:text-white"
            }`}
          >
            <Bookmark className="w-3.5 h-3.5" />
            Saved ({saved.length})
          </button>
        </div>
      </div>

      {statusMsg && statusMsg.kind === "err" && (
        <div className="px-4 py-2.5 border border-[#ff2d55] bg-[#ff2d55]/10 font-mono text-[11.5px] text-[#ff8aa0]">
          {statusMsg.text}
        </div>
      )}

      {/* DISCOVER TAB */}
      {tab === "discover" && (
        <div className="flex flex-col gap-4">
          {/* Search + Sort + Tags */}
          <div className="lg-panel p-4 flex flex-col gap-3">
            <div className="flex flex-wrap items-center gap-2">
              <div className="relative flex-1 min-w-[200px]">
                <Search className="w-3.5 h-3.5 text-white/40 absolute left-3 top-1/2 -translate-y-1/2" />
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="Search playlists, songs, artists, or creators…"
                  className="lg-input w-full h-9 pl-9 pr-3 text-[12.5px]"
                />
              </div>

              <div className="flex border border-[#333333] divide-x divide-[#333333]">
                {(["new", "top"] as const).map((s) => (
                  <button
                    key={s}
                    type="button"
                    onClick={() => setSort(s)}
                    className={`h-9 px-3 font-mono text-[10.5px] uppercase font-bold ${
                      sort === s ? "bg-white text-black" : "bg-black/30 text-white/65 hover:text-white"
                    }`}
                  >
                    {s}
                  </button>
                ))}
              </div>

              <button
                type="button"
                onClick={() => void refreshFeed()}
                disabled={loadingFeed}
                className="lg-btn h-9 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1.5"
              >
                <RefreshCw className={`w-3.5 h-3.5 ${loadingFeed ? "animate-spin text-[#22e58b]" : ""}`} />
                Refresh
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={() => setActiveTag("")}
                className={`h-6 px-2.5 border font-mono text-[10px] uppercase ${
                  activeTag === ""
                    ? "border-[#22e58b] bg-[#22e58b]/15 text-[#22e58b]"
                    : "border-[#303030] text-white/55 hover:text-white"
                }`}
              >
                All
              </button>
              {QUICK_TAGS.map((tag) => (
                <button
                  key={tag}
                  type="button"
                  onClick={() => setActiveTag(activeTag === tag ? "" : tag)}
                  className={`h-6 px-2.5 border font-mono text-[10px] uppercase ${
                    activeTag === tag
                      ? "border-[#22e58b] bg-[#22e58b]/15 text-[#22e58b]"
                      : "border-[#303030] text-white/55 hover:text-white"
                  }`}
                >
                  #{tag}
                </button>
              ))}
            </div>
          </div>

          {/* Offline / Redeploy note */}
          {feed && !feed.online && feed.note && (
            <div className="lg-panel p-4 border-amber-400/40 flex flex-wrap items-center justify-between gap-3">
              <div className="text-[12px] text-amber-200/90 leading-relaxed max-w-2xl">
                {feed.note}
              </div>
              <button
                type="button"
                onClick={() => setTab("saved")}
                className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase shrink-0"
              >
                Open Saved ({saved.length})
              </button>
            </div>
          )}

          {/* Feed Cards */}
          <div className="flex flex-col gap-3">
            {feed?.online && feed.playlists.length === 0 && !loadingFeed && (
              <div className="lg-panel py-12 px-4 flex flex-col items-center justify-center gap-2 text-center">
                <Globe className="w-7 h-7 text-white/25" />
                <div className="text-[14px] font-semibold text-white/75">
                  No community playlists yet
                </div>
                <div className="text-[12px] text-white/45 max-w-sm">
                  Build a mix in Queue, click Save Playlist, and share it so others can discover it first.
                </div>
                <button
                  type="button"
                  onClick={() => setView("queue")}
                  className="lg-btn-accent mt-2 h-9 px-4 font-mono text-[11px] font-bold uppercase"
                >
                  Go to Queue
                </button>
              </div>
            )}

            {feed?.playlists.map((pl) => {
              const expanded = expandedId === pl.id;
              const isSaved = savedPublishedIds.has(pl.id);
              const dur = totalDurationMs(pl.tracks);
              return (
                <div key={pl.id} className="lg-panel flex flex-col">
                  <div className="p-4 flex flex-wrap items-center justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[15px] font-bold text-white truncate">{pl.name}</span>
                        <span className="font-mono text-[10px] text-white/45">
                          by {pl.author}
                        </span>
                      </div>
                      {pl.description && (
                        <p className="text-[12px] text-white/60 mt-1 line-clamp-2">{pl.description}</p>
                      )}
                      <div className="flex flex-wrap items-center gap-2 mt-2 font-mono text-[10px] uppercase text-white/50">
                        <span>{pl.tracks.length} tracks</span>
                        {dur > 0 && <span>· {formatTime(dur)}</span>}
                        {pl.tags.map((tag) => (
                          <span key={tag} className="text-[#22e58b]">
                            #{tag}
                          </span>
                        ))}
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                      {(() => {
                        const isFav = favIds.has(pl.id);
                        return (
                          <button
                            type="button"
                            onClick={() => handleToggleFavourite(pl)}
                            className={`lg-btn h-8 px-2.5 font-mono text-[10.5px] uppercase flex items-center gap-1 ${
                              isFav
                                ? "border-[#ff2d55] bg-[#ff2d55]/15 text-white hover:bg-[#ff2d55]/25"
                                : ""
                            }`}
                            title={
                              isFav
                                ? "Click to remove from Favourites"
                                : "Add to Favourites"
                            }
                          >
                            <Heart
                              className={`w-3.5 h-3.5 text-[#ff2d55] ${
                                isFav ? "fill-[#ff2d55]" : ""
                              }`}
                            />
                            {isFav ? "Favourited" : "Favourite"}
                          </button>
                        );
                      })()}
                      <button
                        type="button"
                        disabled={busyId === pl.id || isSaved}
                        onClick={() => void handleSaveFromCommunity(pl)}
                        className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1"
                      >
                        <Bookmark className={`w-3.5 h-3.5 ${isSaved ? "text-[#22e58b] fill-current" : ""}`} />
                        {isSaved ? "Saved" : "Save"}
                      </button>
                      <button
                        type="button"
                        disabled={busyId === pl.id}
                        onClick={() => void playTracks(pl.id, pl.tracks, false, pl.name)}
                        className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1"
                      >
                        <Plus className="w-3.5 h-3.5" />
                        Queue
                      </button>
                      <button
                        type="button"
                        disabled={busyId === pl.id}
                        onClick={() => void playTracks(pl.id, pl.tracks, true, pl.name)}
                        className="lg-btn-accent h-8 px-3.5 font-mono text-[10.5px] font-bold uppercase flex items-center gap-1"
                      >
                        <Play className="w-3.5 h-3.5 fill-current" />
                        Play
                      </button>
                      <button
                        type="button"
                        onClick={() => setExpandedId(expanded ? null : pl.id)}
                        className="lg-btn h-8 w-8 flex items-center justify-center"
                        title={expanded ? "Hide tracks" : "Show tracks"}
                      >
                        {expanded ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
                      </button>
                    </div>
                  </div>
                  {expanded && <TrackListPreview tracks={pl.tracks} />}
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* FAVOURITES TAB */}
      {tab === "favourites" && (
        <div className="flex flex-col gap-3">
          {favourites.length === 0 ? (
            <div className="lg-panel py-12 px-4 flex flex-col items-center justify-center gap-2 text-center">
              <Heart className="w-8 h-8 text-white/25" />
              <div className="text-[14px] font-semibold text-white/75">
                No favourite playlists yet
              </div>
              <div className="text-[12px] text-white/45 max-w-sm">
                Click <span className="text-white">Favourite</span> on any playlist in Discover to pin it here for quick replay.
              </div>
              <button
                type="button"
                onClick={() => setTab("discover")}
                className="lg-btn-accent mt-2 h-9 px-4 font-mono text-[11px] font-bold uppercase"
              >
                Browse Discover
              </button>
            </div>
          ) : (
            favourites.map((pl) => {
              const expanded = expandedId === pl.id;
              const isSaved = savedPublishedIds.has(pl.id);
              const dur = totalDurationMs(pl.tracks);
              return (
                <div key={pl.id} className="lg-panel flex flex-col">
                  <div className="p-4 flex flex-wrap items-center justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[15px] font-bold text-white truncate">{pl.name}</span>
                        <span className="font-mono text-[10px] text-white/45">
                          by {pl.author}
                        </span>
                      </div>
                      {pl.description && (
                        <p className="text-[12px] text-white/60 mt-1 line-clamp-2">{pl.description}</p>
                      )}
                      <div className="flex flex-wrap items-center gap-2 mt-2 font-mono text-[10px] uppercase text-white/50">
                        <span>{pl.tracks.length} tracks</span>
                        {dur > 0 && <span>· {formatTime(dur)}</span>}
                        {pl.tags.map((tag) => (
                          <span key={tag} className="text-[#22e58b]">
                            #{tag}
                          </span>
                        ))}
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        disabled={busyId === pl.id || isSaved}
                        onClick={() => void handleSaveFromCommunity(pl)}
                        className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1"
                      >
                        <Bookmark className={`w-3.5 h-3.5 ${isSaved ? "text-[#22e58b] fill-current" : ""}`} />
                        {isSaved ? "Saved" : "Save"}
                      </button>
                      <button
                        type="button"
                        disabled={busyId === pl.id}
                        onClick={() => void playTracks(pl.id, pl.tracks, false, pl.name)}
                        className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1"
                      >
                        <Plus className="w-3.5 h-3.5" />
                        Queue
                      </button>
                      <button
                        type="button"
                        disabled={busyId === pl.id}
                        onClick={() => void playTracks(pl.id, pl.tracks, true, pl.name)}
                        className="lg-btn-accent h-8 px-3.5 font-mono text-[10.5px] font-bold uppercase flex items-center gap-1"
                      >
                        <Play className="w-3.5 h-3.5 fill-current" />
                        Play
                      </button>
                      <button
                        type="button"
                        onClick={() => setExpandedId(expanded ? null : pl.id)}
                        className="lg-btn h-8 w-8 flex items-center justify-center"
                        title={expanded ? "Hide tracks" : "Show tracks"}
                      >
                        {expanded ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleRemoveFavourite(pl.id, pl.name)}
                        className="lg-btn-danger h-8 w-8 flex items-center justify-center"
                        title="Remove from Favourites"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                  {expanded && <TrackListPreview tracks={pl.tracks} />}
                </div>
              );
            })
          )}
        </div>
      )}

      {/* SAVED TAB */}
      {tab === "saved" && (
        <div className="flex flex-col gap-3">
          {saved.length === 0 ? (
            <div className="lg-panel py-12 px-4 flex flex-col items-center justify-center gap-2 text-center">
              <ListMusic className="w-8 h-8 text-white/25" />
              <div className="text-[14px] font-semibold text-white/75">No saved playlists yet</div>
              <div className="text-[12px] text-white/45 max-w-sm">
                Add songs in the Queue tab and click <span className="text-white">Save Playlist</span> to keep them for later or share with the community.
              </div>
              <button
                type="button"
                onClick={() => setView("queue")}
                className="lg-btn-accent mt-2 h-9 px-4 font-mono text-[11px] font-bold uppercase"
              >
                Open Queue
              </button>
            </div>
          ) : (
            saved.map((pl) => {
              const expanded = expandedId === pl.id;
              const isPublished = Boolean(pl.published_id);
              const dur = totalDurationMs(pl.tracks);
              return (
                <div key={pl.id} className="lg-panel flex flex-col">
                  <div className="p-4 flex flex-wrap items-center justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[15px] font-bold text-white truncate">{pl.name}</span>
                        {isPublished && (
                          <span className="px-1.5 py-0.5 border border-[#22e58b] font-mono text-[9.5px] uppercase text-[#22e58b]">
                            Shared
                          </span>
                        )}
                      </div>
                      {pl.description && (
                        <p className="text-[12px] text-white/60 mt-1 line-clamp-2">{pl.description}</p>
                      )}
                      <div className="flex flex-wrap items-center gap-2 mt-2 font-mono text-[10px] uppercase text-white/50">
                        <span>{pl.tracks.length} tracks</span>
                        {dur > 0 && <span>· {formatTime(dur)}</span>}
                        {pl.tags.map((tag) => (
                          <span key={tag} className="text-[#22e58b]">
                            #{tag}
                          </span>
                        ))}
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                      {isPublished ? (
                        <button
                          type="button"
                          disabled={busyId === pl.id}
                          onClick={() => void handleUnpublish(pl)}
                          className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1"
                          title="Remove from public Community feed"
                        >
                          <Globe className="w-3.5 h-3.5 text-[#22e58b]" />
                          Unshare
                        </button>
                      ) : (
                        <button
                          type="button"
                          disabled={busyId === pl.id}
                          onClick={() => void handlePublish(pl)}
                          className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1"
                          title="Upload to Community"
                        >
                          <Upload className="w-3.5 h-3.5 text-[#22e58b]" />
                          Share
                        </button>
                      )}
                      <button
                        type="button"
                        disabled={busyId === pl.id}
                        onClick={() => void playTracks(pl.id, pl.tracks, false, pl.name)}
                        className="lg-btn h-8 px-3 font-mono text-[10.5px] uppercase flex items-center gap-1"
                      >
                        <Plus className="w-3.5 h-3.5" />
                        Queue
                      </button>
                      <button
                        type="button"
                        disabled={busyId === pl.id}
                        onClick={() => void playTracks(pl.id, pl.tracks, true, pl.name)}
                        className="lg-btn-accent h-8 px-3.5 font-mono text-[10.5px] font-bold uppercase flex items-center gap-1"
                      >
                        <Play className="w-3.5 h-3.5 fill-current" />
                        Play
                      </button>
                      <button
                        type="button"
                        onClick={() => setExpandedId(expanded ? null : pl.id)}
                        className="lg-btn h-8 w-8 flex items-center justify-center"
                        title={expanded ? "Hide tracks" : "Show tracks"}
                      >
                        {expanded ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
                      </button>
                      <button
                        type="button"
                        disabled={busyId === pl.id}
                        onClick={() => void handleDeleteSaved(pl)}
                        className="lg-btn-danger h-8 w-8 flex items-center justify-center"
                        title="Delete saved playlist"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                  {expanded && <TrackListPreview tracks={pl.tracks} />}
                </div>
              );
            })
          )}
        </div>
      )}
    </div>
  );
};
