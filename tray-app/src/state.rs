//! 后台服务状态、共享数据、UI 线程消息。
#![allow(dead_code)]

use serde::Deserialize;
use std::sync::{Mutex, OnceLock};

pub const WM_APP_STATE: u32 = 0x8000 + 1;
pub const WM_APP_TRAY: u32 = 0x8000 + 2;
pub const WM_APP_NOTIFY: u32 = 0x8000 + 3;
pub const WM_APP_BACKEND_DOWN: u32 = 0x8000 + 4;
pub const WM_APP_SHOW: u32 = 0x8000 + 5;
pub const WM_APP_RELAYOUT: u32 = 0x8000 + 6;

pub const TRAY_ID_MOUSE: u32 = 1;
pub const TRAY_ID_KEYBOARD: u32 = 2;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Device {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub percent: Option<i32>,
    #[serde(default)]
    pub charging: Option<bool>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub raw: String,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: i64,
}

impl Device {
    pub fn display_name(&self) -> String {
        if !self.name.is_empty() {
            self.name.clone()
        } else {
            match self.key.as_str() {
                "mouse" => "鼠标".to_string(),
                "keyboard" => "键盘".to_string(),
                other => other.to_string(),
            }
        }
    }

    pub fn slot_label(&self) -> &'static str {
        match self.key.as_str() {
            "mouse" => "鼠标",
            "keyboard" => "键盘",
            _ => "设备",
        }
    }

    pub fn level(&self) -> Option<i32> {
        self.percent.filter(|p| (0..=100).contains(p))
    }

    pub fn status_text(&self) -> (&'static str, &'static str) {
        if self.percent.is_none() {
            return ("未连接", "error");
        }
        if self.charging == Some(true) {
            return ("充电中", "charging");
        }
        if self.stale {
            return ("休眠 · 上次读数", "stale");
        }
        if !self.error.is_empty() {
            return ("已连接 · 读数异常", "stale");
        }
        ("在线", "online")
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct StateData {
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    pub interval: u32,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: i64,
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub exists: bool,
    #[serde(default)]
    pub approved_enabled: bool,
    #[serde(default)]
    pub lnk_path: String,
    #[serde(default)]
    pub matches: bool,
    #[serde(default)]
    pub expected_target: String,
    #[serde(default)]
    pub exe_exists: bool,
    #[serde(default)]
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct Shared {
    pub devices: Vec<Device>,
    pub interval: u32,
    pub updated_at: i64,
    pub version: String,
    pub backend_ready: bool,
    pub backend_error: String,
    pub autostart: Option<AutostartState>,
    pub last_error: String,
    /// 窗口可见时用的快速刷新间隔（秒）
    pub active_interval: u32,
    /// 后台进程代数：用于丢弃过期线程的消息
    pub backend_generation: u64,
}

impl Shared {
    pub fn device_index(&self, key: &str) -> Option<usize> {
        self.devices.iter().position(|d| d.key == key)
    }

    pub fn connected_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|d| d.percent.is_some() && d.error.is_empty())
            .count()
    }

    pub fn status_line(&self) -> String {
        if !self.backend_error.is_empty() && !self.backend_ready {
            return self.backend_error.clone();
        }
        if !self.backend_ready {
            return "正在连接后台服务…".to_string();
        }
        if self.devices.is_empty() {
            return "等待首次读数…".to_string();
        }
        let errors = self.devices.iter().filter(|d| !d.error.is_empty()).count();
        let stale = self.devices.iter().filter(|d| d.stale).count();
        if errors > 0 {
            format!("{} 台设备未响应 · 上次更新 {}", errors, crate::util::fmt_hm(self.updated_at))
        } else if stale > 0 {
            format!("{} 台显示上次读数 · 更新 {}", stale, crate::util::fmt_hm(self.updated_at))
        } else {
            format!("全部在线 · 实时更新 {}", crate::util::fmt_clock(self.updated_at))
        }
    }
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();

pub fn shared() -> &'static Mutex<Shared> {
    SHARED.get_or_init(|| Mutex::new(Shared::default()))
}

pub fn snapshot() -> Shared {
    shared().lock().unwrap().clone()
}

/// 单实例窗口句柄（SetWindowLongPtrW 存的是 isize）
pub fn main_hwnd() -> HWND {
    MAIN_HWND.load(std::sync::atomic::Ordering::SeqCst) as HWND
}

pub fn set_main_hwnd(h: HWND) {
    MAIN_HWND.store(h as isize, std::sync::atomic::Ordering::SeqCst);
}

use windows_sys::Win32::Foundation::HWND;
static MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);