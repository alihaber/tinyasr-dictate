use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateDIBSection, CreateFontW, CreatePen,
    CreateRoundRectRgn, CreateSolidBrush, DIB_RGB_COLORS, DT_CENTER, DT_LEFT, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT,
    PS_SOLID, RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, HICON, HWND_TOPMOST, ICONINFO, IDC_ARROW, KillTimer, LWA_ALPHA, LoadCursorW,
    MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostMessageW,
    PostQuitMessage, RegisterClassExW, SM_CXSCREEN, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE,
    SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP,
    WM_COMMAND, WM_DESTROY, WM_NULL, WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use tinyasr_app::asr::AsrEngine;
use tinyasr_app::config::{AppConfig, HotkeyPreset};
use tinyasr_app::log;

use crate::audio::{ChimeKind, MicRecorder, play_chime};
use crate::hotkey::{self, HotkeyHook, WM_APP_CANCEL, WM_APP_LOCKED, WM_APP_START_HOLD, WM_APP_STOP};
use crate::paste;

const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_MODEL_READY: u32 = WM_APP + 20;
const WM_APP_MODEL_ERR: u32 = WM_APP + 21;
const WM_APP_TRANSCRIBE_DONE: u32 = WM_APP + 22;

const TIMER_ANIM: usize = 1;
const TIMER_HIDE: usize = 2;

const PILL_W: i32 = 228;
const PILL_H: i32 = 42;
const PILL_Y: i32 = 18;

const IDM_STATUS: usize = 100;
const IDM_HOTKEY_BASE: usize = 200;
const IDM_TOGGLE_SOUND: usize = 301;
const IDM_TOGGLE_CLIP: usize = 302;
const IDM_COPY_LAST: usize = 401;
const IDM_OPEN_HISTORY: usize = 402;
const IDM_OPEN_MODELS: usize = 403;
const IDM_EXIT: usize = 900;

const MIN_RECORD_SAMPLES: usize = 2_400; // 150 ms @ 16 kHz

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppPhase {
    Loading,
    Ready,
    RecordingHold,
    RecordingLocked,
    Transcribing,
    Notice,
    Error,
}

struct TranscribeResult {
    text: String,
    elapsed_ms: u128,
    audio_s: f32,
    err: Option<String>,
}

struct AppState {
    main_hwnd: HWND,
    pill_hwnd: HWND,
    tray_icon: HICON,
    _hook: Option<HotkeyHook>,
    config: AppConfig,
    engine: Option<Arc<AsrEngine>>,
    load_error: Option<String>,
    phase: AppPhase,
    pill_text: String,
    recorder: Option<MicRecorder>,
    mic_level: Arc<AtomicU32>,
    last_transcript: String,
    notice_until: Option<Instant>,
    anim_tick: u32,
    pending_result: Arc<Mutex<Option<TranscribeResult>>>,
    pending_load_err: Arc<Mutex<Option<String>>>,
}

static APP_STATE: Mutex<Option<AppStatePtr>> = Mutex::new(None);
struct AppStatePtr(*mut AppState);
unsafe impl Send for AppStatePtr {}

fn with_state<R>(f: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    let ptr = APP_STATE.lock().ok()?.as_ref()?.0;
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { f(&mut *ptr) })
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let max_len = dst.len().saturating_sub(1);
    dst.fill(0);
    for (d, u) in dst.iter_mut().zip(s.encode_utf16()).take(max_len) {
        *d = u;
    }
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

