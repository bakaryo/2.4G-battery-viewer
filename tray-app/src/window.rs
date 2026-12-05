//! 主窗口：Material 风格浅色面板（大标题 + 靛蓝主卡 + 白色数字卡 + 列表卡 + 悬浮胶囊导航）。
#![allow(dead_code)]

use crate::backend;
use crate::gdiplus::Graphics;
use crate::priority;
use crate::settings;
use crate::state::{self, Device, Shared};
use crate::theme::{self, Palette};
use crate::tray;
use crate::win32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS_NAME: &str = "WirelessBatteryMainWindow";
pub const WINDOW_TITLE: &str = "Wireless Battery";

const BASE_WIDTH: f32 = 440.0;
const PAD: f32 = 18.0;
const HEADER_H: f32 = 46.0;
const HERO_H: f32 = 92.0;
const STAT_H: f32 = 96.0;
const STAT_GAP: f32 = 14.0;
const CARD_GAP: f32 = 14.0;
const LIST_ROW_H: f32 = 40.0;
const LIST_PAD: f32 = 6.0;
const NAV_H: f32 = 48.0;
const NAV_GAP: f32 = 14.0;

pub const WM_APP_STATE: u32 = state::WM_APP_STATE;
pub const WM_APP_TRAY: u32 = state::WM_APP_TRAY;
pub const WM_APP_NOTIFY: u32 = state::WM_APP_NOTIFY;
pub const WM_APP_BACKEND_DOWN: u32 = state::WM_APP_BACKEND_DOWN;
pub const WM_APP_SHOW: u32 = state::WM_APP_SHOW;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Priority,
    Notify,
    Autostart,
    Refresh,
    Hide,
    Quit,
}

