//! 系统托盘：单个数字图标（显示最低电量）、tooltip、右键菜单、气泡通知。
#![allow(dead_code)]

use crate::gdiplus;
use crate::state::{Device, Shared, WM_APP_TRAY};
use crate::theme::{self, Palette};
use crate::util::{fmt_hm, put_wide};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

pub const TRAY_ID_MAIN: u32 = 1;

pub struct TrayState {
    pub all_icons: Vec<HICON>,
    pub current: Option<HICON>,
    pub label: String,
    pub tooltip: String,
    pub added: bool,
    pub last_error: String,
}

impl Default for TrayState {
    fn default() -> TrayState {
        TrayState {
            all_icons: Vec::new(),
            current: None,
            label: String::new(),
            tooltip: String::new(),
            added: false,
            last_error: String::new(),
        }
    }
}

/// 图标句柄只在主线程使用；为了让静态变量可存放，显式标记 Send。
unsafe impl Send for TrayState {}

static TRAY: OnceLock<Mutex<TrayState>> = OnceLock::new();

fn pal() -> &'static Palette {
    theme::palette()
}

fn store() -> &'static Mutex<TrayState> {
    TRAY.get_or_init(|| Mutex::new(TrayState::default()))
}

fn base_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = TRAY_ID_MAIN;
    d
}

/// 画一个 32x32 的数字图标：等级底色 + 深色数字。
fn make_icon(percent: Option<i32>) -> HICON {
    let color = theme::level_color(percent);
    let on_color = pal().on_brand;
    let label = match percent {
        Some(p) if p >= 100 => "100".to_string(),
        Some(p) => format!("{:02}", p.clamp(0, 99)),
        None => "--".to_string(),
    };
    gdiplus::make_hicon(32, move |g, size| {
        g.fill_round_rect(1.0, 1.0, size - 2.0, size - 2.0, 8.0, color);
        let font = if label.len() >= 3 { size * 0.34 } else { size * 0.46 };
        g.text_center(&label, 0.0, 0.0, size, size, font, true, on_color);
    })
}

fn icon_label(percent: Option<i32>) -> String {
    match percent {
        Some(p) if p >= 100 => "100".to_string(),
        Some(p) => format!("{:02}", p.clamp(0, 99)),
        None => "--".to_string(),
    }
}

fn percent_of(device: &Device) -> Option<i32> {
    device.level()
}

/// 单个图标显示「所有设备里最低的电量」，最需要关注的那个。
fn lowest_percent(shared: &Shared) -> Option<i32> {
    shared
        .devices
        .iter()
        .filter_map(percent_of)
        .min()
}

fn build_tooltip(shared: &Shared) -> String {
    if shared.devices.is_empty() {
        return "Wireless Battery：读取中…".to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    for device in &shared.devices {
        let slot = device.slot_label();
        let name = device.display_name();
        let who = if name.is_empty() || name == slot {
            slot.to_string()
        } else {
            format!("{} {}", slot, name)
        };
        match device.level() {
            Some(pct) => {
                let mut item = format!("{} {}%", who, pct);
                if device.charging == Some(true) {
                    item.push_str("(充电中)");
                } else if device.stale {
                    item.push('*');
                }
                parts.push(item);
            }
            None => parts.push(format!("{} --", who)),
        }
    }
    if parts.is_empty() {
        return "Wireless Battery".to_string();
    }
    let time = fmt_hm(shared.updated_at);
    format!("{} · {}", parts.join(" · "), time)
}

pub fn init(hwnd: HWND) {
    let icon = make_icon(None);
    let mut d = base_nid(hwnd);
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    d.uCallbackMessage = WM_APP_TRAY;
    d.hIcon = icon;
    put_wide(&mut d.szTip, "Wireless Battery");
    let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &d) != 0 };
    {
        let mut guard = store().lock().unwrap();
        guard.all_icons.push(icon);
        guard.current = Some(icon);
        guard.added = ok;
        guard.label = "--".to_string();
        guard.tooltip = "Wireless Battery".to_string();
        if !ok {
            guard.last_error = "Shell_NotifyIconW(NIM_ADD) 失败".to_string();
        }
    }
    crate::util::debug_log(&format!("tray init: added={}", ok));
}

pub fn healthy() -> bool {
    store().lock().unwrap().added
}