/// 32x32 ARGB mikrofon tepsi simgesi oluşturur (harici .ico gerektirmez).
unsafe fn create_tray_icon() -> HICON {
    let size = 32i32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [unsafe { core::mem::zeroed() }],
    };
    let mut bits: *mut core::ffi::c_void = ptr::null_mut();
    let hbm_color = unsafe { CreateDIBSection(ptr::null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0) };
    if hbm_color.is_null() || bits.is_null() {
        return ptr::null_mut();
    }
    let pixels = unsafe { core::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize) };
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dist_c = ((fx - 16.0).powi(2) + (fy - 16.0).powi(2)).sqrt();
            let mut col = 0u32;
            if dist_c <= 15.0 {
                // Koyu yuvarlak rozet (#18181B)
                col = 0xFF18_181B;
                if dist_c >= 13.6 {
                    col = 0xFF3F_3F46;
                }
            }
            // Beyaz mikrofon kapsülü
            let in_cap = (fx - 16.0).abs() <= 3.6 && fy >= 8.0 && fy <= 17.5;
            let in_cap_top = ((fx - 16.0).powi(2) + (fy - 8.5).powi(2)).sqrt() <= 3.6;
            let in_cap_bot = ((fx - 16.0).powi(2) + (fy - 17.0).powi(2)).sqrt() <= 3.6;
            // Stand yayı
            let arc_d = ((fx - 16.0).powi(2) + (fy - 16.5).powi(2)).sqrt();
            let in_arc = fy >= 15.5 && arc_d >= 5.2 && arc_d <= 7.1;
            let in_stem = (fx - 16.0).abs() <= 1.0 && fy >= 22.0 && fy <= 25.5;
            let in_base = (fx - 16.0).abs() <= 4.2 && (fy - 25.5).abs() <= 1.0;

            if in_cap || in_cap_top || in_cap_bot {
                col = 0xFF38_BDF8; // Açık mavi kapsül
            } else if in_arc || in_stem || in_base {
                col = 0xFFF4_F4F5;
            }
            pixels[(y * size + x) as usize] = col;
        }
    }
    let mask_bytes = vec![0u8; ((size * size) / 8) as usize];
    let hbm_mask = unsafe {
        windows_sys::Win32::Graphics::Gdi::CreateBitmap(size, size, 1, 1, mask_bytes.as_ptr() as *const _)
    };
    let ii = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let icon = unsafe { CreateIconIndirect(&ii) };
    unsafe {
        DeleteObject(hbm_color);
        DeleteObject(hbm_mask);
    }
    icon
}

