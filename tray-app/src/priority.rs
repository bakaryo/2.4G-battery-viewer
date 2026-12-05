//! 进程优先级：界面最高只允许「正常（中）」，更低的档位可选。
#![allow(dead_code)]

use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetPriorityClass, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
    IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
};

pub const LEVELS: [&str; 3] = ["idle", "below_normal", "normal"];

pub fn normalize(level: &str) -> &'static str {
    match level {
        "idle" => "idle",
        "below_normal" => "below_normal",
        // 任何高于「中」的请求一律降到 normal
        _ => "normal",
    }
}

pub fn class_of(level: &str) -> u32 {
    match normalize(level) {
        "idle" => IDLE_PRIORITY_CLASS,
        "below_normal" => BELOW_NORMAL_PRIORITY_CLASS,
        _ => NORMAL_PRIORITY_CLASS,
    }
}

pub fn label_of(level: &str) -> &'static str {
    match normalize(level) {
        "idle" => "低",
        "below_normal" => "低于正常",
        _ => "中（正常）",
    }
}

/// 应用到当前进程，返回实际生效的档位。
pub fn apply(level: &str) -> &'static str {
    let level = normalize(level);
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), class_of(level));
    }
    level
}

pub fn current_class() -> u32 {
    unsafe { GetPriorityClass(GetCurrentProcess()) }
}
