use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Uygulama taban klasörünü (.exe yanında `models/` varsa orası, yoksa `target/release` üst klasörleri) döndürür.
pub fn base_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let dir = exe.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if dir.join("models").is_dir() {
        return dir;
    }
    // `app/target/release/` altında çalıştırılırsa depo köküne geri çık
    let mut cur = dir.as_path();
    for _ in 0..4 {
        if let Some(parent) = cur.parent() {
            if parent.join("models").is_dir() {
                return parent.to_path_buf();
            }
            cur = parent;
        }
    }
    dir
}

pub fn models_dir() -> PathBuf {
    base_dir().join("models")
}

pub fn log_path() -> PathBuf {
    base_dir().join("tinyasr-dictate.log")
}

pub fn history_path() -> PathBuf {
    base_dir().join("history.txt")
}

pub fn config_path() -> PathBuf {
    base_dir().join("config.json")
}

fn timestamp_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Türkiye saati UTC+3 (basit sabit ofset, sıfır dış bağımlılık)
    let local_secs = secs + 3 * 3600;
    let days = local_secs / 86_400;
    let rem = local_secs % 86_400;
    let h = rem / 3_600;
    let m = (rem % 3_600) / 60;
    let s = rem % 60;
    let (y, mo, d) = civil_from_days(days as i64);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}")
}

/// Howard Hinnant algoritmasıyla Unix gün sayısını (Y, M, D) takvim tarihine çevirir.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

pub fn info(msg: &str) {
    write_line("INFO", msg);
}

pub fn error(msg: &str) {
    write_line("ERROR", msg);
}

fn write_line(level: &str, msg: &str) {
    let _guard = LOG_LOCK.lock();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(f, "[{}] [{}] {}", timestamp_utc(), level, msg);
    }
}

pub fn append_history(text: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let _guard = LOG_LOCK.lock();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(history_path()) {
        let _ = writeln!(f, "[{}] {}", timestamp_utc(), trimmed);
    }
}
