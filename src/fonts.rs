//! Installed fonts. Where they are listed depends on the system, see `platform`.

use std::{collections::HashSet, path::Path};

use crate::platform;

#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub name: String,
    /// Forward-slash path, as CapCut stores it.
    pub path: String,
    /// .ttc/.otc files hold several fonts; CapCut support for them is unverified.
    pub collection: bool,
    pub sizing: Sizing,
}

/// How CapCut turns a caption size into letters for one font. Plain on Windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizing {
    /// How large CapCut draws the font, compared with the same size on a web page. The preview
    /// uses it to show the sizes the captions will really have.
    pub drawn: f64,
    /// What a size is multiplied by in the project, to make up for a mistake in the font file.
    pub fix: f64,
}

impl Sizing {
    pub const PLAIN: Self = Self {
        drawn: 1.0,
        fix: 1.0,
    };

    /// CapCut for Mac makes the height from ascender to descender (the "typographic" ones in the
    /// font file) equal to the size. The descender should be below zero, but the Arial Black that
    /// comes with macOS has it above. CapCut then takes the font for half as tall as it is, and
    /// draws it twice as large as it should.
    #[cfg(any(target_os = "macos", test))]
    pub fn from_metrics(units_per_em: u16, ascender: i16, descender: i16) -> Self {
        let (em, up, down) = (
            f64::from(units_per_em),
            f64::from(ascender),
            f64::from(descender),
        );
        let (read, real) = (up - down, up + down.abs());
        if em <= 0.0 || up <= 0.0 || read <= 0.0 {
            return Self::PLAIN;
        }
        Self {
            drawn: em / real,
            fix: read / real,
        }
    }
}

impl Font {
    /// `Some(is_collection)` for a font file CapCut may be able to use.
    pub fn kind(path: &Path) -> Option<bool> {
        let ext = path.extension()?.to_string_lossy().to_lowercase();
        match ext.as_str() {
            "ttf" | "otf" => Some(false),
            "ttc" | "otc" => Some(true),
            _ => None,
        }
    }

    /// `None` when the file is not a usable font or the name is not fit to show.
    pub fn new(name: String, path: &Path) -> Option<Self> {
        let collection = Self::kind(path)?;
        if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
            return None;
        }
        let path = path.to_string_lossy();
        Some(Self {
            name,
            path: if cfg!(windows) {
                path.replace('\\', "/")
            } else {
                path.into_owned()
            },
            collection,
            sizing: Sizing::PLAIN,
        })
    }
}

/// Every installed font, sorted by name. When two share a name, the first one listed wins.
pub fn installed() -> Vec<Font> {
    let mut seen = HashSet::new();
    let mut out = platform::font_files();
    out.retain(|f| seen.insert(f.name.to_ascii_lowercase()));
    out.sort_by_key(|f| f.name.to_lowercase());
    out
}

pub fn find<'a>(fonts: &'a [Font], name: &str) -> Option<&'a Font> {
    fonts.iter().find(|f| f.name.eq_ignore_ascii_case(name))
}

/// First installed font from a preference list, else None.
pub fn first_available<'a>(fonts: &'a [Font], preferred: &[&str]) -> Option<&'a Font> {
    preferred.iter().find_map(|p| find(fonts, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_font_files_with_a_plain_name_are_kept() {
        let new = |n: &str, p: &str| Font::new(n.into(), Path::new(p));
        assert!(!new("A", "/f/a.TTF").unwrap().collection);
        assert!(new("A", "/f/a.ttc").unwrap().collection);
        assert!(new("A", "/f/a.fon").is_none());
        assert!(new("", "/f/a.ttf").is_none());
        assert!(new("a\nb", "/f/a.ttf").is_none());
        assert!(new(&"a".repeat(101), "/f/a.ttf").is_none());
    }

    #[test]
    fn sizes_follow_the_height_written_in_the_font() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.001;
        // AF Sigiri, Arial, and the Arial Black of macOS with its descender above zero.
        assert_eq!(Sizing::from_metrics(1000, 750, -250), Sizing::PLAIN);
        let arial = Sizing::from_metrics(2048, 1491, -431);
        assert!(near(arial.drawn, 1.0656) && arial.fix == 1.0);
        let black = Sizing::from_metrics(2048, 1466, 434);
        assert!(near(black.drawn, 1.0779) && near(black.fix, 0.5432));
        // Nothing usable in the font: leave the size alone.
        for (em, up, down) in [
            (0, 750, -250),
            (1000, 0, 0),
            (1000, 200, 200),
            (1000, -5, -9),
        ] {
            assert_eq!(Sizing::from_metrics(em, up, down), Sizing::PLAIN);
        }
    }

    #[test]
    fn lists_real_fonts_with_usable_paths() {
        let fonts = installed();
        assert!(fonts.len() > 10, "expected installed fonts");
        // Ships with both Windows and macOS.
        let arial = find(&fonts, "arial black").expect("Arial Black is installed");
        assert!(arial.path.ends_with(".ttf") && !arial.path.contains('\\') && !arial.collection);
        assert!(Path::new(&arial.path).is_file());
    }
}
