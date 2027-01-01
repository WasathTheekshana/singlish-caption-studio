//! macOS: the Library and Movies folders, and the system's own `open` and `pgrep`.

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use ttf_parser::{name::Table, name_id, PlatformId};

use super::env_dir;
use crate::fonts::{Font, Sizing};

/// The project file inside a CapCut project folder. The content is the same as on Windows, but
/// CapCut for Mac gives it another name.
pub const DRAFT_FILE: &str = "draft_info.json";
/// Versions of CapCut for Mac this app has actually been tested against.
pub const TESTED_CAPCUT: &[&str] = &["10.0"];
/// Where the API key is kept, as people know it.
pub const KEY_STORE: &str = "the macOS Keychain";
pub const CLOSE_CAPCUT: &str = "Quit it completely (press Command+Q in CapCut), then try again.";
/// Characters that cannot be in a file or folder name. Finder shows a colon as a slash.
pub const NAME_FORBIDDEN: &str = r"\/:";
pub const NAME_MAY_END_WITH_DOT: bool = true;

/// How deep to look for fonts below a font folder. People sort theirs into folders.
const MAX_FONT_DEPTH: usize = 4;
const MAX_NAME_TABLE: usize = 1 << 20;

fn home() -> Result<PathBuf, String> {
    env_dir("HOME")
}

/// The folder that holds the settings folder: ~/Library/Application Support
pub fn settings_base() -> Result<PathBuf, String> {
    Ok(home()?.join("Library").join("Application Support"))
}

/// Transcript cache, inside the settings folder. Not ~/Library/Caches: macOS may empty that one
/// when the disk is full, and these transcripts were paid for.
pub fn cache_dir(app_name: &str) -> Result<PathBuf, String> {
    Ok(settings_base()?.join(app_name).join("cache"))
}

/// CapCut's "User Data" folder.
pub fn capcut_user_data() -> Result<PathBuf, String> {
    Ok(home()?.join("Movies").join("CapCut").join("User Data"))
}

pub fn documents_dir() -> Option<PathBuf> {
    home()
        .ok()
        .map(|h| h.join("Documents"))
        .filter(|p| p.is_dir())
}

/// The installed CapCut version, exactly as the app says it. The caller checks the text.
pub fn capcut_version() -> Option<String> {
    let mut places = vec![PathBuf::from("/Applications")];
    places.extend(home().ok().map(|h| h.join("Applications")));
    places.iter().find_map(|dir| {
        let info = plist::Value::from_file(dir.join("CapCut.app/Contents/Info.plist")).ok()?;
        let version = info
            .as_dictionary()?
            .get("CFBundleShortVersionString")?
            .as_string()?;
        Some(version.to_string())
    })
}

pub fn capcut_running() -> bool {
    Command::new("/usr/bin/pgrep")
        .args(["-x", "CapCut"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Only a plain absolute path. Opening something under /net or /Network can make macOS contact
/// a server named in the path, so those are refused without being touched.
pub fn is_plain_local_path(path: &str) -> bool {
    let mut parts = path.split('/');
    parts.next() == Some("")
        && parts.next().is_some_and(|first| {
            !first.is_empty() && !["net", "network"].contains(&first.to_lowercase().as_str())
        })
}

fn open(args: &[&std::ffi::OsStr]) -> std::io::Result<()> {
    let status = Command::new("/usr/bin/open").args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("open failed"))
    }
}

pub fn open_url(url: &str) -> std::io::Result<()> {
    open(&[url.as_ref()])
}

/// Show a file in Finder.
pub fn reveal(file: &Path) -> std::io::Result<()> {
    open(&["-R".as_ref(), file.as_os_str()])
}

/// Installed fonts, read from the font folders. The user's own come first, as in macOS itself.
/// CapCut is sandboxed, and these are the folders it may read fonts from.
pub fn font_files() -> Vec<Font> {
    let mut dirs: Vec<PathBuf> = home()
        .map(|h| h.join("Library/Fonts"))
        .into_iter()
        .collect();
    dirs.extend(["/Library/Fonts", "/System/Library/Fonts"].map(PathBuf::from));
    let mut out = Vec::new();
    for dir in dirs {
        collect_fonts(&dir, MAX_FONT_DEPTH, &mut out);
    }
    out
}

fn collect_fonts(dir: &Path, depth: usize, out: &mut Vec<Font>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            if depth > 1 {
                collect_fonts(&p, depth - 1, out);
            }
        } else if Font::kind(&p).is_some() {
            // Names starting with a dot belong to macOS and are hidden in every font menu.
            out.extend(
                read_fonts(&p)
                    .into_iter()
                    .filter(|(n, _)| !n.starts_with('.'))
                    .filter_map(|(n, sizing)| {
                        Some(Font {
                            sizing,
                            ..Font::new(n, &p)?
                        })
                    }),
            );
        }
    }
}

