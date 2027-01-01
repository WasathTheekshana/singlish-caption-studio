//! Everything that differs between Windows and macOS: where things are stored, how CapCut names
//! its files, which fonts are installed, and how to open a link or show a file. The rest of the
//! app is the same on both, and calls the functions here without knowing which one it runs on.
//!
//! Both files offer the same set of names, so a missing one is a compile error.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("Singlish Caption Studio runs on Windows and macOS only, like CapCut.");

fn env_dir(var: &str) -> Result<std::path::PathBuf, String> {
    std::env::var_os(var)
        .map(std::path::PathBuf::from)
        .ok_or_else(|| format!("{var} is not set."))
}
