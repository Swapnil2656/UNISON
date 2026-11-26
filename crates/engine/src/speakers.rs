//! The host's control over each speaker
//!
//! Each speaker's setup is kept by its name, so a speaker that drops out and
//! joins again keeps its volume, channel, delay and so on. A background task
//! keeps every connected speaker up to date, including ones that join later.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use syncspeaker_network::StreamServer;
use syncspeaker_protocol::{Message, SpeakerSettings};
use tokio::task::JoinHandle;

/// How quickly changes and newly joined speakers are brought up to date
const RECONCILE_INTERVAL: Duration = Duration::from_millis(100);

/// What the host has chosen for one speaker
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct SpeakerSetup {
    /// `muted` here is the speaker's own mute; soloing another speaker
    /// silences it too, without changing this
    pub settings: SpeakerSettings,
    pub solo: bool,
}

/// What a speaker should be told, given every connected speaker's setup:
/// while any connected speaker is soloed, the ones that are not are muted.
pub fn effective_settings(setup: &SpeakerSetup, any_solo: bool) -> SpeakerSettings {
    let mut settings = setup.settings;
    settings.muted = settings.muted || (any_solo && !setup.solo);
    settings
}

/// The host's per-speaker settings, kept in step with the speakers
pub struct SpeakerMixer {
    setups: Mutex<HashMap<String, SpeakerSetup>>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl SpeakerMixer {
    /// Start keeping the speakers of `server` up to date
    pub fn start(server: Arc<StreamServer>) -> Arc<Self> {
        let mixer = Arc::new(Self {
            setups: Mutex::new(HashMap::new()),
            task: Mutex::new(None),
        });

        let weak = Arc::downgrade(&mixer);
        let task = tokio::spawn(async move {
            // What each connection was last told
            let mut sent: HashMap<uuid::Uuid, SpeakerSettings> = HashMap::new();
            loop {
                let Some(mixer) = weak.upgrade() else { return };
                mixer.reconcile(&server, &mut sent);
                drop(mixer);
                tokio::time::sleep(RECONCILE_INTERVAL).await;
            }
        });
        *mixer.task.lock().unwrap() = Some(task);
        mixer
    }

    /// The setup for the speaker called `name` (defaults if never changed)
    pub fn setup(&self, name: &str) -> SpeakerSetup {
        self.setups.lock().unwrap().get(name).copied().unwrap_or_default()
    }

    /// Change the setup of the speaker called `name`
    pub fn update(&self, name: &str, change: impl FnOnce(&mut SpeakerSetup)) -> SpeakerSetup {
        let mut setups = self.setups.lock().unwrap();
        let setup = setups.entry(name.to_string()).or_default();
        change(setup);
        *setup
    }

    /// Put every speaker back to defaults
    pub fn reset(&self) {
        self.setups.lock().unwrap().clear();
    }

    fn reconcile(&self, server: &StreamServer, sent: &mut HashMap<uuid::Uuid, SpeakerSettings>) {
        let clients = server.clients();
        let setups = self.setups.lock().unwrap().clone();
        let setup_of = |name: &str| setups.get(name).copied().unwrap_or_default();
        let any_solo = clients.iter().any(|c| setup_of(&c.device_name).solo);

        for client in &clients {
            let wanted = effective_settings(&setup_of(&client.device_name), any_solo);
            // A speaker that just joined has defaults; only tell it if it
            // needs to change. After that, tell it whenever it changes.
            let current = sent.get(&client.device_id).copied().unwrap_or_default();
            if wanted != current && server.send_to(client.device_id, &Message::SpeakerSettings(wanted)) {
                sent.insert(client.device_id, wanted);
            }
        }

        let connected: HashSet<_> = clients.iter().map(|c| c.device_id).collect();
        sent.retain(|id, _| connected.contains(id));
    }
}

impl Drop for SpeakerMixer {
    fn drop(&mut self) {
        if let Some(task) = self.task.lock().unwrap().take() {
            task.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_mutes_the_others_but_not_the_soloed_one() {
        let soloed = SpeakerSetup { solo: true, ..Default::default() };
        let other = SpeakerSetup::default();
        assert!(!effective_settings(&soloed, true).muted);
        assert!(effective_settings(&other, true).muted);
        assert!(!effective_settings(&other, false).muted);

        // A speaker's own mute stays on regardless.
        let own_mute = SpeakerSetup {
            settings: SpeakerSettings { muted: true, ..Default::default() },
            solo: true,
        };
        assert!(effective_settings(&own_mute, true).muted);
    }
}