impl Hit {
    fn code(self) -> u32 {
        match self {
            Hit::Priority => 1,
            Hit::Notify => 2,
            Hit::Autostart => 3,
            Hit::Refresh => 4,
            Hit::Hide => 5,
            Hit::Quit => 6,
        }
    }
    fn from_code(code: u32) -> Option<Hit> {
        match code {
            1 => Some(Hit::Priority),
            2 => Some(Hit::Notify),
            3 => Some(Hit::Autostart),
            4 => Some(Hit::Refresh),
            5 => Some(Hit::Hide),
            6 => Some(Hit::Quit),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

static HITS: OnceLock<Mutex<Vec<(Rect, Hit)>>> = OnceLock::new();
static HOVER: AtomicU32 = AtomicU32::new(0);
static QUITTING: AtomicBool = AtomicBool::new(false);
static REFRESH_FLASH_UNTIL: AtomicI64 = AtomicI64::new(0);
static PENDING_AUTOSTART: AtomicI32 = AtomicI32::new(-1);
static TEST_NOTIFY: AtomicBool = AtomicBool::new(false);

/// 命令行 --test-notify：启动后弹一条测试通知（验收用）。
pub fn set_test_notify() {
    TEST_NOTIFY.store(true, Ordering::SeqCst);
}

fn hits_store() -> &'static Mutex<Vec<(Rect, Hit)>> {
    HITS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn is_quitting() -> bool {
    QUITTING.load(Ordering::SeqCst)
}

pub fn pal() -> &'static Palette {
    theme::palette()
}

pub fn scale_for(hwnd: HWND) -> f32 {
    win32::dpi_scale(hwnd)
}

pub fn device_count(shared: &Shared) -> usize {
    shared.devices.len().max(2)
}

pub fn desired_client_size(count: usize, scale: f32) -> (i32, i32) {
    let rows = count.max(2) as f32;
    let device_list_h = rows * LIST_ROW_H + LIST_PAD * 2.0;
    let settings_h = 3.0 * LIST_ROW_H + LIST_PAD * 2.0;
    let height = PAD
        + HEADER_H
        + HERO_H
        + CARD_GAP
        + STAT_H
        + CARD_GAP
        + device_list_h
        + CARD_GAP
        + settings_h
        + NAV_GAP
        + NAV_H
        + PAD;
    ((BASE_WIDTH * scale).round() as i32, (height * scale).round() as i32)
}

pub fn desired_window_size(count: usize, scale: f32) -> (i32, i32) {
    let (cw, ch) = desired_client_size(count, scale);
    let (style, ex) = window_style();
    win32::window_size_for_client(style, ex, cw, ch)
}

fn window_style() -> (WINDOW_STYLE, WINDOW_EX_STYLE) {
    let style = WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX & !WS_THICKFRAME;
    (style, 0)
}

fn loword(value: isize) -> i32 {
    (value as u32 & 0xFFFF) as i16 as i32
}

fn hiword(value: isize) -> i32 {
    ((value as u32 >> 16) & 0xFFFF) as i16 as i32
}

/// 为空状态时展示两张占位卡（鼠标/键盘）。
fn layout_devices(shared: &Shared) -> Vec<(Device, bool)> {
    if shared.devices.is_empty() {
        let mut list = Vec::new();
        for (key, name) in [("mouse", "鼠标"), ("keyboard", "键盘")] {
            list.push((
                Device {
                    key: key.to_string(),
                    kind: key.to_string(),
                    name: name.to_string(),
                    source: if shared.backend_ready {
                        "未检测到设备".to_string()
                    } else {
                        "等待后台服务…".to_string()
                    },
                    ..Default::default()
                },
                true,
            ));
        }
        list
    } else {
        shared.devices.iter().cloned().map(|d| (d, false)).collect()
    }
}

// ---------------------------------------------------------------- 窗口

pub fn register_class(icon_big: HICON, icon_small: HICON) -> bool {
    let class = crate::util::wide(CLASS_NAME);
    let instance = win32::instance();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: icon_big,
        hCursor: win32::arrow_cursor(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: icon_small,
    };
    unsafe { RegisterClassExW(&wc) != 0 }
}

pub fn create_window(icon_big: HICON, icon_small: HICON) -> HWND {
    let scale = unsafe {
        let hdc = GetDC(std::ptr::null_mut());
        let _ = hdc;
        1.0f32
    };
    let _ = scale;
    // 初始按 96 DPI 估算，后续 WM_DPICHANGED / 首次绘制时按实际 DPI 修正。
    let (cw, ch) = desired_client_size(2, 1.0);
    let (ww, wh) = desired_window_size(2, 1.0);
    let _ = (cw, ch);
    let work = work_area();
    let x = work.right - ww - 18;
    let y = work.bottom - wh - 18;
    let class = crate::util::wide(CLASS_NAME);
    let title = crate::util::wide(WINDOW_TITLE);
    let (style, ex) = window_style();
    let hwnd = unsafe {
        CreateWindowExW(
            ex,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x.max(work.left),
            y.max(work.top),
            ww,
            wh,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            win32::instance(),
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        return hwnd;
    }
    state::set_main_hwnd(hwnd);
    win32::set_window_icon(hwnd, icon_big, icon_small);
    let pal = theme::palette();
    win32::apply_titlebar_theme(hwnd, pal.dark, pal.caption, pal.caption_text, pal.caption_border);
    fit_to_screen(hwnd);
    if TEST_NOTIFY.load(Ordering::SeqCst) {
        unsafe {
            SetTimer(hwnd, 3, 2200, None);
        }
    }
    hwnd
}

fn work_area() -> RECT {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    const SPI_GETWORKAREA: u32 = 0x0030;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rect as *mut RECT as *mut std::ffi::c_void,
            0,
        );
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        let (w, h) = win32::screen_size();
        rect.right = w;
        rect.bottom = h;
    }
    rect
}

/// 让窗口高宽匹配当前设备数量/DPI，并保证不越界。
pub fn relayout_window(hwnd: HWND, count: usize) {
    let scale = scale_for(hwnd);
    let (ww, wh) = desired_window_size(count, scale);
    let rc = win32::window_rect(hwnd);
    let work = work_area();
    let mut x = rc.left;
    let mut y = rc.top;
    if let Some(saved) = settings::current().window {
        let _ = saved;
    }
    if x + ww > work.right {
        x = work.right - ww - 12;
    }
    if y + wh > work.bottom {
        y = work.bottom - wh - 12;
    }
    if x < work.left {
        x = work.left + 12;
    }
    if y < work.top {
        y = work.top + 12;
    }
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            ww,
            wh,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn fit_to_screen(hwnd: HWND) {
    let count = device_count(&state::snapshot());
    relayout_window(hwnd, count);
}

// ---------------------------------------------------------------- 绘制

struct Painter<'a> {
    g: &'a Graphics,
    scale: f32,
    hits: Vec<(Rect, Hit)>,
    hover: Option<Hit>,
}

impl<'a> Painter<'a> {
    fn px(&self, v: f32) -> f32 {
        v * self.scale
    }
    fn text(&self, text: &str, x: f32, y: f32, w: f32, h: f32, size: f32, bold: bool, color: u32) {
        self.g.text_left(text, x, y, w, h, self.px(size), bold, color);
    }
    fn text_right(&self, text: &str, x: f32, y: f32, w: f32, h: f32, size: f32, bold: bool, color: u32) {
        self.g.text_right(text, x, y, w, h, self.px(size), bold, color);
    }
    fn text_center(&self, text: &str, x: f32, y: f32, w: f32, h: f32, size: f32, bold: bool, color: u32) {
        self.g.text_center(text, x, y, w, h, self.px(size), bold, color);
    }
    fn measure(&self, text: &str, size: f32, bold: bool) -> f32 {
        self.g.measure_text(text, self.px(size), bold)
    }
    fn card(&self, rect: Rect, radius: f32) {
        let pal = pal();
        self.g.fill_round_rect(rect.x, rect.y, rect.w, rect.h, self.px(radius), pal.card);
        self.g
            .stroke_round_rect(rect.x, rect.y, rect.w, rect.h, self.px(radius), self.px(1.0), pal.border);
    }
    fn add_hit(&mut self, rect: Rect, hit: Hit) {
        self.hits.push((rect, hit));
    }
}

fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }
    let (cw, ch) = win32::client_size(hwnd);
    let scale = scale_for(hwnd);
    let shared = state::snapshot();
    let devices = layout_devices(&shared);
    let settings = settings::current();
    let memdc = unsafe { CreateCompatibleDC(hdc) };
    let bitmap = unsafe { CreateCompatibleBitmap(hdc, cw, ch) };
    let old = unsafe { SelectObject(memdc, bitmap) };
    let mut hits: Vec<(Rect, Hit)> = Vec::new();
    if let Some(g) = Graphics::from_hdc(memdc as *mut std::ffi::c_void) {
        let pal = pal();
        g.clear(pal.bg);
        let hover_code = HOVER.load(Ordering::SeqCst);
        let hover = if hover_code == 0 { None } else { Hit::from_code(hover_code) };
        let mut painter = Painter { g: &g, scale, hits: Vec::new(), hover };
        let width = cw as f32;
        let height = ch as f32;
        draw_header(&mut painter, width);
        draw_hero(&mut painter, &shared, width);
        draw_stats(&mut painter, &devices, width);
        draw_device_list(&mut painter, &devices, width);
        draw_settings(&mut painter, &shared, &settings, width);
        draw_nav(&mut painter, &shared, &settings, width, height);
        hits = std::mem::take(&mut painter.hits);
    }
    unsafe {
        BitBlt(hdc, 0, 0, cw, ch, memdc, 0, 0, SRCCOPY);
        SelectObject(memdc, old);
        DeleteObject(bitmap);
        DeleteDC(memdc);
        EndPaint(hwnd, &ps);
    }
    *hits_store().lock().unwrap() = hits;
}

