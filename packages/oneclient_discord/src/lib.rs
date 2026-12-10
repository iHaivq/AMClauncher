use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use discord_rich_presence::activity::{
    Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps,
};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

use oneclient_common::constants::{
    DISCORD_RPC_ICON_URL, DISCORD_URL, GITHUB_REPO_URL, resolve_discord_client_id,
};

const RECONNECT_BACKOFF: Duration = Duration::from_secs(60);

const IDLE_POLL: Duration = Duration::from_secs(3600);

const APP_NAME: &str = "AMC Launcher";
const DEFAULT_PLAYING_DETAILS: &str = "AMC Launcher • Minecraft";
const DEFAULT_DISCORD_BUTTON: &str = "Discord Support";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcStrings {
    pub idle_details: String,
    pub playing_details: String,
    pub idle_state: String,
    pub website_button: String,
}

/// Shown until the app pushes its locale
impl Default for RpcStrings {
    fn default() -> Self {
        Self {
            idle_details: APP_NAME.into(),
            playing_details: DEFAULT_PLAYING_DETAILS.into(),
            idle_state: "In the launcher".into(),
            website_button: DEFAULT_DISCORD_BUTTON.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Presence {
    #[default]
    Idle,
    Playing {
        cluster: String,
        mc_version: String,
    },
}

enum Command {
    SetPresence(Presence),
    SetStrings(RpcStrings),
    SetEnabled(bool),
    Shutdown,
}

#[derive(Clone)]
pub struct DiscordRpc {
    tx: Sender<Command>,
}

impl DiscordRpc {
    pub fn spawn(enabled: bool) -> Self {
        let (tx, rx) = mpsc::channel();

        std::thread::Builder::new()
            .name("discord-rpc".to_owned())
            .spawn(move || Worker::new(enabled).run(&rx))
            .expect("failed to spawn the Discord RPC thread");

        Self { tx }
    }

    pub fn set_presence(&self, presence: Presence) {
        self.send(Command::SetPresence(presence));
    }

    pub fn set_strings(&self, strings: RpcStrings) {
        self.send(Command::SetStrings(strings));
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.send(Command::SetEnabled(enabled));
    }

    pub fn shutdown(&self) {
        self.send(Command::Shutdown);
    }

    fn send(&self, command: Command) {
        if self.tx.send(command).is_err() {
            tracing::debug!("Discord RPC worker is gone; dropping command");
        }
    }
}

struct Worker {
    client: Option<DiscordIpcClient>,
    enabled: bool,
    connected: bool,
    ever_connected: bool,
    presence: Presence,
    pub strings: RpcStrings,
    pub presence_since: i64,
    pub next_attempt: Instant,
}

impl Worker {
    fn new(enabled: bool) -> Self {
        Self {
            client: resolve_discord_client_id().map(|id| DiscordIpcClient::new(&id)),
            enabled,
            connected: false,
            ever_connected: false,
            presence: Presence::Idle,
            strings: RpcStrings::default(),
            presence_since: chrono::Utc::now().timestamp(),
            next_attempt: Instant::now(),
        }
    }

    fn run(mut self, rx: &mpsc::Receiver<Command>) {
        self.publish();

        loop {
            match rx.recv_timeout(self.poll_interval()) {
                Ok(Command::SetPresence(presence)) => self.set_presence(presence),
                Ok(Command::SetStrings(strings)) => self.set_strings(strings),
                Ok(Command::SetEnabled(enabled)) => self.set_enabled(enabled),
                Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => self.publish(),
            }
        }

        self.disconnect();
    }

    fn poll_interval(&self) -> Duration {
        if !self.enabled || self.connected {
            return IDLE_POLL;
        }

        self.next_attempt
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(100))
    }

    fn set_presence(&mut self, presence: Presence) {
        if self.presence == presence {
            return;
        }

        self.presence = presence;
        self.presence_since = chrono::Utc::now().timestamp();
        self.publish();
    }

    fn set_strings(&mut self, strings: RpcStrings) {
        if self.strings == strings {
            return;
        }

        self.strings = strings;
        self.publish();
    }

    fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }

        self.enabled = enabled;

        if enabled {
            self.next_attempt = Instant::now();
            self.publish();
        } else {
            self.disconnect();
        }
    }

    fn publish(&mut self) {
        if !self.enabled || !self.ensure_connected() {
            return;
        }

        let state_buf;
        let state = match &self.presence {
            Presence::Idle => {
                let idle = self.strings.idle_state.trim();
                if idle.is_empty() {
                    "In the launcher"
                } else {
                    idle
                }
            }
            Presence::Playing {
                cluster,
                mc_version,
            } => {
                state_buf = format!("{cluster} ({mc_version})");
                state_buf.as_str()
            }
        };
        let activity = build_activity(&self.presence, &self.strings, state, self.presence_since);

        let Some(client) = self.client.as_mut() else {
            return;
        };
        if let Err(err) = client.set_activity(activity) {
            tracing::warn!("Discord RPC set_activity failed: {err}");
            self.drop_connection();
        }
    }

