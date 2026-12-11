//! Region themes for every panel. Built-in themes live in `data/themes.json`; players may add
//! more as single-theme JSON files in `<data>/themes/`. Scenery is described as simple pixel
//! layers on a 600 × 120 header canvas, so drawing stays in GDI with no image decoding.

use serde::{Deserialize, Deserializer};
use std::{fs, io, path::Path};

pub(crate) const DEFAULT: &str = "viridian_forest";
pub(crate) const HEADER_W: i32 = 600;
pub(crate) const HEADER_H: i32 = 120;
const MAX_THEMES: usize = 32;
const MAX_BYTES: u64 = 64 * 1024;

/// `0xRRGGBB`, parsed from `"#rrggbb"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Color(pub u32);

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        text.strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Color)
            .ok_or_else(|| serde::de::Error::custom(format!("颜色应写成 #rrggbb：{text}")))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Palette {
    /// Window background.
    pub paper: Color,
    /// Raised cards on the paper.
    pub card: Color,
    pub ink: Color,
    pub muted: Color,
    /// Primary buttons, active tab, highlights.
    pub accent: Color,
    pub accent_ink: Color,
    /// Secondary buttons and note backgrounds.
    pub soft: Color,
    pub line: Color,
    /// Pixel frame outline around cards and buttons.
    pub frame: Color,
    pub header_text: Color,
    pub header_muted: Color,
    /// Small gold details: progress marks, badges, stars.
    pub gold: Color,
    /// Satiety, energy, cleanliness, mood.
    pub bars: [Color; 4],
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Room {
    pub wall: Color,
    pub trim: Color,
    pub floor: Color,
    pub floor_line: Color,
    pub rug: Color,
    pub wood: Color,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Celestial {
    pub x: i32,
    pub y: i32,
    pub r: i32,
    pub color: Color,
    #[serde(default)]
    pub crescent: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Layer {
    /// Filled polygon: hills, mountains, islands, sand.
    Polygon { color: Color, points: Vec<[i32; 2]> },
    /// Conifers as stacked triangles: `[x, base_y, height]`.
    Pines { color: Color, at: Vec<[i32; 3]> },
    /// Round canopy trees: `[x, base_y, radius]`.
    Trees {
        color: Color,
        trunk: Color,
        at: Vec<[i32; 3]>,
    },
    /// Palm trees: `[x, base_y, height]`.
    Palms {
        color: Color,
        trunk: Color,
        at: Vec<[i32; 3]>,
    },
    /// Square dots: stars, flowers, snow, sun flecks. `[x, y]`.
    Dots {
        color: Color,
        size: i32,
        at: Vec<[i32; 2]>,
    },
    /// Horizontal band such as water.
    Band { color: Color, y: i32, h: i32 },
    /// Short dashes across a band, for waves or ripples.
    Waves { color: Color, y: i32, step: i32 },
    /// Soft clouds: `[x, y, width]`.
    Clouds { color: Color, at: Vec<[i32; 3]> },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Theme {
    pub id: String,
    pub name: String,
    /// Region and generation, e.g. "关都 · 第一世代".
    pub region: String,
    pub palette: Palette,
    /// Sky colours from top to bottom, drawn as pixel bands.
    pub sky: Vec<Color>,
    #[serde(default)]
    pub celestial: Option<Celestial>,
    #[serde(default)]
    pub layers: Vec<Layer>,
    pub room: Room,
}

impl Theme {
    fn validate(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self.id.len() <= 32
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !id_ok {
            return Err(format!("主题 ID 无效：{}", self.id));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 16 {
            return Err("主题名称应为 1–16 个字符".into());
        }
        if self.region.chars().count() > 24 {
            return Err("地区说明最长 24 个字符".into());
        }
        if self.sky.is_empty() || self.sky.len() > 8 || self.layers.len() > 48 {
            return Err("天空需 1–8 种颜色，图层最多 48 个".into());
        }
        let coord = |v: i32| (-200..=800).contains(&v);
        for layer in &self.layers {
            let ok = match layer {
                Layer::Polygon { points, .. } => {
                    (3..=64).contains(&points.len()) && points.iter().flatten().all(|v| coord(*v))
                }
                Layer::Pines { at, .. }
                | Layer::Trees { at, .. }
                | Layer::Palms { at, .. }
                | Layer::Clouds { at, .. } => {
                    at.len() <= 64 && at.iter().flatten().all(|v| coord(*v))
                }
                Layer::Dots { at, size, .. } => {
                    at.len() <= 128
                        && (1..=8).contains(size)
                        && at.iter().flatten().all(|v| coord(*v))
                }
                Layer::Band { y, h, .. } => coord(*y) && (1..=HEADER_H).contains(h),
                Layer::Waves { y, step, .. } => coord(*y) && (4..=100).contains(step),
            };
            if !ok {
                return Err("图层坐标或数量超出范围".into());
            }
        }
        if self
            .celestial
            .as_ref()
            .is_some_and(|c| !(2..=60).contains(&c.r) || !coord(c.x) || !coord(c.y))
        {
            return Err("日月的位置或半径超出范围".into());
        }
        Ok(())
    }
}

pub(crate) struct Themes {
    pub list: Vec<Theme>,
}

impl Themes {
    pub fn builtin() -> Self {
        let list: Vec<Theme> = serde_json::from_str(include_str!("../data/themes.json"))
            .expect("valid built-in themes");
        debug_assert!(list.iter().all(|t| t.validate().is_ok()));
        Self { list }
    }

    /// Built-ins plus valid user themes. Broken files are reported and skipped.
    pub fn with_user(dir: &Path) -> (Self, Vec<String>) {
        let mut themes = Self::builtin();
        let mut warnings = Vec::new();
        let mut paths = match fs::read_dir(dir) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .collect::<Vec<_>>(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (themes, warnings),
            Err(e) => return (themes, vec![format!("{}: {e}", dir.display())]),
        };
        paths.sort();
        for path in paths
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
        {
            let result = (|| -> Result<Theme, String> {
                if fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX_BYTES {
                    return Err("主题文件超过 64 KiB".into());
                }
                let bytes = fs::read(&path).map_err(|e| e.to_string())?;
                let theme: Theme = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                theme.validate()?;
                if themes.list.iter().any(|t| t.id == theme.id) {
                    return Err(format!("主题 ID 重复：{}", theme.id));
                }
                if themes.list.len() >= MAX_THEMES {
                    return Err("主题数量已达上限".into());
                }
                Ok(theme)
            })();
            match result {
                Ok(theme) => themes.list.push(theme),
                Err(e) => warnings.push(format!("主题未加载 {}：{e}", path.display())),
            }
        }
        (themes, warnings)
    }

    pub fn get(&self, id: &str) -> &Theme {
        self.list
            .iter()
            .find(|t| t.id == id)
            .or_else(|| self.list.iter().find(|t| t.id == DEFAULT))
            .unwrap_or(&self.list[0])
    }

    pub fn next(&self, id: &str) -> &Theme {
        let index = self.list.iter().position(|t| t.id == id).unwrap_or(0);
        &self.list[(index + 1) % self.list.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_regions_are_valid_and_distinct() {
        let themes = Themes::builtin();
        assert!(themes.list.len() >= 4);
        for theme in &themes.list {
            theme.validate().unwrap();
        }
        assert_eq!(themes.get("missing").id, DEFAULT);
        assert_ne!(themes.next(DEFAULT).id, DEFAULT);
        let mut ids: Vec<_> = themes.list.iter().map(|t| &t.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), themes.list.len());
    }

    #[test]
    fn user_themes_extend_the_list_and_bad_files_are_reported() {
        let temp = crate::regression::Temp::new();
        let builtin = include_str!("../data/themes.json");
        let mut first: serde_json::Value =
            serde_json::from_str::<serde_json::Value>(builtin).unwrap()[0].clone();
        first["id"] = "johto_route".into();
        first["name"] = "城都道路".into();
        fs::write(temp.0.join("a.json"), first.to_string()).unwrap();
        fs::write(temp.0.join("b.json"), r##"{"id":"Bad ID"}"##).unwrap();
        first["palette"]["ink"] = "red".into();
        first["id"] = "broken".into();
        fs::write(temp.0.join("c.json"), first.to_string()).unwrap();
        let (themes, warnings) = Themes::with_user(&temp.0);
        assert_eq!(themes.get("johto_route").name, "城都道路");
        assert_eq!(themes.list.len(), Themes::builtin().list.len() + 1);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }
}