fn content_width(width: f32, scale: f32) -> f32 {
    width - PAD * scale * 2.0
}
fn hero_y(scale: f32) -> f32 {
    PAD * scale + HEADER_H * scale
}
fn stats_y(scale: f32) -> f32 {
    hero_y(scale) + HERO_H * scale + CARD_GAP * scale
}
fn device_list_y(scale: f32) -> f32 {
    stats_y(scale) + STAT_H * scale + CARD_GAP * scale
}
fn device_list_height(shared: &Shared, scale: f32) -> f32 {
    device_count(shared).max(1) as f32 * LIST_ROW_H * scale + LIST_PAD * 2.0 * scale
}
fn settings_y(shared: &Shared, scale: f32) -> f32 {
    device_list_y(scale) + device_list_height(shared, scale) + CARD_GAP * scale
}

fn hero_text(shared: &Shared) -> String {
    if !shared.backend_ready {
        return "正在连接…".to_string();
    }
    if shared.devices.iter().any(|d| !d.error.is_empty()) {
        return "部分设备未连接".to_string();
    }
    if shared.devices.iter().any(|d| d.stale) {
        return "监测中（部分休眠）".to_string();
    }
    "实时监测中".to_string()
}

fn draw_header(p: &mut Painter, width: f32) {
    let s = p.scale;
    let pal = pal();
    let x = PAD * s;
    let y = PAD * s;
    p.text("Wireless Battery", x, y - 1.0 * s, width - 110.0 * s, 30.0 * s, 24.0, true, pal.text);
    let size = 30.0 * s;
    let rect = Rect::new(x + content_width(width, s) - size, y - 2.0 * s, size, size);
    let color = if p.hover == Some(Hit::Quit) { pal.danger } else { pal.text_default };
    let cx = rect.x + rect.w / 2.0;
    let cy = rect.y + rect.h / 2.0;
    let radius = 9.0 * s;
    p.g.stroke_round_rect(cx - radius, cy - radius, radius * 2.0, radius * 2.0, radius, 1.6 * s, color);
    p.g.draw_line(cx, cy - radius - 2.0 * s, cx, cy + 1.0 * s, 1.6 * s, color);
    p.add_hit(rect, Hit::Quit);
}

