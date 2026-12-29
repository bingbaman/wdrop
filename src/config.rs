// SPDX-License-Identifier: GPL-3.0-only
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
pub const VERSION: &str = "0.8.1-dev.12";
pub fn local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .expect("LOCALAPPDATA")
}
pub fn base() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned()
}
pub fn target() -> PathBuf {
    // Point builds in this development family retain the scoped receiver paths.
    local().join("Programs/wdrop/0.8.1-dev")
}
pub fn home() -> PathBuf {
    local().join("HUA/Link")
}
pub fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
pub fn save(path: &Path, data: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(data)?;
    let t = path.with_extension(format!("{}.tmp", stamp()));
    fs::create_dir_all(path.parent().unwrap())?;
    let mut f = fs::File::create_new(&t)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(t, path)
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "PascalCase")]
pub struct Prefs {
    pub language: crate::i18n::Language,
    pub name: String,
    pub mode: u8,
    pub id: String,
    pub strip: bool,
    pub show_player: bool,
    pub absolute_pointer: bool,
    // Only enables the settings entry. Pairing and session approval are separate.
    pub experimental_iphone_control: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub target: String,
    pub appearance: u8,
    pub clipboard_enabled: bool,
    pub receive: bool,
    pub paired_setup: bool,
    pub sharing_setup: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        let b = getrandom::u64().unwrap_or(stamp() as u64).to_ne_bytes();
        Self {
            name: "wdrop".into(),
            language: crate::i18n::Language::System,
            mode: 0,
            id: format!(
                "02:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                b[0], b[1], b[2], b[3], b[4]
            ),
            strip: false,
            show_player: true,
            absolute_pointer: false,
            experimental_iphone_control: false,
            x: None,
            y: None,
            target: "receive".into(),
            appearance: 2,
            clipboard_enabled: false,
            receive: false,
            paired_setup: false,
            sharing_setup: false,
        }
    }
}
impl Prefs {
    pub fn load(dir: &Path) -> Self {
        let mut v: Self = ["wdrop08.local.json", "settings.json"]
            .iter()
            .find_map(|n| serde_json::from_slice(&fs::read(dir.join(n)).ok()?).ok())
            .unwrap_or_default();
        if v.id.len() != 17
            || !v.id.starts_with("02:")
            || !v
                .id
                .split(':')
                .all(|b| b.len() == 2 && b.bytes().all(|x| x.is_ascii_hexdigit()))
        {
            v.id = Self::default().id
        }
        if !valid_name(&v.name) {
            v.name = "wdrop".into()
        }
        if !["receive", "drop", "clip", "mute", "player"].contains(&v.target.as_str()) {
            v.target = "receive".into()
        }
        if v.appearance != 0 {
            v.appearance = 2
        }
        v.mode = v.mode.min(1);
        v
    }
    pub fn save(&self) -> io::Result<()> {
        save(&home().join("wdrop08.local.json"), self)
    }
}
pub use wdrop_receivers::valid_name;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iphone_experiment_requires_explicit_opt_in_even_after_absolute_mode() {
        let mut p: Prefs =
            serde_json::from_str(r#"{"AbsolutePointer":true,"PairedSetup":true,"Receive":true}"#)
                .unwrap();
        assert!(p.absolute_pointer && p.paired_setup && p.receive);
        assert!(!p.experimental_iphone_control && !Prefs::default().experimental_iphone_control);
        for on in [true, false] {
            p.experimental_iphone_control = on;
            let json = serde_json::to_vec(&p).unwrap();
            let restored: Prefs = serde_json::from_slice(&json).unwrap();
            assert_eq!(restored.experimental_iphone_control, on);
            assert!(restored.absolute_pointer && restored.receive && restored.paired_setup);
        }
    }
    #[test]
    fn glass_default_preserves_mono() {
        assert_eq!(Prefs::default().appearance, 2);
        assert_eq!(serde_json::from_str::<Prefs>("{}").unwrap().appearance, 2);
        assert_eq!(
            serde_json::from_str::<Prefs>(r#"{"Appearance":0}"#)
                .unwrap()
                .appearance,
            0
        );
    }
    #[test]
    fn migrate_legacy() {
        let p = std::env::temp_dir().join(format!("wdrop-migration-{}", stamp()));
        let old = serde_json::json!({"Name":"我的电脑","Target":"clip","Appearance":2,"Id":"02:12:34:56:78:90","ClipboardEnabled":true});
        save(&p.join("settings.json"), &old).unwrap();
        let a = Prefs::load(&p);
        assert_eq!(a.id, "02:12:34:56:78:90");
        assert!(a.clipboard_enabled && a.show_player && !a.receive && !a.sharing_setup);
        assert_eq!(a.name, "我的电脑");
        assert_eq!(a.appearance, 2);
        assert!(!p.join("wdrop08.local.json").exists())
    }
    #[test]
    fn pointer_mode_does_not_change_legacy_hid_unprompted() {
        let mut p: Prefs = serde_json::from_str("{}").unwrap();
        assert!(!p.absolute_pointer);
        p.absolute_pointer = true;
        let next: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(next.absolute_pointer && next.id == p.id && !next.receive);
    }
    #[test]
    fn ui_language_roundtrip() {
        use crate::i18n::Language;
        for json in [r#"{}"#, r#"{"Language":"xx"}"#] {
            let old: Prefs = serde_json::from_str(json).unwrap();
            assert_eq!(old.language, Language::System);
        }
        for lang in [Language::Zh, Language::En, Language::System] {
            let old = Prefs {
                language: lang,
                ..Prefs::default()
            };
            let new: Prefs = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
            assert_eq!(new.language, lang);
            assert_eq!(new.id, old.id);
            assert!(!new.experimental_iphone_control);
        }
    }
    #[test]
    fn device_label() {
        assert!(!valid_name("  "));
        assert!(!valid_name("abc\r\n"));
        assert!(valid_name("书房 wdrop"))
    }
}
