import React, { useState } from "react";
import { BookmarkPlus, Globe, X } from "lucide-react";
import * as api from "../lib/api";
import { musicSourceLabel, useAppStore } from "../store/useAppStore";

interface Props {
  onClose: () => void;
  onSaved?: (playlist: api.SavedPlaylist, published: boolean) => void;
}

export const SavePlaylistModal: React.FC<Props> = ({ onClose, onSaved }) => {
  const { queue, relayUrl, setView } = useAppStore();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [tagsText, setTagsText] = useState("");
  const [shareNow, setShareNow] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const playable = queue.items.filter(
    (i) =>
      i.file_name.startsWith("spotify:") ||
      i.file_name.startsWith("music:") ||
      i.file_name.startsWith("https://"),
  );
  const sourceCounts = playable.reduce<Record<string, number>>((acc, item) => {
    const label = musicSourceLabel(item.source);
    acc[label] = (acc[label] ?? 0) + 1;
    return acc;
  }, {});

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setError("Enter a name for your playlist.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const tags = tagsText
        .split(",")
        .map((t) => t.trim())
        .filter(Boolean);
      let saved = await api.saveQueueAsPlaylist({
        name: name.trim(),
        description: description.trim() || undefined,
        tags,
      });

      let published = false;
      if (shareNow) {
        try {
          saved = await api.communityPublishPlaylist(saved.id, relayUrl || null);
          published = true;
        } catch (pubErr) {
          setError(`Saved locally, but Community upload failed: ${api.errorText(pubErr)}`);
          setSaving(false);
          onSaved?.(saved, false);
          return;
        }
      }
      onSaved?.(saved, published);
      onClose();
      setView("community");
    } catch (err) {
      setError(api.errorText(err));
      setSaving(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/75 flex items-center justify-center p-4"
      role="dialog"
      aria-modal="true"
      aria-label="Save queue as playlist"
      onClick={onClose}
    >
      <form
        onSubmit={handleSave}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md bg-[#050505] border border-[#333333] flex flex-col"
      >
        <div className="px-5 py-4 border-b border-[#262626] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <BookmarkPlus className="w-4 h-4 text-[#22e58b]" />
            <h3 className="text-[14px] font-bold uppercase tracking-wider text-white">
              Save Queue as Playlist
            </h3>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-7 h-7 flex items-center justify-center text-white/55 hover:text-white"
            aria-label="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 flex flex-col gap-4">
          <div className="px-3 py-2.5 border border-[#262626] bg-[#0a0a0a] flex flex-wrap items-center justify-between gap-2">
            <span className="font-mono text-[11px] uppercase tracking-wider text-white/80">
              {playable.length} track{playable.length === 1 ? "" : "s"} queued
            </span>
            <div className="flex flex-wrap gap-1.5">
              {Object.entries(sourceCounts).map(([label, count]) => (
                <span
                  key={label}
                  className="px-1.5 py-0.5 border border-[#333333] font-mono text-[9.5px] uppercase text-[#22e58b]"
                >
                  {label} · {count}
                </span>
              ))}
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <label
              htmlFor="pl-name"
              className="font-mono text-[10px] uppercase tracking-[0.12em] text-white/55"
            >
              Playlist Name
            </label>
            <input
              id="pl-name"
              type="text"
              autoFocus
              maxLength={80}
              placeholder="Late Night Drive, Hostel Party…"
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="lg-input h-10 px-3 text-[13px]"
            />
          </div>

          <div className="flex flex-col gap-1.5">
            <label
              htmlFor="pl-desc"
              className="font-mono text-[10px] uppercase tracking-[0.12em] text-white/55"
            >
              Description (Optional)
            </label>
            <input
              id="pl-desc"
              type="text"
              maxLength={240}
              placeholder="Short vibe note for others discovering this mix"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              className="lg-input h-9 px-3 text-[12.5px]"
            />
          </div>

          <div className="flex flex-col gap-1.5">
            <label
              htmlFor="pl-tags"
              className="font-mono text-[10px] uppercase tracking-[0.12em] text-white/55"
            >
              Tags (Comma-separated, optional)
            </label>
            <input
              id="pl-tags"
              type="text"
              placeholder="party, chill, bollywood, lofi"
              value={tagsText}
              onChange={(e) => setTagsText(e.target.value)}
              className="lg-input h-9 px-3 font-mono text-[11.5px]"
            />
          </div>

          <label className="flex items-center justify-between gap-3 px-3 py-2.5 border border-[#262626] bg-[#080808] cursor-pointer">
            <div className="min-w-0">
              <div className="text-[12.5px] font-semibold text-white flex items-center gap-1.5">
                <Globe className="w-3.5 h-3.5 text-[#22e58b]" />
                Share in Community
              </div>
              <div className="text-[11px] text-white/45">
                Let other Unison listeners discover and play this playlist.
              </div>
            </div>
            <input
              type="checkbox"
              checked={shareNow}
              onChange={(e) => setShareNow(e.target.checked)}
              className="w-4 h-4 accent-[#22e58b] shrink-0"
            />
          </label>

          {error && (
            <div className="px-3 py-2 border border-[#ff2d55] bg-[#ff2d55]/10 font-mono text-[11px] text-[#ff8aa0]">
              {error}
            </div>
          )}
        </div>

        <div className="px-5 py-3.5 border-t border-[#262626] flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="lg-btn h-9 px-4 text-[11.5px] font-mono uppercase tracking-wider"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={saving || playable.length === 0}
            className="lg-btn-accent h-9 px-5 text-[11.5px] font-mono font-bold uppercase tracking-wider flex items-center gap-1.5"
          >
            <BookmarkPlus className="w-3.5 h-3.5" />
            {saving ? "Saving…" : shareNow ? "Save & Share" : "Save Playlist"}
          </button>
        </div>
      </form>
    </div>
  );
};
