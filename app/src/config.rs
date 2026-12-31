use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HotkeyPreset {
    CtrlAltSpace = 0,
    CtrlSpace = 1,
    CtrlShiftSpace = 2,
    F8 = 3,
}

impl HotkeyPreset {
    pub const ALL: [HotkeyPreset; 4] = [
        HotkeyPreset::CtrlAltSpace,
        HotkeyPreset::CtrlSpace,
        HotkeyPreset::CtrlShiftSpace,
        HotkeyPreset::F8,
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::CtrlAltSpace,
            1 => Self::CtrlSpace,
            2 => Self::CtrlShiftSpace,
            3 => Self::F8,
            _ => Self::CtrlAltSpace,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CtrlAltSpace => "ctrl_alt_space",
            Self::CtrlSpace => "ctrl_space",
            Self::CtrlShiftSpace => "ctrl_shift_space",
            Self::F8 => "f8",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "ctrl_alt_space" => Self::CtrlAltSpace,
            "ctrl_space" => Self::CtrlSpace,
            "ctrl_shift_space" => Self::CtrlShiftSpace,
            "f8" => Self::F8,
            _ => Self::CtrlAltSpace,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CtrlAltSpace => "Ctrl + Alt + Space",
            Self::CtrlSpace => "Ctrl + Space",
            Self::CtrlShiftSpace => "Ctrl + Shift + Space",
            Self::F8 => "F8",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::CtrlAltSpace => "Kısayol: Ctrl + Alt + Space",
            Self::CtrlSpace => "Kısayol: Ctrl + Space (Hex kapalıysa)",
            Self::CtrlShiftSpace => "Kısayol: Ctrl + Shift + Space",
            Self::F8 => "Kısayol: F8",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub hotkey: HotkeyPreset,
    pub language: String,
    pub model: String,
    pub beam: usize,
    pub threads: usize,
    pub sound_effects: bool,
    pub restore_clipboard: bool,
    pub double_tap_lock: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: HotkeyPreset::CtrlAltSpace,
            language: String::from("tr"),
            model: String::from("tr-az.tzf"),
            beam: 4,
            threads: 4,
            sound_effects: true,
            restore_clipboard: true,
            double_tap_lock: true,
        }
    }
}

impl AppConfig {
    pub fn load_or_default(path: &Path) -> Self {
        let Ok(content) = fs::read_to_string(path) else {
            let cfg = Self::default();
            let _ = cfg.save(path);
            return cfg;
        };
        Self::from_json(&content)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
        }
        fs::write(path, self.to_json()).map_err(|e| format!("Ayar dosyası yazılamadı: {e}"))
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"hotkey\": \"{}\",\n  \"language\": \"{}\",\n  \"model\": \"{}\",\n  \"beam\": {},\n  \"threads\": {},\n  \"sound_effects\": {},\n  \"restore_clipboard\": {},\n  \"double_tap_lock\": {}\n}}\n",
            escape_json(self.hotkey.as_str()),
            escape_json(&self.language),
            escape_json(&self.model),
            self.beam,
            self.threads,
            self.sound_effects,
            self.restore_clipboard,
            self.double_tap_lock,
        )
    }

    pub fn from_json(s: &str) -> Self {
        let mut cfg = Self::default();
        if let Some(v) = extract_str(s, "hotkey") {
            cfg.hotkey = HotkeyPreset::parse(&v);
        }
        if let Some(v) = extract_str(s, "language")
            && !v.trim().is_empty()
        {
            cfg.language = v;
        }
        if let Some(v) = extract_str(s, "model")
            && !v.trim().is_empty()
        {
            cfg.model = v;
        }
        if let Some(v) = extract_usize(s, "beam") {
            cfg.beam = v.clamp(1, 16);
        }
        if let Some(v) = extract_usize(s, "threads") {
            cfg.threads = v.clamp(1, 32);
        }
        if let Some(v) = extract_bool(s, "sound_effects") {
            cfg.sound_effects = v;
        }
        if let Some(v) = extract_bool(s, "restore_clipboard") {
            cfg.restore_clipboard = v;
        }
        if let Some(v) = extract_bool(s, "double_tap_lock") {
            cfg.double_tap_lock = v;
        }
        cfg
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn find_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    Some(rest[colon + 1..].trim_start())
}

fn extract_str(json: &str, key: &str) -> Option<String> {
    let val = find_value(json, key)?;
    let rest = val.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

fn extract_bool(json: &str, key: &str) -> Option<bool> {
    let val = find_value(json, key)?;
    if val.starts_with("true") {
        Some(true)
    } else if val.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn extract_usize(json: &str, key: &str) -> Option<usize> {
    let val = find_value(json, key)?;
    let digits: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<usize>().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip() {
        let cfg = AppConfig {
            hotkey: HotkeyPreset::F8,
            language: "tr".into(),
            model: "tr-az.tzf".into(),
            beam: 6,
            threads: 8,
            sound_effects: false,
            restore_clipboard: true,
            double_tap_lock: false,
        };
        let parsed = AppConfig::from_json(&cfg.to_json());
        assert_eq!(parsed.hotkey, HotkeyPreset::F8);
        assert_eq!(parsed.language, "tr");
        assert_eq!(parsed.model, "tr-az.tzf");
        assert_eq!(parsed.beam, 6);
        assert_eq!(parsed.threads, 8);
        assert!(!parsed.sound_effects);
        assert!(parsed.restore_clipboard);
        assert!(!parsed.double_tap_lock);
    }
}
