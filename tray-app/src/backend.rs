//! Python HID 服务进程：启动、JSON-lines 协议、状态广播、低电量提醒检测。
#![allow(dead_code)]

use crate::settings;
use crate::state::{self, Device, StateData, WM_APP_BACKEND_DOWN, WM_APP_NOTIFY, WM_APP_STATE};
use crate::util::debug_log;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// 实时刷新间隔（秒）：固定，不让用户调，避免后台/前台两套节奏。
pub const POLL_INTERVAL: u32 = 2;

pub struct Backend {
    pub child: Child,
    pub stdin: Option<ChildStdin>,
    pub generation: u64,
}

static BACKEND: OnceLock<Mutex<Option<Backend>>> = OnceLock::new();
static REQ_ID: AtomicU64 = AtomicU64::new(1);

fn store() -> &'static Mutex<Option<Backend>> {
    BACKEND.get_or_init(|| Mutex::new(None))
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("battery-tray.exe"))
}

/// 找 my_devices.py：exe 同目录 → backend 子目录 → 上级目录。
pub fn resolve_script() -> Option<PathBuf> {
    let base = exe_dir();
    let candidates = [
        base.join("my_devices.py"),
        base.join("backend").join("my_devices.py"),
        base.join("..").join("my_devices.py"),
        base.join("..").join("..").join("my_devices.py"),
    ];
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
}

/// 找 Python：随包 runtime → 项目 .venv → PATH。
pub fn resolve_python() -> Option<PathBuf> {
    let base = exe_dir();
    let candidates = [
        base.join("runtime").join("python").join("python.exe"),
        base.join(".venv").join("Scripts").join("python.exe"),
        base.join("..").join(".venv").join("Scripts").join("python.exe"),
        base.join("..").join("..").join(".venv").join("Scripts").join("python.exe"),
    ];
    for c in candidates {
        if c.is_file() {
            return std::fs::canonicalize(&c).ok().or(Some(c));
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            for name in ["python.exe", "python3.exe"] {
                let p = PathBuf::from(dir).join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn next_id() -> u64 {
    REQ_ID.fetch_add(1, Ordering::SeqCst)
}

pub fn is_running() -> bool {
    store().lock().unwrap().is_some()
}

/// 启动 Python 后台服务（幂等）。
pub fn start(hwnd: HWND) -> bool {
    if is_running() {
        return true;
    }
    let Some(python) = resolve_python() else {
        set_backend_error("找不到 Python 运行时（runtime\\python 或 .venv）");
        return false;
    };
    let Some(script) = resolve_script() else {
        set_backend_error("找不到 my_devices.py 后端脚本");
        return false;
    };
    let settings = settings::current();
    let mut cmd = Command::new(&python);
    cmd.arg(&script)
        .arg("--service")
        .arg("--interval")
        .arg(POLL_INTERVAL.to_string())
        .arg("--priority")
        .arg(crate::priority::normalize(&settings.priority))
        .arg("--exe-path")
        .arg(exe_path())
        .current_dir(script.parent().unwrap_or_else(|| std::path::Path::new(".")))
        .creation_flags(CREATE_NO_WINDOW)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    debug_log(&format!("spawn python: {:?} script {:?}", python, script));
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            set_backend_error(&format!("无法启动 Python：{}", e));
            return false;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        set_backend_error("无法接管 Python stdout");
        return false;
    };
    let stdin = child.stdin.take();
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut buf: Vec<u8> = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
                let text = String::from_utf8_lossy(&buf);
                debug_log(&format!("[py] {}", text.trim_end()));
            }
        });
    }
    let generation = {
        let mut shared = state::shared().lock().unwrap();
        shared.backend_generation += 1;
        shared.backend_ready = false;
        shared.backend_error.clear();
        shared.backend_generation
    };
    {
        let mut guard = store().lock().unwrap();
        *guard = Some(Backend {
            child,
            stdin,
            generation,
        });
    }
    let hwnd_isize = hwnd as isize;
    std::thread::spawn(move || reader_loop(hwnd_isize, generation, stdout));
    post(hwnd, WM_APP_STATE, 0, 0);
    let _ = send_cmd(json!({"id": next_id(), "cmd": "autostart"}));
    true
}

fn set_backend_error(msg: &str) {
    let mut shared = state::shared().lock().unwrap();
    shared.backend_ready = false;
    shared.backend_error = msg.to_string();
}

fn post(hwnd: HWND, msg: u32, w: usize, l: isize) {
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, msg, w, l);
        }
    }
}

fn reader_loop(hwnd_isize: isize, generation: u64, stdout: std::process::ChildStdout) {
    let hwnd = hwnd_isize as HWND;
    let mut reader = BufReader::new(stdout);
    let mut buf: Vec<u8> = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        // 编码异常也只丢这一行，不退出循环
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str::<Value>(line) {
            Ok(v) => v,
            Err(e) => {
                debug_log(&format!("bad json from backend: {} ({})", e, line));
                continue;
            }
        };
        match value.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "ready" | "state" => {
                if let Some(data) = value.get("data") {
                    if let Ok(parsed) = serde_json::from_value::<StateData>(data.clone()) {
                        apply_state(hwnd, generation, parsed);
                    }
                }
            }
            "response" => handle_response(hwnd, generation, &value),
            _ => {}
        }
    }
    {
        let mut shared = state::shared().lock().unwrap();
        if shared.backend_generation == generation {
            shared.backend_ready = false;
            if shared.backend_error.is_empty() {
                shared.backend_error = "后台服务已退出".to_string();
            }
        }
    }
    if let Ok(mut guard) = store().lock() {
        if let Some(backend) = guard.as_mut() {
            if backend.generation == generation {
                *guard = None;
            }
        }
    }
    post(hwnd, WM_APP_BACKEND_DOWN, generation as usize, 0);
}

