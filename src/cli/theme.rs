//! # theme — Live Skin Engine & Calm Mode (inspired by `hellosverre/claude-skins`)
//!
//! Ships 11 curated palettes (with `arh-noir` as the signature obsidian + coral-pink default),
//! global (`<ARH_HOME>/theme.json`) and per-project (`<workdir>/.arh/theme.json`) persistence,
//! custom AI-designed JSON skin support (`<ARH_HOME>/themes/<name>.json`), and Calm Mode.
use ratatui::style::Color;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn color(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePalette {
    pub name: String,
    pub bg: Rgb,
    pub surface: Rgb,
    pub border: Rgb,
    pub fg: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub accent_fg: Rgb,
    pub secondary: Rgb,
    pub success: Rgb,
    pub warning: Rgb,
    pub error: Rgb,
    pub diff_add: Rgb,
    pub diff_del: Rgb,
    pub code_kw: Rgb,
    pub code_str: Rgb,
    pub code_num: Rgb,
    pub code_comment: Rgb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePrefs {
    pub skin: String,
    #[serde(default)]
    pub calm_mode: bool,
}

impl Default for ThemePrefs {
    fn default() -> Self {
        Self {
            skin: "arh-noir".into(),
            calm_mode: false,
        }
    }
}

/// All 11 built-in developer themes.
pub fn builtin_themes() -> Vec<ThemePalette> {
    vec![
        ThemePalette {
            name: "arh-noir".into(),
            bg: Rgb(14, 16, 20),
            surface: Rgb(23, 26, 33),
            border: Rgb(44, 49, 61),
            fg: Rgb(238, 241, 246),
            muted: Rgb(127, 135, 152),
            accent: Rgb(255, 92, 138),
            accent_fg: Rgb(14, 16, 20),
            secondary: Rgb(192, 132, 252),
            success: Rgb(74, 222, 128),
            warning: Rgb(251, 191, 36),
            error: Rgb(248, 113, 113),
            diff_add: Rgb(74, 222, 128),
            diff_del: Rgb(248, 113, 113),
            code_kw: Rgb(192, 132, 252),
            code_str: Rgb(74, 222, 128),
            code_num: Rgb(251, 191, 36),
            code_comment: Rgb(110, 118, 135),
        },
        ThemePalette {
            name: "tokyo-night".into(),
            bg: Rgb(26, 27, 38),
            surface: Rgb(36, 40, 59),
            border: Rgb(59, 66, 97),
            fg: Rgb(192, 202, 245),
            muted: Rgb(86, 95, 137),
            accent: Rgb(122, 162, 247),
            accent_fg: Rgb(26, 27, 38),
            secondary: Rgb(187, 154, 247),
            success: Rgb(158, 206, 106),
            warning: Rgb(224, 175, 104),
            error: Rgb(247, 118, 142),
            diff_add: Rgb(158, 206, 106),
            diff_del: Rgb(247, 118, 142),
            code_kw: Rgb(187, 154, 247),
            code_str: Rgb(158, 206, 106),
            code_num: Rgb(255, 158, 100),
            code_comment: Rgb(86, 95, 137),
        },
        ThemePalette {
            name: "catppuccin".into(),
            bg: Rgb(30, 30, 46),
            surface: Rgb(40, 40, 61),
            border: Rgb(69, 71, 90),
            fg: Rgb(205, 214, 244),
            muted: Rgb(127, 132, 156),
            accent: Rgb(245, 194, 231),
            accent_fg: Rgb(30, 30, 46),
            secondary: Rgb(203, 166, 247),
            success: Rgb(166, 227, 161),
            warning: Rgb(249, 226, 175),
            error: Rgb(243, 139, 168),
            diff_add: Rgb(166, 227, 161),
            diff_del: Rgb(243, 139, 168),
            code_kw: Rgb(203, 166, 247),
            code_str: Rgb(166, 227, 161),
            code_num: Rgb(250, 179, 135),
            code_comment: Rgb(127, 132, 156),
        },
        ThemePalette {
            name: "dracula".into(),
            bg: Rgb(33, 34, 44),
            surface: Rgb(40, 42, 54),
            border: Rgb(68, 71, 90),
            fg: Rgb(248, 248, 242),
            muted: Rgb(98, 114, 164),
            accent: Rgb(189, 147, 249),
            accent_fg: Rgb(33, 34, 44),
            secondary: Rgb(255, 121, 198),
            success: Rgb(80, 250, 123),
            warning: Rgb(241, 250, 140),
            error: Rgb(255, 85, 85),
            diff_add: Rgb(80, 250, 123),
            diff_del: Rgb(255, 85, 85),
            code_kw: Rgb(255, 121, 198),
            code_str: Rgb(241, 250, 140),
            code_num: Rgb(189, 147, 249),
            code_comment: Rgb(98, 114, 164),
        },
        ThemePalette {
            name: "noir".into(),
            bg: Rgb(7, 7, 9),
            surface: Rgb(18, 18, 22),
            border: Rgb(42, 42, 49),
            fg: Rgb(244, 244, 246),
            muted: Rgb(113, 113, 122),
            accent: Rgb(228, 228, 231),
            accent_fg: Rgb(7, 7, 9),
            secondary: Rgb(161, 161, 170),
            success: Rgb(74, 222, 128),
            warning: Rgb(250, 204, 21),
            error: Rgb(248, 113, 113),
            diff_add: Rgb(74, 222, 128),
            diff_del: Rgb(248, 113, 113),
            code_kw: Rgb(212, 212, 216),
            code_str: Rgb(163, 230, 53),
            code_num: Rgb(250, 204, 21),
            code_comment: Rgb(113, 113, 122),
        },
        ThemePalette {
            name: "nord".into(),
            bg: Rgb(46, 52, 64),
            surface: Rgb(59, 66, 82),
            border: Rgb(76, 86, 106),
            fg: Rgb(236, 239, 244),
            muted: Rgb(129, 161, 193),
            accent: Rgb(136, 192, 208),
            accent_fg: Rgb(46, 52, 64),
            secondary: Rgb(180, 142, 173),
            success: Rgb(163, 190, 140),
            warning: Rgb(235, 203, 139),
            error: Rgb(191, 97, 106),
            diff_add: Rgb(163, 190, 140),
            diff_del: Rgb(191, 97, 106),
            code_kw: Rgb(129, 161, 193),
            code_str: Rgb(163, 190, 140),
            code_num: Rgb(180, 142, 173),
            code_comment: Rgb(97, 110, 136),
        },
        ThemePalette {
            name: "gruvbox".into(),
            bg: Rgb(29, 32, 33),
            surface: Rgb(40, 40, 40),
            border: Rgb(80, 73, 69),
            fg: Rgb(235, 219, 178),
            muted: Rgb(146, 131, 116),
            accent: Rgb(254, 128, 25),
            accent_fg: Rgb(29, 32, 33),
            secondary: Rgb(211, 134, 155),
            success: Rgb(184, 187, 38),
            warning: Rgb(250, 189, 47),
            error: Rgb(251, 73, 52),
            diff_add: Rgb(184, 187, 38),
            diff_del: Rgb(251, 73, 52),
            code_kw: Rgb(251, 73, 52),
            code_str: Rgb(184, 187, 38),
            code_num: Rgb(211, 134, 155),
            code_comment: Rgb(146, 131, 116),
        },
        ThemePalette {
            name: "rose-pine".into(),
            bg: Rgb(25, 23, 36),
            surface: Rgb(31, 29, 46),
            border: Rgb(64, 61, 82),
            fg: Rgb(224, 222, 244),
            muted: Rgb(144, 140, 170),
            accent: Rgb(235, 188, 186),
            accent_fg: Rgb(25, 23, 36),
            secondary: Rgb(196, 167, 231),
            success: Rgb(156, 207, 216),
            warning: Rgb(246, 193, 119),
            error: Rgb(235, 111, 146),
            diff_add: Rgb(156, 207, 216),
            diff_del: Rgb(235, 111, 146),
            code_kw: Rgb(196, 167, 231),
            code_str: Rgb(246, 193, 119),
            code_num: Rgb(235, 188, 186),
            code_comment: Rgb(110, 106, 134),
        },
        ThemePalette {
            name: "solarized".into(),
            bg: Rgb(0, 43, 54),
            surface: Rgb(7, 54, 66),
            border: Rgb(88, 110, 117),
            fg: Rgb(238, 232, 213),
            muted: Rgb(131, 148, 150),
            accent: Rgb(42, 161, 152),
            accent_fg: Rgb(0, 43, 54),
            secondary: Rgb(108, 113, 196),
            success: Rgb(133, 153, 0),
            warning: Rgb(181, 137, 0),
            error: Rgb(220, 50, 47),
            diff_add: Rgb(133, 153, 0),
            diff_del: Rgb(220, 50, 47),
            code_kw: Rgb(133, 153, 0),
            code_str: Rgb(42, 161, 152),
            code_num: Rgb(211, 54, 130),
            code_comment: Rgb(88, 110, 117),
        },
        ThemePalette {
            name: "amber-crt".into(),
            bg: Rgb(16, 12, 5),
            surface: Rgb(27, 20, 8),
            border: Rgb(77, 55, 18),
            fg: Rgb(255, 190, 85),
            muted: Rgb(168, 121, 44),
            accent: Rgb(255, 176, 0),
            accent_fg: Rgb(16, 12, 5),
            secondary: Rgb(255, 213, 128),
            success: Rgb(212, 255, 102),
            warning: Rgb(255, 176, 0),
            error: Rgb(255, 92, 51),
            diff_add: Rgb(212, 255, 102),
            diff_del: Rgb(255, 92, 51),
            code_kw: Rgb(255, 213, 128),
            code_str: Rgb(212, 255, 102),
            code_num: Rgb(255, 176, 0),
            code_comment: Rgb(138, 99, 36),
        },
        ThemePalette {
            name: "monochrome".into(),
            bg: Rgb(17, 17, 17),
            surface: Rgb(27, 27, 27),
            border: Rgb(56, 56, 56),
            fg: Rgb(229, 229, 229),
            muted: Rgb(138, 138, 138),
            accent: Rgb(255, 255, 255),
            accent_fg: Rgb(17, 17, 17),
            secondary: Rgb(204, 204, 204),
            success: Rgb(212, 212, 212),
            warning: Rgb(189, 189, 189),
            error: Rgb(153, 153, 153),
            diff_add: Rgb(229, 229, 229),
            diff_del: Rgb(140, 140, 140),
            code_kw: Rgb(255, 255, 255),
            code_str: Rgb(200, 200, 200),
            code_num: Rgb(220, 220, 220),
            code_comment: Rgb(115, 115, 115),
        },
    ]
}

/// Load all built-in themes plus any user/AI-created custom JSON themes under `<data_dir>/themes/`.
pub fn all_themes(data_dir: &Path) -> Vec<ThemePalette> {
    let mut list = builtin_themes();
    let custom_dir = data_dir.join("themes");
    if let Ok(rd) = std::fs::read_dir(&custom_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("json") {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(t) = serde_json::from_str::<ThemePalette>(&raw) {
                        if let Some(slot) = list.iter_mut().find(|x| x.name == t.name) {
                            *slot = t;
                        } else {
                            list.push(t);
                        }
                    }
                }
            }
        }
    }
    list
}

