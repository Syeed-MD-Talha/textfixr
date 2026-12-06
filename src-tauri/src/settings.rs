use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Wry};
use tauri_plugin_store::StoreExt;

pub const STORE_FILE: &str = "settings.json";
const STORE_KEY: &str = "settings";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Manual,
    Auto,
}

/// Which checkers run: instant offline rules (Harper), the LLM, or both.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EngineMode {
    Quick,
    Llm,
    #[default]
    Both,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sensitivity {
    #[default]
    MajorOnly,
    All,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ProfileKind {
    #[default]
    Cloud,
    Local,
    /// The built-in offline model (no server, no key).
    Embedded,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ModelProfile {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub kind: ProfileKind,
    #[serde(default = "d_true")]
    pub json_mode: bool,
    #[serde(default = "d_temp")]
    pub temperature: f32,
    #[serde(default = "d_timeout")]
    pub timeout_secs: u64,
    #[serde(default)]
    pub extra_headers: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub mode: Mode,
    pub engine_mode: EngineMode,
    pub paused: bool,
    pub hotkey: String,
    pub show_fix_button: bool,
    pub fix_button_timeout_ms: u64,
    pub alternatives_count: u8,
    pub sensitivity: Sensitivity,
    pub max_chars: usize,
    pub active_profile_id: Option<String>,
    pub profiles: Vec<ModelProfile>,
    pub auto_idle_delay_ms: u64,
    pub auto_min_words: u8,
    pub auto_show_looks_good: bool,
    pub copy_timeout_ms: u64,
    pub paste_delay_ms: u64,
    pub excluded_apps: Vec<String>,
    pub autostart: bool,
    pub privacy_notice_accepted: bool,
}

fn d_true() -> bool {
    true
}
fn d_temp() -> f32 {
    0.2
}
fn d_timeout() -> u64 {
    20
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            mode: Mode::Manual,
            engine_mode: EngineMode::Both,
            paused: false,
            hotkey: "Ctrl+Shift+G".into(),
            show_fix_button: true,
            fix_button_timeout_ms: 4000,
            alternatives_count: 3,
            sensitivity: Sensitivity::MajorOnly,
            max_chars: 2000,
            active_profile_id: None,
            profiles: vec![],
            auto_idle_delay_ms: 1500,
            auto_min_words: 3,
            auto_show_looks_good: true,
            copy_timeout_ms: 400,
            paste_delay_ms: 150,
            excluded_apps: [
                "keepass.exe",
                "keepassxc.exe",
                "1password.exe",
                "bitwarden.exe",
                "lastpass.exe",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            autostart: false,
            privacy_notice_accepted: false,
        }
    }
}

impl Settings {
    /// Clamp values to their documented ranges.
    pub fn sanitize(&mut self) {
        self.alternatives_count = self.alternatives_count.min(5);
        self.auto_idle_delay_ms = self.auto_idle_delay_ms.clamp(500, 5000);
        self.auto_min_words = self.auto_min_words.clamp(1, 50);
        self.max_chars = self.max_chars.clamp(10, 20000);
        self.copy_timeout_ms = self.copy_timeout_ms.clamp(100, 3000);
        self.paste_delay_ms = self.paste_delay_ms.clamp(50, 2000);
        self.fix_button_timeout_ms = self.fix_button_timeout_ms.clamp(1000, 20000);
        self.excluded_apps = self
            .excluded_apps
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        self.excluded_apps.dedup();
        if let Some(id) = &self.active_profile_id {
            if !self.profiles.iter().any(|p| &p.id == id) {
                self.active_profile_id = None;
            }
        }
        if self.active_profile_id.is_none() {
            self.active_profile_id = self.profiles.first().map(|p| p.id.clone());
        }
    }

    pub fn active_profile(&self) -> Option<&ModelProfile> {
        let id = self.active_profile_id.as_ref()?;
        self.profiles.iter().find(|p| &p.id == id)
    }

    pub fn is_excluded(&self, exe: &str) -> bool {
        let exe = exe.to_lowercase();
        self.excluded_apps.contains(&exe)
    }
}

pub fn load(app: &AppHandle<Wry>) -> Settings {
    let Ok(store) = app.store(STORE_FILE) else {
        return Settings::default();
    };
    let mut s: Settings = store
        .get(STORE_KEY)
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    s.sanitize();
    s
}

pub fn save(app: &AppHandle<Wry>, s: &Settings) -> Result<(), String> {
    let store = app.store(STORE_FILE).map_err(|e| e.to_string())?;
    store.set(
        STORE_KEY,
        serde_json::to_value(s).map_err(|e| e.to_string())?,
    );
    store.save().map_err(|e| e.to_string())
}
