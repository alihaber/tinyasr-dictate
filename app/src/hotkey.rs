use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_F8, VK_MENU, VK_SHIFT, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, PostMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use tinyasr_app::config::HotkeyPreset;

pub const WM_APP_START_HOLD: u32 = WM_APP + 10;
pub const WM_APP_LOCKED: u32 = WM_APP + 11;
pub const WM_APP_STOP: u32 = WM_APP + 12;
pub const WM_APP_CANCEL: u32 = WM_APP + 13;

static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static PRESET: AtomicU8 = AtomicU8::new(HotkeyPreset::CtrlAltSpace as u8);
static DOUBLE_TAP_ENABLED: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HookState {
    Idle,
    Holding,
    Locked,
}

struct LocalState {
    state: HookState,
    trigger_down: bool,
    last_down: Option<Instant>,
    last_quick_tap_up: Option<Instant>,
}

thread_local! {
    static STATE: std::cell::RefCell<LocalState> = const {
        std::cell::RefCell::new(LocalState {
            state: HookState::Idle,
            trigger_down: false,
            last_down: None,
            last_quick_tap_up: None,
        })
    };
}

pub struct HotkeyHook {
    handle: HHOOK,
}

impl HotkeyHook {
    pub fn install(hwnd: HWND, preset: HotkeyPreset, double_tap_lock: bool) -> Result<Self, String> {
        TARGET_HWND.store(hwnd as isize, Ordering::SeqCst);
        PRESET.store(preset as u8, Ordering::SeqCst);
        DOUBLE_TAP_ENABLED.store(double_tap_lock, Ordering::SeqCst);
        let hmod = unsafe { GetModuleHandleW(ptr::null()) };
        let handle = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), hmod, 0) };
        if handle.is_null() {
            return Err("Klavye kancası (WH_KEYBOARD_LL) kurulamadı.".into());
        }
        Ok(Self { handle })
    }

    pub fn set_preset(preset: HotkeyPreset) {
        PRESET.store(preset as u8, Ordering::SeqCst);
        reset_state();
    }
}

impl Drop for HotkeyHook {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                UnhookWindowsHookEx(self.handle);
            }
            self.handle = ptr::null_mut();
        }
        TARGET_HWND.store(0, Ordering::SeqCst);
    }
}

pub fn reset_state() {
    STATE.with(|cell| {
        let mut st = cell.borrow_mut();
        st.state = HookState::Idle;
        st.trigger_down = false;
        st.last_down = None;
        st.last_quick_tap_up = None;
    });
}

fn post(msg: u32) {
    let h = TARGET_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, msg, 0, 0);
        }
    }
}

fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
}

fn is_trigger_vk(vk: u32, preset: HotkeyPreset) -> bool {
    match preset {
        HotkeyPreset::CtrlAltSpace | HotkeyPreset::CtrlSpace | HotkeyPreset::CtrlShiftSpace => {
            vk == u32::from(VK_SPACE)
        }
        HotkeyPreset::F8 => vk == u32::from(VK_F8),
    }
}

fn modifiers_match(preset: HotkeyPreset) -> bool {
    let ctrl = key_down(VK_CONTROL);
    let alt = key_down(VK_MENU);
    let shift = key_down(VK_SHIFT);
    match preset {
        HotkeyPreset::CtrlAltSpace => ctrl && alt && !shift,
        // Türkçe Q klavyede AltGr = Ctrl + Sağ Alt olduğu için Alt basılı değilken eşleşsin
        HotkeyPreset::CtrlSpace => ctrl && !alt && !shift,
        HotkeyPreset::CtrlShiftSpace => ctrl && shift && !alt,
        HotkeyPreset::F8 => !ctrl && !alt && !shift,
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || lparam == 0 {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }
    let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
    if (kb.flags & LLKHF_INJECTED) != 0 {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }

    let msg = wparam as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode;
    let preset = HotkeyPreset::from_u8(PRESET.load(Ordering::Relaxed));
    let double_tap = DOUBLE_TAP_ENABLED.load(Ordering::Relaxed);

    let suppress = STATE.with(|cell| {
        let mut st = cell.borrow_mut();

        // Kayıt veya kilitli modda Escape ile iptal
        if is_down && vk == u32::from(VK_ESCAPE) && st.state != HookState::Idle {
            st.state = HookState::Idle;
            st.trigger_down = false;
            st.last_quick_tap_up = None;
            post(WM_APP_CANCEL);
            return true;
        }

        if !is_trigger_vk(vk, preset) {
            return false;
        }

        if is_down {
            // Tuş basılı tutulurken gelen otomatik tekrarları yut
            if st.trigger_down {
                return true;
            }
            if st.state == HookState::Locked && modifiers_match(preset) {
                st.trigger_down = true;
                st.state = HookState::Idle;
                st.last_quick_tap_up = None;
                post(WM_APP_STOP);
                return true;
            }
            // Kilitliyken sadece tetikleyici tuşa (ör. Space) tekrar basıldığında da durdur
            if st.state == HookState::Locked && preset == HotkeyPreset::F8 {
                st.trigger_down = true;
                st.state = HookState::Idle;
                post(WM_APP_STOP);
                return true;
            }
            if !modifiers_match(preset) {
                return false;
            }

            let now = Instant::now();
            let is_second_tap = double_tap
                && st
                    .last_quick_tap_up
                    .is_some_and(|t| now.duration_since(t) <= Duration::from_millis(350));

            st.trigger_down = true;
            st.last_down = Some(now);
            if is_second_tap {
                st.last_quick_tap_up = None;
                st.state = HookState::Locked;
                post(WM_APP_LOCKED);
            } else {
                st.state = HookState::Holding;
                post(WM_APP_START_HOLD);
            }
            return true;
        }

        if is_up && st.trigger_down {
            st.trigger_down = false;
            if st.state == HookState::Holding {
                let held = st
                    .last_down
                    .map(|t| t.elapsed())
                    .unwrap_or(Duration::from_millis(500));
                if double_tap && held <= Duration::from_millis(260) {
                    st.last_quick_tap_up = Some(Instant::now());
                } else {
                    st.last_quick_tap_up = None;
                }
                st.state = HookState::Idle;
                post(WM_APP_STOP);
            }
            return true;
        }

        false
    });

    if suppress {
        return 1;
    }
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}
