//! Win32 薄封装：窗口/托盘/菜单/图标/时间的小工具，其余直接调用 windows-sys。
#![allow(unused_imports, dead_code)]

use std::ffi::c_void;

pub use windows_sys::Win32::Foundation::*;
pub use windows_sys::Win32::Graphics::Dwm::*;
pub use windows_sys::Win32::Graphics::Gdi::*;
pub use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
pub use windows_sys::Win32::System::SystemInformation::GetLocalTime;
pub use windows_sys::Win32::System::Threading::*;
pub use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
pub use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
pub use windows_sys::Win32::UI::Shell::*;
pub use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::util::wide;

// windows-sys 没有导出的常量，这里补上。
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_DPICHANGED_BEFORERESIZE: u32 = 0x02E2;
pub const MB_OK_FLAG: MESSAGEBOX_STYLE = 0;

pub fn hwnd_of(v: isize) -> HWND {
    v as HWND
}

pub fn hwnd_to_isize(h: HWND) -> isize {
    h as isize
}

pub fn instance() -> HINSTANCE {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        module as HINSTANCE
    }
}

pub fn screen_size() -> (i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        )
    }
}

pub fn hand_cursor() -> HCURSOR {
    unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) }
}

pub fn arrow_cursor() -> HCURSOR {
    unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) }
}

/// 从 exe 同目录 assets/app.ico 加载应用图标；失败返回系统图标。
pub fn load_app_icon(exe_dir: &std::path::Path, big: bool) -> HICON {
    let icon_path = exe_dir.join("assets").join("app.ico");
    if icon_path.exists() {
        let w = wide(&icon_path.to_string_lossy());
        let (cx, cy) = if big { (32, 32) } else { (16, 16) };
        let handle = unsafe {
            LoadImageW(
                std::ptr::null_mut(),
                w.as_ptr(),
                IMAGE_ICON,
                cx,
                cy,
                LR_LOADFROMFILE,
            )
        };
        if !handle.is_null() {
            return handle as HICON;
        }
    }
    unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }
}

pub fn set_window_icon(hwnd: HWND, big: HICON, small: HICON) {
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, big as isize);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, small as isize);
    }
}

/// 标题栏跟随 Material Indigo 主题（Win10 20H1+ / Win11），失败静默忽略。
pub fn apply_titlebar_theme(hwnd: HWND, dark: bool, caption: u32, text: u32, border: u32) {
    unsafe {
        let on: BOOL = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &on as *const _ as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR as u32, &caption as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR as u32, &text as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, &border as *const _ as *const c_void, 4);
    }
}

/// 读取系统「应用使用浅色主题」设置（HKCU\...\Personalize\AppsUseLightTheme）。
/// 读不到时默认深色，保持不刺眼。
pub fn system_uses_light_theme() -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
    };
    let subkey = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value = wide("AppsUseLightTheme");
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    if rc == ERROR_SUCCESS {
        data != 0
    } else {
        false
    }
}

/// 根据客户区尺寸反推带边框窗口尺寸。
pub fn window_size_for_client(style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE, cw: i32, ch: i32) -> (i32, i32) {
    let mut rect = RECT { left: 0, top: 0, right: cw, bottom: ch };
    unsafe {
        AdjustWindowRectEx(&mut rect, style, 0, ex_style);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    ((rect.right - rect.left).max(1), (rect.bottom - rect.top).max(1))
}

pub fn window_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    rect
}

pub fn cursor_pos() -> POINT {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
    }
    pt
}

/// 追加菜单项
pub fn menu_item(menu: HMENU, id: u32, text: &str, checked: bool, enabled: bool) {
    let w = wide(text);
    let mut flags = MF_STRING;
    if checked {
        flags |= MF_CHECKED;
    }
    if !enabled {
        flags |= MF_GRAYED;
    }
    unsafe {
        AppendMenuW(menu, flags, id as usize, w.as_ptr());
    }
}

pub fn menu_separator(menu: HMENU) {
    unsafe {
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    }
}

/// 在鼠标位置弹出菜单，返回被选中的命令 id（TPM_RETURNCMD）。
pub fn popup_menu(hwnd: HWND, items: &[(u32, &str, bool, bool)], anchor: POINT) -> u32 {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        for (id, text, checked, enabled) in items {
            menu_item(menu, *id, text, *checked, *enabled);
        }
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            anchor.x,
            anchor.y,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        cmd as u32
    }
}

pub fn dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

/// 本地时间相对 UTC 的偏移（秒）。
pub fn local_tz_offset_seconds() -> i64 {
    unsafe {
        let mut st = SYSTEMTIME {
            wYear: 0,
            wMonth: 0,
            wDayOfWeek: 0,
            wDay: 0,
            wHour: 0,
            wMinute: 0,
            wSecond: 0,
            wMilliseconds: 0,
        };
        GetLocalTime(&mut st);
        let local_epoch_ms = crate::util::epoch_ms_from_civil(
            st.wYear as i64,
            st.wMonth as i64,
            st.wDay as i64,
            st.wHour as i64,
            st.wMinute as i64,
            st.wSecond as i64,
        );
        let offset_ms = local_epoch_ms - crate::util::now_ms();
        // 返回「秒」级偏移：先四舍五入到秒，避免毫秒抖动造成时间跳变
        (offset_ms as f64 / 1000.0).round() as i64
    }
}

pub fn message_box_error(title: &str, text: &str) {
    unsafe {
        let t = wide(title);
        let x = wide(text);
        MessageBoxW(std::ptr::null_mut(), x.as_ptr(), t.as_ptr(), MB_OK_FLAG | MB_ICONERROR);
    }
}