pub fn find_theme(data_dir: &Path, name: &str) -> ThemePalette {
    let list = all_themes(data_dir);
    // Old saved prefs used the pre-rename name of the default skin.
    let name = if name.eq_ignore_ascii_case("musaid-noir") { "arh-noir" } else { name };
    list.iter()
        .find(|t| t.name.eq_ignore_ascii_case(name))
        .cloned()
        .unwrap_or_else(|| list.into_iter().next().unwrap())
}

/// Load active `ThemePrefs`: per-project `<workdir>/.arh/theme.json` overrides global `<data_dir>/theme.json`.
pub fn load_prefs(data_dir: &Path, workdir: &Path) -> ThemePrefs {
    let proj = workdir.join(".arh").join("theme.json");
    if let Ok(raw) = std::fs::read_to_string(&proj) {
        if let Ok(p) = serde_json::from_str::<ThemePrefs>(&raw) {
            return p;
        }
    }
    let global = data_dir.join("theme.json");
    if let Ok(raw) = std::fs::read_to_string(&global) {
        if let Ok(p) = serde_json::from_str::<ThemePrefs>(&raw) {
            return p;
        }
    }
    ThemePrefs::default()
}

pub fn save_global_prefs(data_dir: &Path, prefs: &ThemePrefs) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join("theme.json");
    std::fs::write(&path, serde_json::to_string_pretty(prefs).unwrap())?;
    Ok(path)
}