    fn ensure_connected(&mut self) -> bool {
        if self.connected {
            return true;
        }
        let Some(client) = self.client.as_mut() else {
            return false;
        };

        if Instant::now() < self.next_attempt {
            return false;
        }
        self.next_attempt = Instant::now() + RECONNECT_BACKOFF;

        let result = if self.ever_connected {
            client.reconnect()
        } else {
            client.connect()
        };

        match result {
            Ok(()) => {
                tracing::info!("Discord RPC connected");
                self.connected = true;
                self.ever_connected = true;
                true
            }
            Err(err) => {
                tracing::debug!("Discord RPC connect failed (is Discord running?): {err}");
                false
            }
        }
    }

    fn drop_connection(&mut self) {
        self.connected = false;
        self.next_attempt = Instant::now() + RECONNECT_BACKOFF;
    }

    fn disconnect(&mut self) {
        if !self.connected {
            return;
        }

        if let Some(client) = self.client.as_mut() {
            let _ = client.clear_activity();
            let _ = client.close();
        }
        self.connected = false;
    }
}

fn branded_details<'a>(raw: &'a str, fallback: &'a str) -> &'a str {
    let trimmed = raw.trim();
    if trimmed.to_ascii_lowercase().contains("amc") {
        trimmed
    } else {
        fallback
    }
}

fn discord_button_label(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("website")
        || trimmed.chars().count() > 32
    {
        DEFAULT_DISCORD_BUTTON
    } else {
        trimmed
    }
}

fn build_activity<'a>(
    presence: &Presence,
    strings: &'a RpcStrings,
    state: &'a str,
    presence_since: i64,
) -> Activity<'a> {
    let details = match presence {
        Presence::Idle => branded_details(&strings.idle_details, APP_NAME),
        Presence::Playing { .. } => branded_details(&strings.playing_details, DEFAULT_PLAYING_DETAILS),
    };
    let button_label = discord_button_label(&strings.website_button);

    Activity::new()
        .name(APP_NAME)
        .activity_type(ActivityType::Playing)
        .status_display_type(StatusDisplayType::Details)
        .details(details)
        .details_url(GITHUB_REPO_URL)
        .state(state)
        .timestamps(Timestamps::new().start(presence_since))
        .assets(
            Assets::new()
                .large_image(DISCORD_RPC_ICON_URL)
                .large_text(APP_NAME)
                .large_url(GITHUB_REPO_URL)
                .small_image(DISCORD_RPC_ICON_URL)
                .small_text(APP_NAME),
        )
        .buttons(vec![
            Button::new(button_label, DISCORD_URL),
            Button::new("GitHub", GITHUB_REPO_URL),
        ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_activity_brands_amc_launcher_and_icon_url() {
        let strings = RpcStrings::default();
        let activity = build_activity(&Presence::Idle, &strings, &strings.idle_state, 1_700_000_000);
        let json = serde_json::to_value(activity).expect("activity serializes cleanly");

        assert_eq!(json["name"], "AMC Launcher");
        assert_eq!(json["type"], 0);
        assert_eq!(json["status_display_type"], 2);
        assert_eq!(json["details"], "AMC Launcher");
        assert_eq!(json["state"], "In the launcher");
        assert_eq!(json["assets"]["large_image"], DISCORD_RPC_ICON_URL);
        assert_eq!(json["assets"]["large_text"], "AMC Launcher");
        assert_eq!(json["assets"]["small_image"], DISCORD_RPC_ICON_URL);
        assert_eq!(json["assets"]["small_text"], "AMC Launcher");
        assert_eq!(json["buttons"][0]["label"], "Discord Support");
        assert_eq!(json["buttons"][0]["url"], DISCORD_URL);
        assert_eq!(json["buttons"][1]["label"], "GitHub");
        assert_eq!(json["buttons"][1]["url"], GITHUB_REPO_URL);
    }

    #[test]
    fn stale_upstream_strings_still_show_amc_launcher_branding() {
        let strings = RpcStrings {
            idle_details: "Idle".into(),
            playing_details: "Playing Minecraft".into(),
            idle_state: "In the launcher".into(),
            website_button: "Website".into(),
        };
        let idle = build_activity(&Presence::Idle, &strings, &strings.idle_state, 10);
        let idle_json = serde_json::to_value(idle).unwrap();
        assert_eq!(idle_json["details"], "AMC Launcher");
        assert_eq!(idle_json["buttons"][0]["label"], "Discord Support");

        let playing = build_activity(
            &Presence::Playing {
                cluster: "PvP".into(),
                mc_version: "1.21.11".into(),
            },
            &strings,
            "PvP (1.21.11)",
            20,
        );
        let playing_json = serde_json::to_value(playing).unwrap();
        assert_eq!(playing_json["name"], "AMC Launcher");
        assert_eq!(playing_json["details"], "AMC Launcher • Minecraft");
        assert_eq!(playing_json["state"], "PvP (1.21.11)");
    }
}