fn read_at(f: &mut File, at: u64, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0; len];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The full name ("Arial Black") and sizing of every font in a file. Reads only the few kilobytes
/// that hold them, since some font files are far over 100 MB and this runs often.
fn read_fonts(path: &Path) -> Vec<(String, Sizing)> {
    let Ok(mut f) = File::open(path) else {
        return Vec::new();
    };
    let Some(head) = read_at(&mut f, 0, 12) else {
        return Vec::new();
    };
    let offsets: Vec<u32> = if head.starts_with(b"ttcf") {
        let count = be32(&head, 8).unwrap_or(0).min(256) as usize;
        let list = read_at(&mut f, 12, count * 4).unwrap_or_default();
        (0..count).filter_map(|i| be32(&list, i * 4)).collect()
    } else {
        vec![0]
    };
    offsets
        .into_iter()
        .filter_map(|at| read_font(&mut f, u64::from(at)))
        .collect()
}

fn read_font(f: &mut File, at: u64) -> Option<(String, Sizing)> {
    let head = read_at(f, at, 12)?;
    let tables = usize::from(u16::from_be_bytes([head[4], head[5]]));
    let dir = read_at(f, at + 12, tables * 16)?;
    let name = full_name(f, &dir)?;
    Some((name, sizing(f, &dir).unwrap_or(Sizing::PLAIN)))
}

/// Where a table starts and how long it is, from the font's table directory.
fn table(dir: &[u8], tag: &[u8; 4]) -> Option<(u64, usize)> {
    let entry = dir.chunks_exact(16).find(|e| e.starts_with(tag))?;
    Some((u64::from(be32(entry, 8)?), be32(entry, 12)? as usize))
}

fn sizing(f: &mut File, dir: &[u8]) -> Option<Sizing> {
    // Places fixed by the font format: unitsPerEm, then sTypoAscender and sTypoDescender.
    let em = read_at(f, table(dir, b"head")?.0 + 18, 2)?;
    let typo = read_at(f, table(dir, b"OS/2")?.0 + 68, 4)?;
    Some(Sizing::from_metrics(
        u16::from_be_bytes([em[0], em[1]]),
        i16::from_be_bytes([typo[0], typo[1]]),
        i16::from_be_bytes([typo[2], typo[3]]),
    ))
}

fn full_name(f: &mut File, dir: &[u8]) -> Option<String> {
    let (start, len) = table(dir, b"name")?;
    if len > MAX_NAME_TABLE {
        return None;
    }
    let data = read_at(f, start, len)?;
    const ENGLISH_US: u16 = 0x0409;
    Table::parse(&data)?
        .names
        .into_iter()
        .filter(|n| n.name_id == name_id::FULL_NAME)
        .filter_map(|n| {
            let (rank, text) = match n.platform_id {
                PlatformId::Windows if n.language_id == ENGLISH_US => (0, n.to_string()?),
                // Old Apple names are Mac Roman, which is the same as ASCII for plain names.
                PlatformId::Macintosh if n.language_id == 0 && n.name.is_ascii() => {
                    (1, String::from_utf8(n.name.to_vec()).ok()?)
                }
                _ => (2, n.to_string()?),
            };
            Some((rank, text))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, text)| text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_absolute_paths_outside_network_folders_are_local() {
        for ok in [
            "/Users/me/Movies/a.mov",
            "/Volumes/SSD/take 1.MP4",
            "/Users/me/aux.mov",
            "/network-test/a.mov",
        ] {
            assert!(is_plain_local_path(ok), "should accept {ok}");
        }
        for bad in [
            "",
            "/",
            "a.mov",
            "~/a.mov",
            "//server/share/a.mov",
            "\\\\server\\share\\a.mov",
            "C:/v/a.mov",
            "smb://server/a.mov",
            "/net/evil.example/a.mov",
            "/NET/evil.example/a.mov",
            "/Network/Servers/x/a.mov",
        ] {
            assert!(!is_plain_local_path(bad), "should reject {bad:?}");
        }
    }

    #[test]
    fn collections_list_every_font_they_hold() {
        let names: Vec<String> = read_fonts(Path::new(
            "/System/Library/Fonts/Supplemental/Sinhala Sangam MN.ttc",
        ))
        .into_iter()
        .map(|(name, _)| name)
        .collect();
        assert!(
            names.contains(&"Sinhala Sangam MN".to_string()),
            "{names:?}"
        );
        assert!(names.len() >= 2, "{names:?}");
    }

    #[test]
    fn arial_black_is_brought_back_to_its_real_size() {
        let fonts = read_fonts(Path::new(
            "/System/Library/Fonts/Supplemental/Arial Black.ttf",
        ));
        let (name, sizing) = &fonts[0];
        assert_eq!(name, "Arial Black");
        // If Apple repairs the font, `fix` becomes 1 and the drawn size stays what it is.
        assert!((sizing.drawn - 1.078).abs() < 0.001, "{sizing:?}");
        assert!(sizing.fix == 1.0 || (sizing.fix - 0.543).abs() < 0.001);
    }

    #[test]
    fn damaged_font_files_give_no_names() {
        let p = std::env::temp_dir().join(format!("scs-font-{}.ttf", std::process::id()));
        for junk in [
            &b""[..],
            b"ttcf",
            b"ttcf\0\x01\0\0\xff\xff\xff\xff",
            &[0xff; 400],
        ] {
            fs::write(&p, junk).unwrap();
            assert!(read_fonts(&p).is_empty());
        }
        let _ = fs::remove_file(p);
    }
}
