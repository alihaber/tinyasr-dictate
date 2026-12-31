use std::ptr;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_CONTROL, VK_MENU,
    VK_SHIFT,
};

const CF_UNICODETEXT_FMT: u32 = 13;
const VK_V_KEY: u16 = 0x56;

fn open_clipboard_retry() -> bool {
    for _ in 0..5 {
        if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
            return true;
        }
        thread::sleep(Duration::from_millis(15));
    }
    false
}

pub fn get_clipboard_text() -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT_FMT) == 0 {
            return None;
        }
        if !open_clipboard_retry() {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT_FMT);
        let result = if handle.is_null() {
            None
        } else {
            let locked = GlobalLock(handle as HGLOBAL) as *const u16;
            if locked.is_null() {
                None
            } else {
                let mut len = 0usize;
                while *locked.add(len) != 0 {
                    len += 1;
                }
                let slice = core::slice::from_raw_parts(locked, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(handle as HGLOBAL);
                Some(text)
            }
        };
        CloseClipboard();
        result
    }
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let bytes = wide.len() * 2;

    if !open_clipboard_retry() {
        return Err("Pano açılamadı.".into());
    }
    unsafe {
        if EmptyClipboard() == 0 {
            CloseClipboard();
            return Err("Pano temizlenemedi.".into());
        }
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return Err("Pano belleği ayrılamadı.".into());
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return Err("Pano belleği kilitlenemedi.".into());
        }
        ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        GlobalUnlock(hmem);
        if SetClipboardData(CF_UNICODETEXT_FMT, hmem as HANDLE).is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return Err("Pano verisi yazılamadı.".into());
        }
        CloseClipboard();
    }
    Ok(())
}

/// Metni aktif pencereye pano + `Ctrl+V` ile yapıştırır; istenirse eski pano metnini geri yükler.
pub fn paste_text(text: &str, restore_clipboard: bool) -> Result<(), String> {
    let previous = if restore_clipboard {
        get_clipboard_text()
    } else {
        None
    };

    set_clipboard_text(text)?;
    thread::sleep(Duration::from_millis(35));

    send_ctrl_v();

    if restore_clipboard && let Some(prev) = previous {
        let written = text.to_string();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(350));
            if get_clipboard_text().as_deref() == Some(written.as_str()) {
                let _ = set_clipboard_text(&prev);
            }
        });
    }
    Ok(())
}

fn send_ctrl_v() {
    let key = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // Kısayoldan kalan Alt/Shift varsa yapıştırmayı bozmaması için önce serbest bırak
    let inputs = [
        key(VK_MENU, true),
        key(VK_SHIFT, true),
        key(VK_CONTROL, false),
        key(VK_V_KEY, false),
        key(VK_V_KEY, true),
        key(VK_CONTROL, true),
    ];
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            core::mem::size_of::<INPUT>() as i32,
        );
    }
}
