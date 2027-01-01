//! Windows: the registry, `%APPDATA%`, and the tools in System32.

use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

use winreg::{enums::*, types::FromRegValue, RegKey};

use super::env_dir;
use crate::fonts::Font;

/// The project file inside a CapCut project folder.
pub const DRAFT_FILE: &str = "draft_content.json";
/// Versions of CapCut for Windows this app has actually been tested against.
pub const TESTED_CAPCUT: &[&str] = &["9.6"];
/// Where the API key is kept, as people know it.
pub const KEY_STORE: &str = "Windows Credential Manager";
pub const CLOSE_CAPCUT: &str = "Close it completely (check the tray icon), then try again.";
/// Characters that cannot be in a file or folder name.
pub const NAME_FORBIDDEN: &str = r#"\/:*?"<>|"#;
/// Windows drops a dot or space at the end of a folder name.
pub const NAME_MAY_END_WITH_DOT: bool = false;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FONTS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";

/// Windows treats these names as devices, even with an extension (`CON.mov`). Opening one can
/// block forever, so a media path containing one is refused.
const RESERVED_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

fn system_root() -> PathBuf {
    std::env::var_os("SYSTEMROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// The folder that holds the settings folder: %APPDATA%
pub fn settings_base() -> Result<PathBuf, String> {
    env_dir("APPDATA")
}

/// Transcript cache: %LOCALAPPDATA%\Singlish Caption Studio Data\cache. It sits next to the
/// install folder, never inside it.
pub fn cache_dir(app_name: &str) -> Result<PathBuf, String> {
    Ok(env_dir("LOCALAPPDATA")?
        .join(format!("{app_name} Data"))
        .join("cache"))
}

/// CapCut's "User Data" folder.
pub fn capcut_user_data() -> Result<PathBuf, String> {
    Ok(env_dir("LOCALAPPDATA")?.join("CapCut").join("User Data"))
}

/// Windows keeps the real Documents location (it may be moved to OneDrive) in the registry.
pub fn documents_dir() -> Option<PathBuf> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
        .ok()
        .and_then(|k| k.get_value::<String, _>("Personal").ok())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|p| PathBuf::from(p).join("Documents"))
                .filter(|p| p.is_dir())
        })
}

pub fn parse_appver(xml: &str) -> Option<String> {
    let rest = xml.split("appver value=\"").nth(1)?;
    rest.split('"').next().map(str::to_string)
}

/// The installed CapCut version, exactly as the file says it. The caller checks the text.
pub fn capcut_version() -> Option<String> {
    let file = env_dir("LOCALAPPDATA")
        .ok()?
        .join("CapCut")
        .join("Apps")
        .join("ProductInfo.xml");
    parse_appver(&crate::store::read_limited(&file)?)
}

pub fn capcut_running() -> bool {
    Command::new(system_root().join("System32").join("tasklist.exe"))
        .args(["/FI", "IMAGENAME eq CapCut.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("CapCut.exe"))
        .unwrap_or(false)
}

/// Only a plain path on a drive letter. Network paths (\\server\share) are refused without being
/// touched, because merely opening one makes Windows send the user's login hash to that server.
pub fn is_plain_local_path(path: &str) -> bool {
    let b = path.as_bytes();
    let drive = b.len() > 2
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'/' || b[2] == b'\\');
    let device = path.split(['/', '\\']).any(|part| {
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_lowercase();
        RESERVED_NAMES.contains(&stem.as_str())
    });
    drive && !device
}

pub fn open_url(url: &str) -> std::io::Result<()> {
    Command::new(system_root().join("System32").join("rundll32.exe"))
        .args(["url.dll,FileProtocolHandler", url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
}

/// Show a file in Explorer.
pub fn reveal(file: &Path) -> std::io::Result<()> {
    Command::new(system_root().join("explorer.exe"))
        // File names cannot contain quotes, so quoting the whole path is safe.
        .raw_arg(format!("/select,\"{}\"", file.display()))
        .spawn()
        .map(|_| ())
}

fn strip_type_suffix(name: &str) -> String {
    match name.rfind(" (") {
        Some(i) if name.ends_with(')') => name[..i].trim().to_string(),
        _ => name.trim().to_string(),
    }
}

/// Installed fonts, read from the registry (no shelling out). Fonts for all users come first.
pub fn font_files() -> Vec<Font> {
    let fonts_dir = system_root().join("Fonts");
    let mut out = Vec::new();
    for hive in [
        RegKey::predef(HKEY_LOCAL_MACHINE),
        RegKey::predef(HKEY_CURRENT_USER),
    ] {
        let Ok(key) = hive.open_subkey(FONTS_KEY) else {
            continue;
        };
        for (name, value) in key.enum_values().filter_map(Result::ok) {
            let Ok(file) = String::from_reg_value(&value) else {
                continue;
            };
            let path = PathBuf::from(&file);
            let path = if path.is_absolute() {
                path
            } else {
                fonts_dir.join(path)
            };
            out.extend(Font::new(strip_type_suffix(&name), &path));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_registry_suffix() {
        assert_eq!(strip_type_suffix("Arial Black (TrueType)"), "Arial Black");
        assert_eq!(
            strip_type_suffix("Cambria & Cambria Math (TrueType)"),
            "Cambria & Cambria Math"
        );
        assert_eq!(strip_type_suffix("Plain"), "Plain");
    }

    #[test]
    fn parses_capcut_version() {
        let xml = r#"<packet><appver value="9.6.0" /><full_appver value="9.6.0.4097" /></packet>"#;
        assert_eq!(parse_appver(xml).as_deref(), Some("9.6.0"));
        assert_eq!(parse_appver("<x/>"), None);
    }

    #[test]
    fn only_paths_on_a_drive_are_local() {
        for ok in [
            "C:/v/a.mov",
            "D:\\clips\\take 1.MP4",
            "c:/x/y/z.wav",
            "C:/clips/console.mov",
            "C:/clips/confusion.mp4",
            "C:/x/aux1.mov",
        ] {
            assert!(is_plain_local_path(ok), "should accept {ok}");
        }
        for bad in [
            "\\\\server\\share\\a.mov",
            "//server/share/a.mov",
            "\\\\?\\C:\\a.mov",
            "/v/a.mov",
            "C:/con.mov",
            "C:/clips/NUL.mp4",
            "D:\\x\\com1.wav",
            "C:/x/lpt9.mov",
            "C:/x/aux .mov",
        ] {
            assert!(!is_plain_local_path(bad), "should reject {bad}");
        }
    }
}