pub fn pin_project_prefs(workdir: &Path, prefs: &ThemePrefs) -> std::io::Result<PathBuf> {
    let dir = workdir.join(".arh");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("theme.json");
    std::fs::write(&path, serde_json::to_string_pretty(prefs).unwrap())?;
    Ok(path)
}

pub fn save_custom_theme(data_dir: &Path, palette: &ThemePalette) -> std::io::Result<PathBuf> {
    let dir = data_dir.join("themes");
    std::fs::create_dir_all(&dir)?;
    let safe: String = palette
        .name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let path = dir.join(format!("{}.json", if safe.is_empty() { "custom" } else { &safe }));
    std::fs::write(&path, serde_json::to_string_pretty(palette).unwrap())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eleven_presets_load_and_project_pin_overrides_global() {
        let dir = std::env::temp_dir().join(format!("arh_theme_{}", arh::osar_core::new_id("t")));
        let data = dir.join("data");
        let wd = dir.join("proj");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&wd).unwrap();

        assert_eq!(builtin_themes().len(), 11);
        assert_eq!(find_theme(&data, "arh-noir").name, "arh-noir");
        assert_eq!(find_theme(&data, "tokyo-night").name, "tokyo-night");

        save_global_prefs(&data, &ThemePrefs { skin: "dracula".into(), calm_mode: false }).unwrap();
        assert_eq!(load_prefs(&data, &wd).skin, "dracula");

        pin_project_prefs(&wd, &ThemePrefs { skin: "amber-crt".into(), calm_mode: true }).unwrap();
        let loaded = load_prefs(&data, &wd);
        assert_eq!(loaded.skin, "amber-crt");
        assert!(loaded.calm_mode);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