fn draw_hero(p: &mut Painter, shared: &Shared, width: f32) {
    let s = p.scale;
    let pal = pal();
    let rect = Rect::new(PAD * s, hero_y(s), content_width(width, s), HERO_H * s);
    p.g.fill_round_rect(rect.x, rect.y, rect.w, rect.h, 20.0 * s, pal.brand);
    p.g.set_round_clip(rect.x, rect.y, rect.w, rect.h, 20.0 * s);
    let cx = rect.x + rect.w - 22.0 * s;
    let cy = rect.y + rect.h + 18.0 * s;
    for (radius, color) in [(36.0, 0x18FFFFFFu32), (58.0, 0x14FFFFFF), (80.0, 0x10FFFFFF)] {
        let r = radius * s;
        p.g.stroke_round_rect(cx - r, cy - r, r * 2.0, r * 2.0, r, 1.5 * s, color);
    }
    p.g.reset_clip();
    let chip = Rect::new(rect.x + 14.0 * s, rect.y + 12.0 * s, 44.0 * s, 19.0 * s);
    p.g.fill_round_rect(chip.x, chip.y, chip.w, chip.h, chip.h / 2.0, 0x33FFFFFF);
    p.text_center("LIVE", chip.x, chip.y, chip.w, chip.h, 8.5, true, 0xFFFFFFFF);
    p.text(&hero_text(shared), rect.x + 14.0 * s, rect.y + 38.0 * s, rect.w - 28.0 * s, 32.0 * s, 22.0, true, 0xFFFFFFFF);
    let subtitle = format!(
        "{} 台设备 · 每 2 秒自动刷新 · {}",
        shared.devices.len().max(1),
        crate::util::fmt_hm(shared.updated_at)
    );
    p.text(&subtitle, rect.x + 14.0 * s, rect.y + 68.0 * s, rect.w - 28.0 * s, 16.0 * s, 10.5, false, 0xCCFFFFFF);
}

fn draw_stats(p: &mut Painter, devices: &[(Device, bool)], width: f32) {
    let s = p.scale;
    let pal = pal();
    let count = devices.len().clamp(1, 3);
    let content = content_width(width, s);
    let gap = STAT_GAP * s;
    let card_w = (content - gap * (count as f32 - 1.0)) / count as f32;
    let y = stats_y(s);
    for (index, (device, _placeholder)) in devices.iter().take(count).enumerate() {
        let x = PAD * s + index as f32 * (card_w + gap);
        let rect = Rect::new(x, y, card_w, STAT_H * s);
        p.card(rect, 20.0);
        let level = device.level();
        let (_, tone) = device.status_text();
        let dot = match tone {
            "online" | "charging" => pal.brand,
            "stale" => pal.warn,
            _ => pal.danger,
        };
        let pct_text = match level {
            Some(value) => format!("{}", value),
            None => "--".to_string(),
        };
        let num_w = p.measure(&pct_text, 34.0, true);
        p.text(&pct_text, x + 16.0 * s, y + 12.0 * s, num_w + 4.0 * s, 42.0 * s, 34.0, true, pal.text);
        if level.is_some() {
            p.text("%", x + 18.0 * s + num_w, y + 30.0 * s, 18.0 * s, 15.0 * s, 11.0, false, pal.text_tertiary);
        }
        p.g.fill_circle(x + 18.0 * s, y + STAT_H * s - 22.0 * s, 2.6 * s, dot);
        p.text(
            device.slot_label(),
            x + 26.0 * s,
            y + STAT_H * s - 32.0 * s,
            card_w - 38.0 * s,
            17.0 * s,
            11.0,
            false,
            pal.text_tertiary,
        );
    }
}

