//! 小工具：宽字符串、时间换算、调试日志。
use std::time::{SystemTime, UNIX_EPOCH};

pub fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

pub fn put_wide(dest: &mut [u16], s: &str) {
    if dest.is_empty() {
        return;
    }
    let mut n = 0usize;
    for unit in s.encode_utf16() {
        if n + 1 >= dest.len() {
            break;
        }
        dest[n] = unit;
        n += 1;
    }
    dest[n] = 0;
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn epoch_ms_from_civil(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    (days_from_civil(y, mo, d) * 86_400 + h * 3_600 + mi * 60 + s) * 1000
}

pub fn fmt_clock(ms: i64) -> String {
    if ms <= 0 {
        return "--:--:--".to_string();
    }
    let local = ms + crate::win32::local_tz_offset_seconds() * 1000;
    let secs = local.div_euclid(1000);
    let day = secs.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day / 3600, (day % 3600) / 60, day % 60)
}

pub fn fmt_hm(ms: i64) -> String {
    let full = fmt_clock(ms);
    full[0..5].to_string()
}

/// 仅当 BATTERY_TRAY_DEBUG=1 时写 %TEMP%\battery-tray-debug.log。
pub fn debug_log(msg: &str) {
    if std::env::var("BATTERY_TRAY_DEBUG").ok().as_deref() != Some("1") {
        return;
    }
    if let Ok(dir) = std::env::var("TEMP") {
        use std::io::Write;
        let path = std::path::Path::new(&dir).join("battery-tray-debug.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "[{}] {}", now_ms(), msg);
        }
    }
}