pub fn last_error() -> String {
    store().lock().unwrap().last_error.clone()
}

/// 根据最新状态刷新图标与 tooltip；只在内容变化时 NIM_MODIFY。
pub fn update(hwnd: HWND, shared: &Shared) {
    let percent = lowest_percent(shared);
    let label = icon_label(percent);
    let tooltip = build_tooltip(shared);
    {
        let guard = store().lock().unwrap();
        if guard.label == label && guard.tooltip == tooltip {
            return;
        }
    }
    let icon = make_icon(percent);
    let mut d = base_nid(hwnd);
    d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    d.uCallbackMessage = WM_APP_TRAY;
    d.hIcon = icon;
    put_wide(&mut d.szTip, &tooltip);
    let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) != 0 };
    {
        let mut guard = store().lock().unwrap();
        if let Some(old) = guard.current.take() {
            guard.all_icons.push(old);
        }
        guard.current = Some(icon);
        guard.all_icons.push(icon);
        guard.label = label;
        guard.tooltip = tooltip;
        if !ok {
            guard.last_error = "Shell_NotifyIconW(NIM_MODIFY) 失败".to_string();
        }
    }
}

/// 低电量气泡通知（Windows 10/11 显示为通知横幅并进入通知中心）。
pub fn balloon(hwnd: HWND, _key: &str, title: &str, body: &str) {
    let mut d = base_nid(hwnd);
    d.uFlags = NIF_INFO;
    put_wide(&mut d.szInfoTitle, title);
    put_wide(&mut d.szInfo, body);
    // 用托盘的数字图标作为通知头像，比蓝色 i 更直观
    let current = store().lock().unwrap().current;
    match current {
        Some(icon) if !icon.is_null() => {
            d.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
            d.hBalloonIcon = icon;
        }
        _ => {
            d.dwInfoFlags = NIIF_INFO;
        }
    }
    d.Anonymous.uTimeout = 8000;
    let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) != 0 };
    crate::util::debug_log(&format!("balloon ok={} title={} body={}", ok, title, body));
    if !ok {
        let mut guard = store().lock().unwrap();
        guard.last_error = "气泡通知发送失败".to_string();
    }
}

pub fn destroy(hwnd: HWND) {
    let mut guard = store().lock().unwrap();
    if guard.added {
        let mut d = base_nid(hwnd);
        d.uFlags = 0;
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &d);
        }
        guard.added = false;
    }
    for icon in guard.all_icons.drain(..) {
        if !icon.is_null() {
            unsafe {
                DestroyIcon(icon);
            }
        }
    }
    guard.current = None;
}

/// 托盘右键菜单：返回命令 id。
pub fn show_menu(hwnd: HWND, shared: &Shared) -> u32 {
    let auto_enabled = shared
        .autostart
        .as_ref()
        .map(|a| a.enabled)
        .unwrap_or(false);
    let notifications = crate::settings::current().notifications;
    let items: Vec<(u32, &str, bool, bool)> = vec![
        (1, "显示主窗口", false, true),
        (2, "立即刷新", false, true),
        (0, "", false, false),
        (3, "低电量提醒", notifications, true),
        (4, "开机自启", auto_enabled, true),
        (0, "", false, false),
        (5, "退出", false, true),
    ];
    unsafe {
        let menu = windows_sys::Win32::UI::WindowsAndMessaging::CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        for (id, text, checked, enabled) in items {
            if id == 0 {
                crate::win32::menu_separator(menu);
            } else {
                crate::win32::menu_item(menu, id, text, checked, enabled);
            }
        }
        let pt = crate::win32::cursor_pos();
        windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
        let cmd = windows_sys::Win32::UI::WindowsAndMessaging::TrackPopupMenuEx(
            menu,
            windows_sys::Win32::UI::WindowsAndMessaging::TPM_RETURNCMD
                | windows_sys::Win32::UI::WindowsAndMessaging::TPM_RIGHTBUTTON
                | windows_sys::Win32::UI::WindowsAndMessaging::TPM_NONOTIFY,
            pt.x,
            pt.y,
            hwnd,
            std::ptr::null(),
        );
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
            hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_NULL,
            0,
            0,
        );
        windows_sys::Win32::UI::WindowsAndMessaging::DestroyMenu(menu);
        cmd as u32
    }
}