fn draw_device_list(p: &mut Painter, devices: &[(Device, bool)], width: f32) {
    let s = p.scale;
    let pal = pal();
    let x = PAD * s;
    let y = device_list_y(s);
    let w = content_width(width, s);
    let rows = devices.len().max(1) as f32;
    let rect = Rect::new(x, y, w, rows * LIST_ROW_H * s + LIST_PAD * 2.0 * s);
    p.card(rect, 20.0);
    for (index, (device, placeholder)) in devices.iter().enumerate() {
        let row_y = y + LIST_PAD * s + index as f32 * LIST_ROW_H * s;
        if index > 0 {
            p.g.draw_line(x + 14.0 * s, row_y, x + w - 14.0 * s, row_y, 1.0 * s, pal.border);
        }
        p.text(device.slot_label(), x + 14.0 * s, row_y, 52.0 * s, LIST_ROW_H * s, 12.5, true, pal.text);
        let value = if *placeholder {
            device.source.clone()
        } else {
            let percent = match device.level() {
                Some(value) => format!("{}%", value),
                None => "--".to_string(),
            };
            format!("{} · {} · {}", device.display_name(), percent, device.status_text().0)
        };
        p.text_right(
            &truncate(&value, 46),
            x + 72.0 * s,
            row_y,
            w - 86.0 * s,
            LIST_ROW_H * s,
            10.0,
            false,
            pal.text_tertiary,
        );
    }
}

fn draw_settings(p: &mut Painter, shared: &Shared, settings: &settings::Settings, width: f32) {
    let s = p.scale;
    let pal = pal();
    let x = PAD * s;
    let y = settings_y(shared, s);
    let w = content_width(width, s);
    let rect = Rect::new(x, y, w, 3.0 * LIST_ROW_H * s + LIST_PAD * 2.0 * s);
    p.card(rect, 20.0);
    let row_top = |index: f32| y + LIST_PAD * s + index * LIST_ROW_H * s;
    for index in 1..3 {
        let row_y = row_top(index as f32);
        p.g.draw_line(x + 14.0 * s, row_y, x + w - 14.0 * s, row_y, 1.0 * s, pal.border);
    }
    let row_y = row_top(0.0);
    p.text("进程优先级（最高：中）", x + 14.0 * s, row_y, w - 170.0 * s, LIST_ROW_H * s, 12.0, false, pal.text_default);
    let chip_w = 110.0 * s;
    let chip_h = 25.0 * s;
    let chip = Rect::new(x + w - chip_w - 14.0 * s, row_y + (LIST_ROW_H * s - chip_h) / 2.0, chip_w, chip_h);
    p.g.fill_round_rect(chip.x, chip.y, chip.w, chip.h, chip.h / 2.0, pal.card_alt);
    p.g.stroke_round_rect(chip.x, chip.y, chip.w, chip.h, chip.h / 2.0, 1.0 * s, if p.hover == Some(Hit::Priority) { pal.focus } else { pal.border });
    p.text(priority::label_of(&settings.priority), chip.x + 12.0 * s, chip.y, chip.w - 30.0 * s, chip.h, 10.0, false, pal.text);
    let tx = chip.x + chip.w - 15.0 * s;
    let ty = chip.y + chip.h / 2.0 - 1.5 * s;
    p.g.draw_line(tx, ty, tx + 3.0 * s, ty + 3.0 * s, 1.3 * s, pal.text_tertiary);
    p.g.draw_line(tx + 3.0 * s, ty + 3.0 * s, tx + 6.0 * s, ty, 1.3 * s, pal.text_tertiary);
    p.add_hit(Rect::new(x, row_y, w, LIST_ROW_H * s), Hit::Priority);

    let row_y = row_top(1.0);
    p.text("低电量提醒（20% / 10%）", x + 14.0 * s, row_y, w - 100.0 * s, LIST_ROW_H * s, 12.0, false, pal.text_default);
    draw_switch(p, Rect::new(x + w - 52.0 * s, row_y + (LIST_ROW_H * s - 22.0 * s) / 2.0, 38.0 * s, 22.0 * s), settings.notifications);
    p.add_hit(Rect::new(x, row_y, w, LIST_ROW_H * s), Hit::Notify);

    let row_y = row_top(2.0);
    p.text("开机自启", x + 14.0 * s, row_y, w - 100.0 * s, LIST_ROW_H * s, 12.0, false, pal.text_default);
    let pending = PENDING_AUTOSTART.load(Ordering::SeqCst);
    let auto_state = if pending >= 0 {
        pending == 1
    } else {
        shared.autostart.as_ref().map(|a| a.enabled).unwrap_or(false)
    };
    draw_switch(p, Rect::new(x + w - 52.0 * s, row_y + (LIST_ROW_H * s - 22.0 * s) / 2.0, 38.0 * s, 22.0 * s), auto_state);
    p.add_hit(Rect::new(x, row_y, w, LIST_ROW_H * s), Hit::Autostart);
}