fn add_tray_icon(hwnd: HWND, icon: HICON, tip: &str) {
    let mut nid: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
    nid.cbSize = core::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY;
    nid.hIcon = icon;
    copy_wide(&mut nid.szTip, tip);
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn update_tray_tip(hwnd: HWND, icon: HICON, tip: &str) {
    let mut nid: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
    nid.cbSize = core::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_TIP;
    nid.hIcon = icon;
    copy_wide(&mut nid.szTip, tip);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn show_balloon(hwnd: HWND, icon: HICON, title: &str, text: &str, is_error: bool) {
    let mut nid: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
    nid.cbSize = core::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_INFO;
    nid.hIcon = icon;
    nid.dwInfoFlags = if is_error { NIIF_ERROR } else { NIIF_INFO };
    copy_wide(&mut nid.szInfoTitle, title);
    copy_wide(&mut nid.szInfo, text);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
    nid.cbSize = core::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn show_pill(st: &mut AppState, text: &str, auto_hide_ms: Option<u32>) {
    st.pill_text = text.to_string();
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let x = (screen_w - PILL_W) / 2;
    unsafe {
        SetWindowPos(st.pill_hwnd, HWND_TOPMOST, x, PILL_Y, PILL_W, PILL_H, 0x0010); // SWP_NOACTIVATE
        ShowWindow(st.pill_hwnd, SW_SHOWNOACTIVATE);
        InvalidateRect(st.pill_hwnd, ptr::null(), 1);
        SetTimer(st.main_hwnd, TIMER_ANIM, 33, None);
        if let Some(ms) = auto_hide_ms {
            st.notice_until = Some(Instant::now() + Duration::from_millis(u64::from(ms)));
            SetTimer(st.main_hwnd, TIMER_HIDE, ms, None);
        } else {
            st.notice_until = None;
            KillTimer(st.main_hwnd, TIMER_HIDE);
        }
    }
}

fn hide_pill(st: &mut AppState) {
    st.notice_until = None;
    unsafe {
        KillTimer(st.main_hwnd, TIMER_ANIM);
        KillTimer(st.main_hwnd, TIMER_HIDE);
        ShowWindow(st.pill_hwnd, SW_HIDE);
    }
}

fn start_model_loader(hwnd: HWND, cfg: AppConfig, err_slot: Arc<Mutex<Option<String>>>) {
    let hwnd_addr = hwnd as isize;
    thread::spawn(move || {
        let dir = log::models_dir();
        log::info(&format!(
            "Model yükleniyor: {} ({})",
            dir.join(&cfg.model).display(),
            cfg.language
        ));
        let t0 = Instant::now();
        match AsrEngine::load(&dir, &cfg.model, cfg.threads) {
            Ok(engine) => {
                let langs = engine.langs();
                log::info(&format!(
                    "Model hazır ({} ms) — diller: {:?}, tinypar: {}",
                    t0.elapsed().as_millis(),
                    langs,
                    engine.para_loaded
                ));
                let arc = Arc::new(engine);
                let _ = with_state(|st| {
                    st.engine = Some(arc);
                });
                unsafe {
                    PostMessageW(hwnd_addr as HWND, WM_APP_MODEL_READY, 0, 0);
                }
            }
            Err(e) => {
                log::error(&format!("Model yükleme hatası: {e}"));
                if let Ok(mut g) = err_slot.lock() {
                    *g = Some(e);
                }
                unsafe {
                    PostMessageW(hwnd_addr as HWND, WM_APP_MODEL_ERR, 0, 0);
                }
            }
        }
    });
}

fn handle_start(st: &mut AppState, locked: bool) {
    if st.phase == AppPhase::Loading {
        show_pill(st, "Model yükleniyor...", Some(1200));
        hotkey::reset_state();
        return;
    }
    if st.phase == AppPhase::Error {
        show_pill(st, "Model hatası!", Some(1500));
        hotkey::reset_state();
        return;
    }
    if st.phase == AppPhase::Transcribing {
        hotkey::reset_state();
        return;
    }
    if st.recorder.is_some() {
        if locked {
            st.phase = AppPhase::RecordingLocked;
            show_pill(st, "Kilitli · Dinliyor", None);
        }
        return;
    }
    match MicRecorder::start(Arc::clone(&st.mic_level)) {
        Ok(rec) => {
            st.recorder = Some(rec);
            st.phase = if locked {
                AppPhase::RecordingLocked
            } else {
                AppPhase::RecordingHold
            };
            if st.config.sound_effects {
                play_chime(ChimeKind::Start);
            }
            let label = if locked { "Kilitli · Dinliyor" } else { "Dinliyor..." };
            show_pill(st, label, None);
        }
        Err(e) => {
            log::error(&e);
            hotkey::reset_state();
            show_balloon(st.main_hwnd, st.tray_icon, "TinyASR Mikrofon Hatası", &e, true);
            show_pill(st, "Mikrofon hatası", Some(1600));
        }
    }
}

fn handle_stop(st: &mut AppState) {
    let Some(rec) = st.recorder.take() else {
        return;
    };
    let samples = rec.stop();
    if st.config.sound_effects {
        play_chime(ChimeKind::Stop);
    }
    if samples.len() < MIN_RECORD_SAMPLES {
        st.phase = AppPhase::Ready;
        hide_pill(st);
        return;
    }
    let Some(engine) = st.engine.as_ref().map(Arc::clone) else {
        st.phase = AppPhase::Ready;
        hide_pill(st);
        return;
    };
    st.phase = AppPhase::Transcribing;
    show_pill(st, "Çevriliyor...", None);

    let lang = st.config.language.clone();
    let beam = st.config.beam;
    let hwnd_addr = st.main_hwnd as isize;
    let out_slot = Arc::clone(&st.pending_result);
    thread::spawn(move || {
        let audio_s = samples.len() as f32 / 16_000.0;
        let t0 = Instant::now();
        let res = match engine.transcribe(&samples, &lang, beam) {
            Ok(text) => TranscribeResult {
                text,
                elapsed_ms: t0.elapsed().as_millis(),
                audio_s,
                err: None,
            },
            Err(e) => TranscribeResult {
                text: String::new(),
                elapsed_ms: t0.elapsed().as_millis(),
                audio_s,
                err: Some(e),
            },
        };
        if let Ok(mut g) = out_slot.lock() {
            *g = Some(res);
        }
        unsafe {
            PostMessageW(hwnd_addr as HWND, WM_APP_TRANSCRIBE_DONE, 0, 0);
        }
    });
}

fn handle_cancel(st: &mut AppState) {
    if let Some(rec) = st.recorder.take() {
        let _ = rec.stop();
    }
    if st.config.sound_effects {
        play_chime(ChimeKind::Cancel);
    }
    st.phase = AppPhase::Ready;
    show_pill(st, "İptal edildi", Some(700));
}

fn handle_transcribe_done(st: &mut AppState) {
    let result = st.pending_result.lock().ok().and_then(|mut g| g.take());
    let Some(res) = result else {
        st.phase = AppPhase::Ready;
        hide_pill(st);
        return;
    };
    if let Some(err) = res.err {
        log::error(&format!("Çeviri hatası: {err}"));
        st.phase = AppPhase::Ready;
        show_pill(st, "Çeviri hatası", Some(1500));
        return;
    }
    if res.text.is_empty() {
        st.phase = AppPhase::Notice;
        show_pill(st, "Ses algılanmadı", Some(900));
        return;
    }
    log::info(&format!(
        "Çevrildi ({:.2}s ses -> {} ms): {}",
        res.audio_s, res.elapsed_ms, res.text
    ));
    log::append_history(&res.text);
    st.last_transcript = res.text.clone();
    st.phase = AppPhase::Ready;
    hide_pill(st);

    if let Err(e) = paste::paste_text(&res.text, st.config.restore_clipboard) {
        log::error(&format!("Yapıştırma hatası: {e}"));
        show_balloon(st.main_hwnd, st.tray_icon, "TinyASR", &e, true);
    }
}

fn show_tray_menu(st: &AppState) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let status = match st.phase {
            AppPhase::Loading => format!("Durum: Model yükleniyor... ({})", st.config.language.to_uppercase()),
            AppPhase::Error => "Durum: Model hatası (günlüğü inceleyin)".to_string(),
            AppPhase::RecordingHold | AppPhase::RecordingLocked => "Durum: Dinliyor...".to_string(),
            AppPhase::Transcribing => "Durum: Çevriliyor...".to_string(),
            _ => format!("TinyASR Hazır — {} ({})", st.config.language.to_uppercase(), st.config.hotkey.label()),
        };
        let status_w = wide_null(&status);
        AppendMenuW(menu, MF_STRING | MF_GRAYED, IDM_STATUS, status_w.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

        for (idx, preset) in HotkeyPreset::ALL.iter().enumerate() {
            let flags = MF_STRING | if st.config.hotkey == *preset { MF_CHECKED } else { MF_UNCHECKED };
            let label = wide_null(preset.menu_label());
            AppendMenuW(menu, flags, IDM_HOTKEY_BASE + idx, label.as_ptr());
        }

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        let snd_flags = MF_STRING | if st.config.sound_effects { MF_CHECKED } else { MF_UNCHECKED };
        let snd_w = wide_null("Ses Efekti");
        AppendMenuW(menu, snd_flags, IDM_TOGGLE_SOUND, snd_w.as_ptr());

        let clip_flags = MF_STRING | if st.config.restore_clipboard { MF_CHECKED } else { MF_UNCHECKED };
        let clip_w = wide_null("Panoyu Koru");
        AppendMenuW(menu, clip_flags, IDM_TOGGLE_CLIP, clip_w.as_ptr());

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        let copy_flags = MF_STRING | if st.last_transcript.is_empty() { MF_GRAYED } else { 0 };
        let copy_w = wide_null("Son Çeviriyi Kopyala");
        AppendMenuW(menu, copy_flags, IDM_COPY_LAST, copy_w.as_ptr());

        let hist_w = wide_null("Geçmişi Aç");
        AppendMenuW(menu, MF_STRING, IDM_OPEN_HISTORY, hist_w.as_ptr());

        let mod_w = wide_null("Model Klasörünü Aç");
        AppendMenuW(menu, MF_STRING, IDM_OPEN_MODELS, mod_w.as_ptr());

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        let exit_w = wide_null("Çıkış");
        AppendMenuW(menu, MF_STRING, IDM_EXIT, exit_w.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(st.main_hwnd);
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            st.main_hwnd,
            ptr::null(),
        );
        PostMessageW(st.main_hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

fn open_path(path: &std::path::Path) {
    let op = wide_null("open");
    let target = wide_null(&path.display().to_string());
    unsafe {
        ShellExecuteW(ptr::null_mut(), op.as_ptr(), target.as_ptr(), ptr::null(), ptr::null(), SW_SHOW);
    }
}

fn handle_command(st: &mut AppState, id: usize) {
    if (IDM_HOTKEY_BASE..IDM_HOTKEY_BASE + HotkeyPreset::ALL.len()).contains(&id) {
        let preset = HotkeyPreset::ALL[id - IDM_HOTKEY_BASE];
        st.config.hotkey = preset;
        HotkeyHook::set_preset(preset);
        let _ = st.config.save(&log::config_path());
        update_tray_tip(
            st.main_hwnd,
            st.tray_icon,
            &format!("TinyASR ({}) — {}", st.config.language.to_uppercase(), preset.label()),
        );
        show_pill(st, preset.label(), Some(1200));
        return;
    }
    match id {
        IDM_TOGGLE_SOUND => {
            st.config.sound_effects = !st.config.sound_effects;
            let _ = st.config.save(&log::config_path());
        }
        IDM_TOGGLE_CLIP => {
            st.config.restore_clipboard = !st.config.restore_clipboard;
            let _ = st.config.save(&log::config_path());
        }
        IDM_COPY_LAST => {
            if !st.last_transcript.is_empty() {
                let _ = paste::set_clipboard_text(&st.last_transcript);
                show_pill(st, "Panoya kopyalandı", Some(900));
            }
        }
        IDM_OPEN_HISTORY => {
            let hp = log::history_path();
            if !hp.exists() {
                let _ = std::fs::write(&hp, "");
            }
            open_path(&hp);
        }
        IDM_OPEN_MODELS => {
            open_path(&log::models_dir());
        }
        IDM_EXIT => {
            unsafe { DestroyWindow(st.main_hwnd) };
        }
        _ => {}
    }
}

unsafe extern "system" fn main_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_TRAY => {
            if (lparam as u32) == WM_RBUTTONUP {
                with_state(|st| show_tray_menu(st));
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            with_state(|st| handle_command(st, id));
            0
        }
        WM_APP_START_HOLD => {
            with_state(|st| handle_start(st, false));
            0
        }
        WM_APP_LOCKED => {
            with_state(|st| handle_start(st, true));
            0
        }
        WM_APP_STOP => {
            with_state(handle_stop);
            0
        }
        WM_APP_CANCEL => {
            with_state(handle_cancel);
            0
        }
        WM_APP_MODEL_READY => {
            with_state(|st| {
                st.phase = AppPhase::Ready;
                let tip = format!(
                    "TinyASR ({}) — {}",
                    st.config.language.to_uppercase(),
                    st.config.hotkey.label()
                );
                update_tray_tip(st.main_hwnd, st.tray_icon, &tip);
                show_balloon(
                    st.main_hwnd,
                    st.tray_icon,
                    "TinyASR Türkçe Hazır",
                    &format!("Konuşmak için {} tuşlarına basılı tutun (çift dokun: kilitle, Esc: iptal).", st.config.hotkey.label()),
                    false,
                );
            });
            0
        }
        WM_APP_MODEL_ERR => {
            with_state(|st| {
                st.phase = AppPhase::Error;
                let err = st.pending_load_err.lock().ok().and_then(|mut g| g.take()).unwrap_or_else(|| "Bilinmeyen hata".into());
                st.load_error = Some(err.clone());
                update_tray_tip(st.main_hwnd, st.tray_icon, "TinyASR — Model hatası");
                show_balloon(st.main_hwnd, st.tray_icon, "TinyASR Model Hatası", &err, true);
            });
            0
        }
        WM_APP_TRANSCRIBE_DONE => {
            with_state(handle_transcribe_done);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                with_state(|st| {
                    st.anim_tick = st.anim_tick.wrapping_add(1);
                    unsafe { InvalidateRect(st.pill_hwnd, ptr::null(), 0) };
                });
            } else if wparam == TIMER_HIDE {
                with_state(|st| {
                    if st.notice_until.is_some_and(|t| Instant::now() >= t) {
                        hide_pill(st);
                        if st.phase == AppPhase::Notice {
                            st.phase = AppPhase::Ready;
                        }
                    }
                });
            }
            0
        }
        WM_DESTROY => {
            with_state(|st| {
                if let Some(rec) = st.recorder.take() {
                    let _ = rec.stop();
                }
                remove_tray_icon(st.main_hwnd);
                if !st.tray_icon.is_null() {
                    unsafe { DestroyIcon(st.tray_icon) };
                    st.tray_icon = ptr::null_mut();
                }
                if !st.pill_hwnd.is_null() {
                    unsafe { DestroyWindow(st.pill_hwnd) };
                    st.pill_hwnd = ptr::null_mut();
                }
                st._hook = None;
            });
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn pill_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe { core::mem::zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let snap = with_state(|st| {
                (
                    st.phase,
                    st.pill_text.clone(),
                    f32::from_bits(st.mic_level.load(Ordering::Relaxed)),
                    st.anim_tick,
                )
            });
            if let Some((phase, text, level, tick)) = snap {
                unsafe {
                    let bg = CreateSolidBrush(rgb(24, 24, 27));
                    let pen = CreatePen(PS_SOLID, 1, rgb(63, 63, 70));
                    let old_br = SelectObject(hdc, bg);
                    let old_pen = SelectObject(hdc, pen);
                    RoundRect(hdc, 0, 0, PILL_W, PILL_H, 21, 21);
                    SelectObject(hdc, old_br);
                    SelectObject(hdc, old_pen);
                    DeleteObject(bg);
                    DeleteObject(pen);

                    let dot_col = match phase {
                        AppPhase::RecordingHold => rgb(239, 68, 68),
                        AppPhase::RecordingLocked => rgb(245, 158, 11),
                        AppPhase::Transcribing => rgb(56, 189, 248),
                        AppPhase::Error => rgb(239, 68, 68),
                        _ => rgb(161, 161, 170),
                    };
                    let dot_br = CreateSolidBrush(dot_col);
                    let dot_pen = CreatePen(PS_SOLID, 1, dot_col);
                    let ob = SelectObject(hdc, dot_br);
                    let op = SelectObject(hdc, dot_pen);
                    Ellipse(hdc, 14, 16, 24, 26);
                    SelectObject(hdc, ob);
                    SelectObject(hdc, op);
                    DeleteObject(dot_br);
                    DeleteObject(dot_pen);

                    let font_name = wide_null("Segoe UI");
                    let font = CreateFontW(
                        -14, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 0, 0, font_name.as_ptr(),
                    );
                    let old_font = SelectObject(hdc, font);
                    SetBkMode(hdc, TRANSPARENT as i32);
                    SetTextColor(hdc, rgb(244, 244, 245));
                    let is_recording = matches!(phase, AppPhase::RecordingHold | AppPhase::RecordingLocked);
                    let text_right = if is_recording { PILL_W - 60 } else { PILL_W - 14 };
                    let mut rc = RECT {
                        left: 32,
                        top: 0,
                        right: text_right,
                        bottom: PILL_H,
                    };
                    let mut wtext = wide_null(&text);
                    wtext.pop();
                    let align = if is_recording {
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE
                    } else {
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE
                    };
                    DrawTextW(hdc, wtext.as_ptr(), wtext.len() as i32, &mut rc, align);
                    SelectObject(hdc, old_font);
                    DeleteObject(font);

                    if is_recording {
                        let bar_br = CreateSolidBrush(rgb(244, 244, 245));
                        let base_x = PILL_W - 56;
                        for i in 0..7i32 {
                            let phase_off = (tick as f32 * 0.25) + i as f32 * 0.9;
                            let wave = (phase_off.sin() * 0.5 + 0.5) * 0.65 + 0.35;
                            let h = (4.0 + level.max(0.08) * 20.0 * wave).clamp(4.0, 22.0) as i32;
                            let bx = base_x + i * 6;
                            let top = (PILL_H - h) / 2;
                            let r = RECT {
                                left: bx,
                                top,
                                right: bx + 3,
                                bottom: top + h,
                            };
                            FillRect(hdc, &r, bar_br);
                        }
                        DeleteObject(bar_br);
                    }
                }
            }
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn run(cfg: AppConfig) -> i32 {
    unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let main_cls = wide_null("TinyAsrDictateMain");
        let pill_cls = wide_null("TinyAsrDictatePill");

        let wc_main = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: main_cls.as_ptr(),
            hIconSm: ptr::null_mut(),
        };
        RegisterClassExW(&wc_main);

        let wc_pill = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(pill_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: pill_cls.as_ptr(),
            hIconSm: ptr::null_mut(),
        };
        RegisterClassExW(&wc_pill);

        let title = wide_null("TinyASR Dictate");
        let main_hwnd = CreateWindowExW(
            0,
            main_cls.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        );
        if main_hwnd.is_null() {
            log::error("Ana pencere oluşturulamadı.");
            return 1;
        }

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let pill_hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            pill_cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            (screen_w - PILL_W) / 2,
            PILL_Y,
            PILL_W,
            PILL_H,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        );
        if pill_hwnd.is_null() {
            log::error("Kapsül pencere oluşturulamadı.");
            DestroyWindow(main_hwnd);
            return 1;
        }
        SetLayeredWindowAttributes(pill_hwnd, 0, 238, LWA_ALPHA);
        let rgn = CreateRoundRectRgn(0, 0, PILL_W + 1, PILL_H + 1, 21, 21);
        SetWindowRgn(pill_hwnd, rgn, 1);

        let tray_icon = create_tray_icon();
        let hook = match HotkeyHook::install(main_hwnd, cfg.hotkey, cfg.double_tap_lock) {
            Ok(h) => {
                log::info(&format!("Klavye kancası kuruldu: {}", cfg.hotkey.label()));
                Some(h)
            }
            Err(e) => {
                log::error(&e);
                None
            }
        };

        let pending_load_err = Arc::new(Mutex::new(None));
        let mut boxed = Box::new(AppState {
            main_hwnd,
            pill_hwnd,
            tray_icon,
            _hook: hook,
            config: cfg.clone(),
            engine: None,
            load_error: None,
            phase: AppPhase::Loading,
            pill_text: String::from("Yükleniyor..."),
            recorder: None,
            mic_level: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            last_transcript: String::new(),
            notice_until: None,
            anim_tick: 0,
            pending_result: Arc::new(Mutex::new(None)),
            pending_load_err: Arc::clone(&pending_load_err),
        });
        let raw_ptr: *mut AppState = &mut *boxed;
        if let Ok(mut g) = APP_STATE.lock() {
            *g = Some(AppStatePtr(raw_ptr));
        }

        add_tray_icon(
            main_hwnd,
            tray_icon,
            &format!("TinyASR ({}) — Yükleniyor...", cfg.language.to_uppercase()),
        );
        start_model_loader(main_hwnd, cfg, pending_load_err);

        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if let Ok(mut g) = APP_STATE.lock() {
            *g = None;
        }
        drop(boxed);
        msg.wParam as i32
    }
}
