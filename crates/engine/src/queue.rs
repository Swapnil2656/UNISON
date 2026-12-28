//! Collaborative multi-user session queue
//!
//! Owned by the host and broadcast to every connected speaker whenever it
//! changes. Any participant (host or client) can add tracks, remove tracks,
//! reorder, or jump/skip.

use std::path::PathBuf;

use syncspeaker_protocol::{QueueItem, QueueSnapshot};
use uuid::Uuid;

/// Entry stored on the host (includes the local file path to play)
#[derive(Debug, Clone)]
pub struct HostQueueEntry {
    pub item: QueueItem,
    pub path: PathBuf,
    /// True when the file lives in our temporary upload folder and should be
    /// cleaned up when removed or when the session ends.
    pub delete_on_drop: bool,
}

/// Host-side collaborative queue state
#[derive(Debug, Default)]
pub struct SessionQueue {
    entries: Vec<HostQueueEntry>,
    current_id: Option<String>,
}

impl SessionQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Public snapshot sent to all clients and the UI
    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            items: self.entries.iter().map(|e| e.item.clone()).collect(),
            current_id: self.current_id.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn current(&self) -> Option<&HostQueueEntry> {
        let id = self.current_id.as_ref()?;
        self.entries.iter().find(|e| &e.item.id == id)
    }

    pub fn add(
        &mut self,
        path: PathBuf,
        title: String,
        file_name: String,
        duration_ms: u64,
        added_by: String,
        added_by_id: Uuid,
        source: impl Into<String>,
        delete_on_drop: bool,
    ) -> QueueItem {
        let item = QueueItem {
            id: Uuid::new_v4().to_string(),
            title,
            file_name,
            duration_ms,
            added_by,
            added_by_id,
            source: source.into(),
        };
        let is_first = self.current_id.is_none();
        self.entries.push(HostQueueEntry {
            item: item.clone(),
            path,
            delete_on_drop,
        });
        if is_first {
            self.current_id = Some(item.id.clone());
        }
        item
    }

    /// Remove an entry by ID. Returns the removed entry and whether it was the active track.
    pub fn remove(&mut self, id: &str) -> (Option<HostQueueEntry>, bool) {
        let Some(pos) = self.entries.iter().position(|e| e.item.id == id) else {
            return (None, false);
        };
        let was_current = self.current_id.as_deref() == Some(id);
        let removed = self.entries.remove(pos);
        if was_current {
            self.current_id = self
                .entries
                .get(pos)
                .or_else(|| self.entries.last())
                .map(|e| e.item.id.clone());
        }
        if removed.delete_on_drop {
            let _ = std::fs::remove_file(&removed.path);
        }
        (Some(removed), was_current)
    }

    /// Reorder an entry from `from_index` to `to_index`
    pub fn move_item(&mut self, from_index: usize, to_index: usize) -> bool {
        if from_index >= self.entries.len() || to_index >= self.entries.len() || from_index == to_index {
            return false;
        }
        let entry = self.entries.remove(from_index);
        self.entries.insert(to_index, entry);
        true
    }

    /// Advance to the next entry. Returns the newly active entry, if any.
    pub fn next(&mut self) -> Option<&HostQueueEntry> {
        if self.entries.is_empty() {
            self.current_id = None;
            return None;
        }
        let next_idx = match self.current_id.as_deref() {
            Some(id) => match self.entries.iter().position(|e| e.item.id == id) {
                Some(i) if i + 1 < self.entries.len() => i + 1,
                Some(_) => return None, // reached end of queue
                None => 0,
            },
            None => 0,
        };
        self.current_id = Some(self.entries[next_idx].item.id.clone());
        self.entries.get(next_idx)
    }

    /// Step back to the previous entry.
    pub fn prev(&mut self) -> Option<&HostQueueEntry> {
        if self.entries.is_empty() {
            self.current_id = None;
            return None;
        }
        let prev_idx = match self.current_id.as_deref() {
            Some(id) => self
                .entries
                .iter()
                .position(|e| e.item.id == id)
                .map(|i| i.saturating_sub(1))
                .unwrap_or(0),
            None => 0,
        };
        self.current_id = Some(self.entries[prev_idx].item.id.clone());
        self.entries.get(prev_idx)
    }

    /// Jump directly to a track by ID.
    pub fn jump(&mut self, id: &str) -> Option<&HostQueueEntry> {
        let idx = self.entries.iter().position(|e| e.item.id == id)?;
        self.current_id = Some(self.entries[idx].item.id.clone());
        self.entries.get(idx)
    }

    /// Clear every track and clean up temporary uploads.
    pub fn clear(&mut self) {
        for entry in self.entries.drain(..) {
            if entry.delete_on_drop {
                let _ = std::fs::remove_file(&entry.path);
            }
        }
        self.current_id = None;
    }
}

impl Drop for SessionQueue {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Strip directory components and unsafe characters from an uploaded filename
pub fn sanitize_upload_filename(name: &str) -> String {
    let base = std::path::Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("track.audio");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "track.audio".into()
    } else {
        trimmed.chars().take(120).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collaborative_queue_lifecycle() {
        let mut q = SessionQueue::new();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();

        let a = q.add("/a.mp3".into(), "A".into(), "a.mp3".into(), 1000, "Alice".into(), alice, "host", false);
        let b = q.add("/b.flac".into(), "B".into(), "b.flac".into(), 2000, "Bob".into(), bob, "upload", false);
        let c = q.add("/c.wav".into(), "C".into(), "c.wav".into(), 3000, "Alice".into(), alice, "host", false);

        assert_eq!(q.current().unwrap().item.id, a.id);
        assert!(q.move_item(2, 1));
        assert_eq!(q.snapshot().items[1].id, c.id);

        assert_eq!(q.next().unwrap().item.id, c.id);
        assert_eq!(q.next().unwrap().item.id, b.id);
        assert!(q.next().is_none());
        assert_eq!(q.prev().unwrap().item.id, c.id);

        let (removed, was_current) = q.remove(&c.id);
        assert!(removed.is_some());
        assert!(was_current);
        assert_eq!(q.current().unwrap().item.id, b.id);

        assert_eq!(sanitize_upload_filename("../../etc/passwd.mp3"), "passwd.mp3");
    }
}
