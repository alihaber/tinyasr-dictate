#![windows_subsystem = "windows"]

mod audio;
mod hotkey;
mod paste;
mod ui;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware;

use tinyasr_app::config::AppConfig;
use tinyasr_app::log;

fn main() {
    let mutex_name: Vec<u16> = "Local\\TinyAsrDictateSingleInstance\0".encode_utf16().collect();
    let mutex = unsafe { CreateMutexW(core::ptr::null(), 1, mutex_name.as_ptr()) };
    if !mutex.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(mutex) };
        return;
    }

    unsafe {
        SetProcessDPIAware();
    }

    let cfg = AppConfig::load_or_default(&log::config_path());
    log::info(&format!(
        "TinyASR başlatıldı — dil: {}, model: {}, kısayol: {}, beam: {}, threads: {}",
        cfg.language,
        cfg.model,
        cfg.hotkey.label(),
        cfg.beam,
        cfg.threads
    ));
    let code = ui::run(cfg);
    log::info(&format!("TinyASR kapandı (kod: {code})"));

    if !mutex.is_null() {
        unsafe { CloseHandle(mutex) };
    }
    std::process::exit(code);
}
