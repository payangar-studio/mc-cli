//! The machine directories of the binaries: configuration, cache and data.
//!
//! They come from the `directories` crate, which follows each platform's
//! conventions. `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and `XDG_DATA_HOME`, set
//! to an absolute path, take precedence on every platform: `directories`
//! already reads them on Linux, and elsewhere they let a test or a user move
//! these directories, which the platform's own locations do not allow.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use directories::BaseDirs;

use crate::error::{Error, Result};

/// The user's configuration directory.
pub fn config_dir() -> Result<PathBuf> {
    resolve("XDG_CONFIG_HOME", BaseDirs::config_dir)
}

/// The user's cache directory.
pub fn cache_dir() -> Result<PathBuf> {
    resolve("XDG_CACHE_HOME", BaseDirs::cache_dir)
}

/// The user's data directory.
pub fn data_dir() -> Result<PathBuf> {
    resolve("XDG_DATA_HOME", BaseDirs::data_dir)
}

fn resolve(var: &str, platform: fn(&BaseDirs) -> &Path) -> Result<PathBuf> {
    pick(var, std::env::var_os(var), || {
        BaseDirs::new().map(|dirs| platform(&dirs).to_owned())
    })
}

fn pick(
    var: &str,
    value: Option<OsString>,
    platform: impl FnOnce() -> Option<PathBuf>,
) -> Result<PathBuf> {
    if let Some(dir) = value.map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Ok(dir);
    }
    platform().ok_or_else(|| {
        Error::internal(
            "cannot find the user's home directory",
            format!("set {var} to an absolute directory"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absolute_variable_takes_precedence() {
        let dir = std::env::temp_dir().join("elsewhere");
        let picked = pick("XDG_TEST", Some(dir.clone().into()), || {
            Some(PathBuf::from("platform"))
        });
        assert_eq!(picked.unwrap(), dir);
    }

    #[test]
    fn a_relative_or_missing_variable_leaves_the_platform_directory() {
        let platform = || Some(PathBuf::from("platform"));
        assert_eq!(
            pick("XDG_TEST", Some("relative".into()), platform).unwrap(),
            PathBuf::from("platform")
        );
        assert_eq!(
            pick("XDG_TEST", None, platform).unwrap(),
            PathBuf::from("platform")
        );
    }

    #[test]
    fn no_home_is_an_error() {
        let err = pick("XDG_TEST", None, || None).unwrap_err();
        assert!(err.hint().contains("XDG_TEST"));
    }
}
