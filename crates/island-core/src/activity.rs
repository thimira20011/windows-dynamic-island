//! Priority queue and state reducer for compact Dynamic Island live activities.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Hardware capture source triggering a privacy indicator in the compact pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrivacySource {
    Microphone,
    Camera,
    Both,
}

/// Unique slot key for upserting/removing concurrent live activities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityKey {
    ScreenRecording,
    TimerAlert,
    AgentAttention,
    Download,
    TimerRunning,
    Meeting,
    Media,
    Privacy,
    Vpn,
    Shelf,
}

/// Discriminated live activity payload rendered inside the compact liquid pill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Activity {
    ScreenRecording {
        elapsed_secs: u64,
        format: String,
    },
    TimerAlert {
        label: String,
    },
    AgentAttention {
        agent_name: String,
        summary: String,
        waiting_approval: bool,
    },
    Download {
        file_name: String,
        size_label: String,
        speed_mbps: f32,
        progress: Option<f32>,
    },
    TimerRunning {
        remaining_secs: u64,
        total_secs: u64,
    },
    Meeting {
        title: String,
        starts_in_mins: i64,
        in_progress: bool,
        join_url: Option<String>,
    },
    Media {
        title: String,
        artist: String,
        is_playing: bool,
        accent_hex: Option<String>,
    },
    Privacy {
        source: PrivacySource,
        app_name: String,
    },
    Vpn {
        name: String,
        connected: bool,
    },
    Shelf {
        count: usize,
    },
    Idle,
}

impl Activity {
    /// Priority rank (higher number wins the compact pill slot).
    #[must_use]
    pub const fn priority(&self) -> u8 {
        match self {
            Self::ScreenRecording { .. } => 100,
            Self::TimerAlert { .. } => 95,
            Self::AgentAttention {
                waiting_approval: true,
                ..
            } => 90,
            Self::Download { .. } => 80,
            Self::Meeting {
                in_progress: true, ..
            } => 72,
            Self::Meeting { starts_in_mins, .. } if *starts_in_mins <= 5 => 72,
            Self::TimerRunning { .. } => 70,
            Self::AgentAttention {
                waiting_approval: false,
                ..
            } => 65,
            Self::Media {
                is_playing: true, ..
            } => 60,
            Self::Meeting { .. } => 58,
            Self::Privacy { .. } => 55,
            Self::Media {
                is_playing: false, ..
            } => 40,
            Self::Vpn { .. } => 30,
            Self::Shelf { .. } => 20,
            Self::Idle => 0,
        }
    }
}

/// Maintains all active desktop signals and resolves the top-priority pill activity.
#[derive(Debug, Default)]
pub struct ActivityQueue {
    entries: BTreeMap<ActivityKey, Activity>,
}

impl ActivityQueue {
    /// Creates an empty activity queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces the activity registered under `key`.
    pub fn upsert(&mut self, key: ActivityKey, activity: Activity) {
        self.entries.insert(key, activity);
    }

    /// Removes an activity slot when it finishes.
    pub fn remove(&mut self, key: ActivityKey) {
        self.entries.remove(&key);
    }

    /// Returns the highest-priority live activity, or [`Activity::Idle`] if none are active.
    #[must_use]
    pub fn primary(&self) -> Activity {
        self.entries
            .values()
            .max_by_key(|a| a.priority())
            .cloned()
            .unwrap_or(Activity::Idle)
    }

    /// Returns all active entries sorted from highest to lowest priority.
    #[must_use]
    pub fn ranked(&self) -> Vec<Activity> {
        let mut items: Vec<Activity> = self.entries.values().cloned().collect();
        items.sort_by_key(|item| std::cmp::Reverse(item.priority()));
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_queue_picks_recording_over_download_over_music() {
        let mut queue = ActivityQueue::new();
        assert_eq!(queue.primary(), Activity::Idle);

        queue.upsert(
            ActivityKey::Media,
            Activity::Media {
                title: "Midnight Drive".into(),
                artist: "Neon Harbor".into(),
                is_playing: true,
                accent_hex: None,
            },
        );
        assert!(matches!(queue.primary(), Activity::Media { .. }));

        queue.upsert(
            ActivityKey::Download,
            Activity::Download {
                file_name: "ubuntu.iso".into(),
                size_label: "2.4 GB".into(),
                speed_mbps: 14.0,
                progress: Some(0.42),
            },
        );
        assert!(matches!(queue.primary(), Activity::Download { .. }));

        queue.upsert(
            ActivityKey::ScreenRecording,
            Activity::ScreenRecording {
                elapsed_secs: 84,
                format: "MP4".into(),
            },
        );
        assert!(matches!(queue.primary(), Activity::ScreenRecording { .. }));

        queue.remove(ActivityKey::ScreenRecording);
        assert!(matches!(queue.primary(), Activity::Download { .. }));
    }

    #[test]
    fn activity_struct_variants_serialize_camel_case_fields() -> serde_json::Result<()> {
        let timer = serde_json::to_value(Activity::TimerRunning {
            remaining_secs: 1495,
            total_secs: 1500,
        })?;
        assert_eq!(timer["kind"], "timerRunning");
        assert_eq!(timer["remainingSecs"], 1495);
        assert_eq!(timer["totalSecs"], 1500);
        assert!(timer.get("remaining_secs").is_none());

        let rec = serde_json::to_value(Activity::ScreenRecording {
            elapsed_secs: 42,
            format: "MP4".into(),
        })?;
        assert_eq!(rec["kind"], "screenRecording");
        assert_eq!(rec["elapsedSecs"], 42);

        let dl = serde_json::to_value(Activity::Download {
            file_name: "iso.bin".into(),
            size_label: "1.2 GB".into(),
            speed_mbps: 12.5,
            progress: Some(0.5),
        })?;
        assert_eq!(dl["fileName"], "iso.bin");
        assert_eq!(dl["sizeLabel"], "1.2 GB");
        assert_eq!(dl["speedMbps"], 12.5);

        let agent = serde_json::to_value(Activity::AgentAttention {
            agent_name: "Claude Code".into(),
            summary: "Running tests".into(),
            waiting_approval: true,
        })?;
        assert_eq!(agent["agentName"], "Claude Code");
        assert_eq!(agent["waitingApproval"], true);

        let privacy = serde_json::to_value(Activity::Privacy {
            source: PrivacySource::Microphone,
            app_name: "Discord".into(),
        })?;
        assert_eq!(privacy["appName"], "Discord");

        let media = serde_json::to_value(Activity::Media {
            title: "Track".into(),
            artist: "Artist".into(),
            is_playing: true,
            accent_hex: Some("#e85d75".into()),
        })?;
        assert_eq!(media["isPlaying"], true);
        assert_eq!(media["accentHex"], "#e85d75");

        let meeting = serde_json::to_value(Activity::Meeting {
            title: "Standup".into(),
            starts_in_mins: 5,
            in_progress: false,
            join_url: Some("https://meet.google.com/abc-defg-hij".into()),
        })?;
        assert_eq!(meeting["kind"], "meeting");
        assert_eq!(meeting["startsInMins"], 5);
        assert_eq!(meeting["inProgress"], false);
        assert_eq!(meeting["joinUrl"], "https://meet.google.com/abc-defg-hij");

        Ok(())
    }
}
