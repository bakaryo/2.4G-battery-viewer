//! 设置持久化：%APPDATA%\WirelessBattery\settings.json
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WindowPos {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "d_version")]
    pub version: u32,
    #[serde(default = "d_priority")]
    pub priority: String,
    #[serde(default = "d_true")]
    pub notifications: bool,
    #[serde(default)]
    pub window: Option<WindowPos>,
    /// 已提醒过的低电量阈值：设备 key -> [20,10]
    #[serde(default)]
    pub notified: HashMap<String, Vec<u32>>,
}

fn d_version() -> u32 {
    2
}
fn d_priority() -> String {
    "normal".to_string()
}
fn d_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            version: 3,
            priority: "normal".to_string(),
            notifications: true,
            window: None,
            notified: HashMap::new(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    appdata.join("WirelessBattery")
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn load() -> Settings {
    let path = settings_path();
    match std::fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<Settings>(raw.trim_start_matches('\u{feff}')) {
            Ok(mut s) => {
                s.version = 3;
                s.priority = crate::priority::normalize(&s.priority).to_string();
                s
            }
            Err(_) => Settings::default(),
        },
        Err(_) => Settings::default(),
    }
}

pub fn save(settings: &Settings) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

static SETTINGS: OnceLock<Mutex<Settings>> = OnceLock::new();

pub fn store() -> &'static Mutex<Settings> {
    SETTINGS.get_or_init(|| Mutex::new(load()))
}

pub fn current() -> Settings {
    store().lock().unwrap().clone()
}

pub fn update(f: impl FnOnce(&mut Settings)) {
    let mut guard = store().lock().unwrap();
    f(&mut guard);
    save(&guard);
}