fn draw_switch(p: &Painter, rect: Rect, on: bool) {
    let s = p.scale;
    let pal = pal();
    p.g.fill_round_rect(rect.x, rect.y, rect.w, rect.h, rect.h / 2.0, if on { pal.brand } else { pal.track });
    let knob = 17.0 * s;
    let kx = if on { rect.x + rect.w - knob - 2.5 * s } else { rect.x + 2.5 * s };
    let ky = rect.y + (rect.h - knob) / 2.0;
    p.g.fill_circle(kx + knob / 2.0, ky + knob / 2.0, knob / 2.0, pal.knob);
}

fn draw_nav(p: &mut Painter, shared: &Shared, settings: &settings::Settings, width: f32, height: f32) {
    let s = p.scale;
    let pal = pal();
    let x = PAD * s;
    let w = content_width(width, s);
    let y = height - PAD * s - NAV_H * s;
    let bar = Rect::new(x, y, w, NAV_H * s);
    p.g.fill_round_rect(bar.x, bar.y, bar.w, bar.h, bar.h / 2.0, pal.chip_alt);
    let primary = Rect::new(x + 5.0 * s, y + 5.0 * s, 120.0 * s, (NAV_H - 10.0) * s);
    let bg = if p.hover == Some(Hit::Refresh) { pal.focus } else { pal.brand };
    p.g.fill_round_rect(primary.x, primary.y, primary.w, primary.h, primary.h / 2.0, bg);
    p.text_center("立即刷新", primary.x, primary.y, primary.w, primary.h, 11.5, true, pal.on_brand);
    p.add_hit(primary, Hit::Refresh);
    let rest_x = primary.x + primary.w + 5.0 * s;
    let rest_w = (bar.x + bar.w - 5.0 * s) - rest_x;
    let item_w = rest_w / 3.0;
    let pending = PENDING_AUTOSTART.load(Ordering::SeqCst);
    let auto_state = if pending >= 0 {
        pending == 1
    } else {
        shared.autostart.as_ref().map(|a| a.enabled).unwrap_or(false)
    };
    let items: [(Hit, String); 3] = [
        (Hit::Notify, format!("提醒 {}", if settings.notifications { "开" } else { "关" })),
        (Hit::Autostart, format!("自启 {}", if auto_state { "开" } else { "关" })),
        (Hit::Hide, "隐藏".to_string()),
    ];
    for (index, (hit, label)) in items.iter().enumerate() {
        let rect = Rect::new(rest_x + index as f32 * item_w, y + 5.0 * s, item_w, (NAV_H - 10.0) * s);
        let color = if p.hover == Some(*hit) { pal.focus } else { pal.text_default };
        p.text_center(label, rect.x, rect.y, rect.w, rect.h, 10.5, true, color);
        p.add_hit(rect, *hit);
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

// ---------------------------------------------------------------- 交互

fn hit_at(x: f32, y: f32) -> Option<Hit> {
    let hits = hits_store().lock().unwrap();
    hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
}

fn refresh_hover(hwnd: HWND, x: f32, y: f32) -> bool {
    let hit = hit_at(x, y);
    let code = hit.map(|h| h.code()).unwrap_or(0);
    if HOVER.swap(code, Ordering::SeqCst) != code {
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut tme);
        }
        return true;
    }
    false
}

