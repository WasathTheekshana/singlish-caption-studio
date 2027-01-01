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
    fn lists_real_fonts_with_usable_paths() {
        let fonts = installed();
        assert!(fonts.len() > 10, "expected installed fonts");
        // Ships with both Windows and macOS.
        let arial = find(&fonts, "arial black").expect("Arial Black is installed");
        assert!(arial.path.ends_with(".ttf") && !arial.path.contains('\\') && !arial.collection);
        assert!(Path::new(&arial.path).is_file());
    }
}
