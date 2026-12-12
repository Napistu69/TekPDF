//! Settings, stored as settings.json in TekPDF's own app-data folder. Field names match
//! src/lib/types.ts. Unknown or broken values fall back to the defaults.
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::files::atomic_write;

pub const THEMES: [&str; 3] = ["ember", "jungle", "custom"];
pub const ZOOMS: [&str; 3] = ["fit-width", "fit-page", "100"];
pub const LAYOUTS: [&str; 3] = ["continuous", "single", "spread"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Custom {
    pub text: Option<String>,
    pub accent: Option<String>,
    pub background: Option<String>,
    pub button: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub custom: Custom,
    pub font_family: String,
    pub font_size: u32,
    pub default_zoom: String,
    pub layout: String,
    pub reading_mode: String,
    /// Name written into new comments (blank = none).
    pub author_name: String,
    pub remember_recent: bool,
    pub show_sidebar: bool,
    /// Off by default. When on, About shows a button that opens the GitHub releases page in
    /// your browser. TekPDF itself never connects to the internet.
    pub update_check: bool,
    pub recent: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "ember".into(),
            custom: Custom::default(),
            font_family: "Segoe UI".into(),
            font_size: 14,
            default_zoom: "fit-width".into(),
            layout: "continuous".into(),
            reading_mode: "normal".into(),
            author_name: String::new(),
            remember_recent: true,
            show_sidebar: true,
            update_check: false,
            recent: vec![],
        }
    }
}

fn hex_colour(v: &Option<String>) -> Option<String> {
    v.as_ref().filter(|s| s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())).map(|s| s.to_ascii_lowercase())
}

fn one_of(v: &str, allowed: &[&str], d: &str) -> String {
    let t = v.trim().to_ascii_lowercase();
    if allowed.contains(&t.as_str()) { t } else { d.into() }
}

impl Settings {
    /// Same rules as normalizeSettings() in src/lib/theme.ts.
    pub fn normalized(mut self) -> Settings {
        let d = Settings::default();
        let t = self.theme.trim().to_ascii_lowercase();
        self.theme = if t == "tektribe ember" { "ember".into() } else { one_of(&t, &THEMES, &d.theme) };
        self.font_size = if (11..=24).contains(&self.font_size) { self.font_size } else { d.font_size };
        self.default_zoom = one_of(&self.default_zoom, &ZOOMS, &d.default_zoom);
        self.layout = one_of(&self.layout, &LAYOUTS, &d.layout);
        self.reading_mode = one_of(&self.reading_mode, &crate::reading::MODES, &d.reading_mode);
        self.author_name = self.author_name.trim().chars().take(60).collect();
        self.custom = Custom { text: hex_colour(&self.custom.text), accent: hex_colour(&self.custom.accent), background: hex_colour(&self.custom.background), button: hex_colour(&self.custom.button) };
        if !self.remember_recent {
            self.recent.clear();
        }
        self.recent.retain(|r| !r.is_empty());
        self.recent.truncate(12);
        self
    }

    pub fn load(p: &Path) -> Settings {
        std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Settings>(&s).ok()).unwrap_or_default().normalized()
    }

    pub fn save(&self, p: &Path) -> Result<(), String> {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        atomic_write(p, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?.as_bytes())
    }
}

/// "Clear all local data": settings, recent files and the signature library.
pub fn clear_all(data_dir: &Path) -> Result<(), String> {
    for f in ["settings.json"] {
        let p = data_dir.join(f);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
    }
    crate::signatures::Library::new(&data_dir.join("signatures")).clear()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_ember_with_update_check_off() {
        let s = Settings::default();
        assert_eq!(s.theme, "ember");
        assert!(!s.update_check);
        let j = serde_json::to_value(&s).unwrap();
        for k in ["theme", "custom", "fontFamily", "fontSize", "defaultZoom", "layout", "readingMode", "authorName", "rememberRecent", "showSidebar", "updateCheck", "recent"] {
            assert!(j.get(k).is_some(), "missing {k} (must match src/lib/types.ts)");
        }
    }

    #[test]
    fn odd_values_are_normalised() {
        let s: Settings = serde_json::from_str(r##"{"theme":"TekTribe Ember","fontSize":400,"layout":"zigzag","readingMode":"Dark","custom":{"text":"#FFFFFF","accent":"green"},"rememberRecent":false,"recent":["a.pdf"]}"##).unwrap();
        let s = s.normalized();
        assert_eq!(s.theme, "ember");
        assert_eq!(s.font_size, 14);
        assert_eq!(s.layout, "continuous");
        assert_eq!(s.reading_mode, "dark");
        assert_eq!(s.custom.text.as_deref(), Some("#ffffff"));
        assert_eq!(s.custom.accent, None);
        assert!(s.recent.is_empty());
        let j: Settings = serde_json::from_str(r#"{"theme":"jungle"}"#).unwrap();
        assert_eq!(j.normalized().theme, "jungle");
    }

    #[test]
    fn save_load_and_clear_all() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let mut s = Settings::default();
        s.theme = "jungle".into();
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        std::fs::write(&p, "{broken").unwrap();
        assert_eq!(Settings::load(&p), Settings::default());
        let lib = crate::signatures::Library::new(&d.path().join("signatures"));
        lib.add("x", "draw", &crate::fixtures::signature_png(8, 8)).unwrap();
        clear_all(d.path()).unwrap();
        assert!(!p.exists() && lib.list().is_empty());
    }
}