/// 固定实时刷新间隔（秒）：不做「后台/前台」两套节奏，也不给用户调。
pub fn apply_poll_interval(_hwnd: HWND) {
    let target = backend::POLL_INTERVAL;
    let current = state::shared().lock().unwrap().interval;
    if current != target {
        backend::request_interval(target);
    }
}

pub fn show_window(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
    apply_poll_interval(hwnd);
}

pub fn hide_window(hwnd: HWND) {
    save_window_pos(hwnd);
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
    apply_poll_interval(hwnd);
}

pub fn toggle_window(hwnd: HWND) {
    let visible = unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 };
    if visible {
        hide_window(hwnd);
    } else {
        show_window(hwnd);
    }
}

pub fn request_quit(hwnd: HWND) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    save_window_pos(hwnd);
    unsafe {
        DestroyWindow(hwnd);
    }
}

pub fn save_window_pos(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let rc = win32::window_rect(hwnd);
    settings::update(|s| {
        s.window = Some(settings::WindowPos {
            x: rc.left,
            y: rc.top,
            w: rc.right - rc.left,
            h: rc.bottom - rc.top,
        })
    });
}

fn on_hit(hwnd: HWND, hit: Hit) {
    match hit {
        Hit::Priority => {
            let current = priority::normalize(&settings::current().priority);
            let items: Vec<(u32, &str, bool, bool)> = vec![
                (1, "低", current == "idle", true),
                (2, "低于正常", current == "below_normal", true),
                (3, "中（正常）· 最高", current == "normal", true),
            ];
            let cmd = win32::popup_menu(hwnd, &items, win32::cursor_pos());
            if cmd > 0 {
                let level = match cmd {
                    1 => "idle",
                    2 => "below_normal",
                    _ => "normal",
                };
                priority::apply(level);
                backend::request_priority(level);
                settings::update(|s| s.priority = level.to_string());
                unsafe {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
        }
        Hit::Notify => {
            settings::update(|s| s.notifications = !s.notifications);
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        Hit::Autostart => {
            let current = state::shared()
                .lock()
                .unwrap()
                .autostart
                .as_ref()
                .map(|a| a.enabled)
                .unwrap_or(false);
            let desired = !current;
            PENDING_AUTOSTART.store(if desired { 1 } else { 0 }, Ordering::SeqCst);
            backend::request_autostart(desired);
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        Hit::Refresh => {
            REFRESH_FLASH_UNTIL.store(crate::util::now_ms() + 1600, Ordering::SeqCst);
            backend::request_refresh();
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        Hit::Hide => hide_window(hwnd),
        Hit::Quit => request_quit(hwnd),
    }
}

fn handle_tray_menu_command(hwnd: HWND, cmd: u32) {
    match cmd {
        1 => show_window(hwnd),
        2 => {
            REFRESH_FLASH_UNTIL.store(crate::util::now_ms() + 1600, Ordering::SeqCst);
            backend::request_refresh();
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        3 => {
            settings::update(|s| s.notifications = !s.notifications);
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        4 => {
            let current = state::shared()
                .lock()
                .unwrap()
                .autostart
                .as_ref()
                .map(|a| a.enabled)
                .unwrap_or(false);
            PENDING_AUTOSTART.store(if !current { 1 } else { 0 }, Ordering::SeqCst);
            backend::request_autostart(!current);
        }
        5 => request_quit(hwnd),
        _ => {}
    }
}

fn on_notify(hwnd: HWND, device_index: usize, threshold: u32) {
    let shared = state::snapshot();
    let Some(device) = shared.devices.get(device_index) else {
        return;
    };
    let config = settings::current();
    if !config.notifications {
        return;
    }
    let percent = device.level().unwrap_or(threshold as i32);
    let name = device.display_name();
    let slot = device.slot_label();
    let title = if name.is_empty() || name == slot {
        format!("{} 电量不足", slot)
    } else {
        format!("{} 电量不足", name)
    };
    let who = if name.is_empty() || name == slot {
        slot.to_string()
    } else {
        format!("{}（{}）", name, slot)
    };
    let body = format!(
        "{}电量剩余 {}%，低于 {}%，请及时充电。",
        who, percent, threshold
    );
    tray::balloon(hwnd, &device.key, &title, &body);
    let _ = hwnd;
}

// ---------------------------------------------------------------- 窗口过程

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => 0,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let x = loword(lparam) as f32;
            let y = hiword(lparam) as f32;
            refresh_hover(hwnd, x, y);
            0
        }
        win32::WM_MOUSELEAVE => {
            HOVER.store(0, Ordering::SeqCst);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_LBUTTONUP => {
            let x = loword(lparam) as f32;
            let y = hiword(lparam) as f32;
            if let Some(hit) = hit_at(x, y) {
                on_hit(hwnd, hit);
            }
            0
        }
        WM_SETCURSOR => {
            if HOVER.load(Ordering::SeqCst) != 0 {
                SetCursor(win32::hand_cursor());
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_GETMINMAXINFO => {
            let info = lparam as *mut MINMAXINFO;
            if !info.is_null() {
                let count = device_count(&state::snapshot());
                let scale = crop_scale(scale_for(hwnd));
                let (ww, wh) = desired_window_size(count, scale);
                (*info).ptMinTrackSize.x = ww;
                (*info).ptMinTrackSize.y = wh;
                (*info).ptMaxTrackSize.x = ww;
                (*info).ptMaxTrackSize.y = wh;
            }
            0
        }
        WM_CLOSE => {
            if is_quitting() {
                request_quit(hwnd);
            } else if tray::healthy() {
                hide_window(hwnd);
            } else {
                // 托盘图标没注册成功时不能只隐藏，否则会变成看不见的后台进程。
                request_quit(hwnd);
            }
            0
        }
        WM_SIZE => {
            apply_poll_interval(hwnd);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_SHOWWINDOW => {
            apply_poll_interval(hwnd);
            0
        }
        WM_DPICHANGED => {
            let suggested = lparam as *const RECT;
            let count = device_count(&state::snapshot());
            let scale = crop_scale(scale_for(hwnd));
            if !suggested.is_null() {
                let rc = *suggested;
                let (ww, wh) = desired_window_size(count, scale);
                SetWindowPos(hwnd, std::ptr::null_mut(), rc.left, rc.top, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_APP_STATE => {
            if wparam != 0 {
                let count = device_count(&state::snapshot());
                relayout_window(hwnd, count);
            }
            if state::shared().lock().unwrap().autostart.is_some() {
                PENDING_AUTOSTART.store(-1, Ordering::SeqCst);
            }
            let shared = state::snapshot();
            tray::update(hwnd, &shared);
            apply_poll_interval(hwnd);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_APP_SHOW => {
            show_window(hwnd);
            0
        }
        WM_APP_TRAY => {
            let event = lparam as u32;
            match event {
                WM_LBUTTONUP => toggle_window(hwnd),
                WM_RBUTTONUP => {
                    let shared = state::snapshot();
                    let cmd = tray::show_menu(hwnd, &shared);
                    if cmd > 0 {
                        handle_tray_menu_command(hwnd, cmd);
                    }
                }
                0x0405 => show_window(hwnd), // NIN_BALLOONUSERCLICK
                _ => {}
            }
            0
        }
        WM_APP_NOTIFY => {
            on_notify(hwnd, wparam, lparam as u32);
            0
        }
        WM_APP_BACKEND_DOWN => {
            let generation = wparam as u64;
            if is_quitting() {
                return 0;
            }
            let current = state::shared().lock().unwrap().backend_generation;
            if generation != 0 && generation != current {
                return 0;
            }
            tray::update(hwnd, &state::snapshot());
            InvalidateRect(hwnd, std::ptr::null(), 0);
            SetTimer(hwnd, 1, 2200, None);
            0
        }
        WM_TIMER => {
            if wparam == 1 {
                KillTimer(hwnd, 1);
                if !is_quitting() && !backend::is_running() {
                    backend::start(hwnd);
                }
            } else if wparam == 3 {
                KillTimer(hwnd, 3);
                if TEST_NOTIFY.swap(false, Ordering::SeqCst) {
                    tray::balloon(
                        hwnd,
                        "mouse",
                        "电量不足提醒（测试）",
                        "鼠标 电量剩余 20%，低于 20%，请及时充电。",
                    );
                }
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            tray::destroy(hwnd);
            backend::shutdown();
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn crop_scale(scale: f32) -> f32 {
    scale.clamp(0.75, 3.0)
}

// ---------------------------------------------------------------- 消息循环

pub fn run_message_loop() -> i32 {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let ret = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if ret == -1 || ret == 0 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    msg.wParam as i32
}