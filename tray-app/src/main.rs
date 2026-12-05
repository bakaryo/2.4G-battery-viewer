//! Wireless Battery · 无线外设电量（Rust 原生外壳 + Python HID 后端）
//!
//! 结构：Rust 负责窗口（任务栏图标）、系统托盘、实时刷新调度、低电量通知、
//! 进程优先级；Python（my_devices.py --service）负责 HID 协议读取，通过
//! stdin/stdout 的 JSON-lines 协议通信。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::missing_safety_doc)]

mod backend;
mod gdiplus;
mod priority;
mod settings;
mod state;
mod theme;
mod tray;
mod util;
mod win32;
mod window;

use std::time::Duration;
use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::Graphics::Gdi::UpdateWindow;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// 通知/任务栏的应用身份（与安装时 Start Menu 快捷方式里的 AUMID 保持一致）。
pub const AUMID: &str = "WirelessBattery.Desktop";

fn main() {
    let code = run();
    std::process::exit(code);
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--test-notify") {
        window::set_test_notify();
    }
    // 单实例
    let mutex_name = util::wide("Local\\WirelessBatterySingleton");
    let _mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
    if unsafe { GetLastError() } == 183u32 {
        focus_existing_instance();
        return 0;
    }

    // 高 DPI：按显示器 DPI 缩放自绘界面
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // 应用身份：Windows 通知、任务栏分组都按这个 AUMID 显示成「Wireless Battery」而不是 exe 文件名。
    unsafe {
        let aumid = util::wide(AUMID);
        let _ = SetCurrentProcessExplicitAppUserModelID(aumid.as_ptr());
    }

    if !gdiplus::startup() {
        win32::message_box_error("Wireless Battery", "GDI+ 初始化失败，无法绘制界面。");
        return 1;
    }

    // 设置与优先级
    let config = settings::current();
    priority::apply(&config.priority);
    let (icon_big, icon_small) = load_icons();

    if !window::register_class(icon_big, icon_small) {
        win32::message_box_error("Wireless Battery", "窗口类注册失败。");
        return 1;
    }
    let hwnd = window::create_window(icon_big, icon_small);
    if hwnd.is_null() {
        win32::message_box_error("Wireless Battery", "主窗口创建失败。");
        return 1;
    }

    // 恢复上次窗口位置
    if let Some(pos) = settings::current().window {
        let scale = window::scale_for(hwnd);
        let count = window::device_count(&state::snapshot());
        let (ww, wh) = window::desired_window_size(count, scale);
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                pos.x,
                pos.y,
                ww,
                wh,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);
    }

    tray::init(hwnd);
    backend::start(hwnd);
    window::apply_poll_interval(hwnd);
    let _ = hwnd;

    let code = window::run_message_loop();
    // 兜底清理（正常路径已在 WM_DESTROY 里做过）
    backend::force_kill();
    code
}

/// 第二个实例：把已有窗口叫到前台后退出。
fn focus_existing_instance() {
    let class = util::wide(window::CLASS_NAME);
    for _ in 0..25 {
        let hwnd: HWND = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, window::WM_APP_SHOW, 0, 0);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// 应用图标：优先 assets/app.ico，找不到就现场画一个电池图标。
fn load_icons() -> (HICON, HICON) {
    let exe_dir = backend::exe_dir();
    let candidates = [
        exe_dir.join("assets").join("app.ico"),
        exe_dir.join("tray-app").join("assets").join("app.ico"),
        exe_dir.join("..").join("tray-app").join("assets").join("app.ico"),
    ];
    for path in candidates {
        if path.is_file() {
            if let Ok(w) = std::fs::canonicalize(&path) {
                if apply_icon_path(&w) {
                    return (win32::load_app_icon(&exe_dir, true), win32::load_app_icon(&exe_dir, false));
                }
            }
        }
    }
    eprintln!("Wireless Battery：未找到 assets/app.ico，使用内置图标");
    draw_builtin_icons()
}

/// 让窗口图标加载走 assets 目录（这里只验证文件可读）。
fn apply_icon_path(path: &std::path::Path) -> bool {
    std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
}

fn draw_builtin_icons() -> (HICON, HICON) {
    let pal = theme::palette();
    let brand = pal.brand;
    let on_brand = pal.on_brand;
    let draw = |size: f32| {
        gdiplus::make_hicon(size as u32, move |g, s| {
            g.fill_round_rect(0.0, s * 0.28, s * 0.78, s * 0.44, s * 0.08, brand);
            g.fill_round_rect(s * 0.8, s * 0.4, s * 0.1, s * 0.2, s * 0.04, brand);
            g.fill_round_rect(s * 0.08, s * 0.38, s * 0.34, s * 0.24, s * 0.05, on_brand);
        })
    };
    let big = draw(32.0);
    let small = draw(16.0);
    (big, small)
}