fn apply_state(hwnd: HWND, generation: u64, data: StateData) {
    let mut count_changed = false;
    {
        let mut shared = state::shared().lock().unwrap();
        if shared.backend_generation != generation {
            return;
        }
        count_changed = shared.devices.len() != data.devices.len();
        shared.devices = data.devices.clone();
        shared.interval = data.interval;
        shared.updated_at = data.updated_at;
        if !data.version.is_empty() {
            shared.version = data.version;
        }
        shared.backend_ready = true;
        shared.backend_error.clear();
    }
    let notifications = sync_notifications(&data.devices);
    post(hwnd, WM_APP_STATE, if count_changed { 1 } else { 0 }, 0);
    for (idx, threshold) in notifications {
        post(hwnd, WM_APP_NOTIFY, idx, threshold as isize);
    }
}

fn handle_response(hwnd: HWND, generation: u64, value: &Value) {
    let ok = value.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    if !ok {
        let err = value
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("后台命令失败")
            .to_string();
        debug_log(&format!("backend response error: {}", err));
        let mut shared = state::shared().lock().unwrap();
        if shared.backend_generation == generation {
            shared.last_error = err;
        }
        drop(shared);
        post(hwnd, WM_APP_STATE, 0, 0);
        return;
    }
    let Some(data) = value.get("data") else {
        return;
    };
    if data.get("expectedTarget").is_some() || data.get("lnkPath").is_some() {
        if let Ok(auto) = serde_json::from_value::<state::AutostartState>(data.clone()) {
            let mut shared = state::shared().lock().unwrap();
            if shared.backend_generation == generation {
                shared.autostart = Some(auto);
            }
            drop(shared);
            post(hwnd, WM_APP_STATE, 0, 0);
        }
    }
}

/// 低电量阈值检测：20% / 10%，同一阈值同一放电周期只提醒一次。
fn sync_notifications(devices: &[Device]) -> Vec<(usize, u32)> {
    let mut cfg = settings::current();
    if !cfg.notifications {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut changed = false;
    for (idx, device) in devices.iter().enumerate() {
        let entry = cfg.notified.entry(device.key.clone()).or_default();
        let Some(pct) = device.level() else {
            continue;
        };
        if device.charging == Some(true) {
            if !entry.is_empty() {
                entry.clear();
                changed = true;
            }
            continue;
        }
        for threshold in [20u32, 10u32] {
            let t = threshold as i32;
            if pct <= t {
                if !entry.contains(&threshold) {
                    entry.push(threshold);
                    changed = true;
                    out.push((idx, threshold));
                }
            } else if pct > t + 5 && entry.contains(&threshold) {
                entry.retain(|x| *x != threshold);
                changed = true;
            }
        }
    }
    if changed {
        let notified = cfg.notified.clone();
        settings::update(|s| s.notified = notified);
    }
    out
}

pub fn send_cmd(value: Value) -> bool {
    let mut guard = store().lock().unwrap();
    if let Some(backend) = guard.as_mut() {
        let Some(stdin) = stdin_of(backend) else {
            return false;
        };
        let mut line = value.to_string();
        line.push('\n');
        if let Err(e) = stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush()) {
            debug_log(&format!("write backend failed: {}", e));
            return false;
        }
        return true;
    }
    false
}

fn stdin_of(backend: &mut Backend) -> Option<&mut ChildStdin> {
    backend.stdin.as_mut()
}

pub fn request_refresh() {
    let _ = send_cmd(json!({"id": next_id(), "cmd": "refresh"}));
}

pub fn request_interval(seconds: u32) {
    let _ = send_cmd(json!({"id": next_id(), "cmd": "set_interval", "seconds": seconds}));
    let mut shared = state::shared().lock().unwrap();
    shared.interval = seconds;
}

pub fn request_priority(level: &str) {
    let _ = send_cmd(json!({"id": next_id(), "cmd": "set_priority", "level": level}));
}

pub fn request_autostart(enabled: bool) {
    let _ = send_cmd(json!({"id": next_id(), "cmd": "set_autostart", "enabled": enabled}));
}

pub fn request_autostart_state() {
    let _ = send_cmd(json!({"id": next_id(), "cmd": "autostart"}));
}

/// 优雅退出：先 shutdown，再兜底 kill。
pub fn shutdown() {
    let _ = send_cmd(json!({"id": next_id(), "cmd": "shutdown"}));
    std::thread::sleep(std::time::Duration::from_millis(250));
    let mut guard = store().lock().unwrap();
    if let Some(mut backend) = guard.take() {
        if let Some(mut stdin) = backend.stdin.take() {
            let _ = stdin.flush();
            drop(stdin);
        }
        let _ = backend.child.kill();
        let _ = backend.child.wait();
    }
}

pub fn force_kill() {
    let mut guard = store().lock().unwrap();
    if let Some(mut backend) = guard.take() {
        let _ = backend.child.kill();
        let _ = backend.child.wait();
    }
}