//! Client preferences of `mod run --human`, the run a person plays to
//! validate the mod: the player name, the window, the memory and game
//! options, so that the client always starts the same way. Two levels, each
//! key of the project's taking over the user's:
//!
//! - the user's, the `[client]` table of the machine configuration
//!   (`<user config dir>/minecraft/config.toml`);
//! - the project's, `client.toml` at the repository root, versioned.
//!
//! ```toml
//! username = "Payangar"
//! memory = "6G"      # maximum heap of the client (-Xmx)
//! width = 1600
//! height = 900
//!
//! [options]          # written to options.txt, as a test profile's
//! guiScale = 3
//! ```
//!
//! Other runs, an agent's, ignore them: a human run has a run directory of
//! its own, emptied at its start.

use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};
use mc_core::model::{parse_toml, read_file};

/// The project's file, at the repository root.
pub const FILE: &str = "client.toml";
/// The table of the machine configuration.
const TABLE: &str = "client";
/// The player name when none is set: fixed, so that the player stays the
/// same from one run to the next, operator included.
pub const DEFAULT_USERNAME: &str = "Player";

/// The keys of the preferences.
const KEYS: [&str; 5] = ["username", "memory", "width", "height", "options"];
const KEYS_HINT: &str =
    "`username`, `memory`, `width`, `height` and an `[options]` table are allowed";

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientPrefs {
    /// The player name: 3 to 16 letters, digits or `_`.
    pub username: Option<String>,
    /// The client's maximum heap, as `-Xmx` takes it: `6G`, `4096M`.
    pub memory: Option<String>,
    /// The window size, in pixels.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Game options, written to `options.txt` as `<key>:<value>`.
    #[serde(default)]
    pub options: toml::Table,
}

impl ClientPrefs {
    /// The project's preferences; a missing file is none.
    pub fn load_project(root: &Path) -> Result<Self> {
        let path = root.join(FILE);
        if !path.is_file() {
            return Ok(Self::default());
        }
        let prefs: Self = parse_toml(
            &read_file(&path)?,
            FILE,
            &format!("fix the file: {KEYS_HINT}"),
        )?;
        prefs.check(FILE)?;
        Ok(prefs)
    }

    /// The user's preferences, the `[client]` table of the machine
    /// configuration at `path`; a missing file or table is none. The other
    /// tables of the file are not read. An unknown key is ignored with a
    /// warning: the binaries share the file, and another version of `mod`
    /// may know more keys.
    pub fn load_user(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let origin = format!("[{TABLE}] of {}", path.display());
        let hint = format!("fix the `[{TABLE}]` table: {KEYS_HINT}");
        let mut file: toml::Table =
            parse_toml(&read_file(path)?, &path.display().to_string(), &hint)?;
        let Some(client) = file.remove(TABLE) else {
            return Ok(Self::default());
        };
        let toml::Value::Table(mut client) = client else {
            return Err(Error::usage(
                format!("`{TABLE}` in {} is not a table", path.display()),
                format!("make it a `[{TABLE}]` table"),
            ));
        };
        client.retain(|key, _| {
            let known = KEYS.contains(&key);
            if !known {
                tracing::warn!("unknown key `{key}` in {origin}, ignored");
            }
            known
        });
        let prefs: Self = toml::Value::Table(client)
            .try_into()
            .map_err(|e: toml::de::Error| {
                Error::usage(format!("{origin} is invalid: {}", e.message()), hint)
            })?;
        prefs.check(&origin)?;
        Ok(prefs)
    }

    /// These preferences over `base`, key by key, game options included.
    pub fn over(self, base: Self) -> Self {
        let mut options = base.options;
        options.extend(self.options);
        Self {
            username: self.username.or(base.username),
            memory: self.memory.or(base.memory),
            width: self.width.or(base.width),
            height: self.height.or(base.height),
            options,
        }
    }

    /// The player name, [`DEFAULT_USERNAME`] when none is set.
    pub fn username(&self) -> &str {
        self.username.as_deref().unwrap_or(DEFAULT_USERNAME)
    }

    /// Checks the values of preferences read from `origin`.
    fn check(&self, origin: &str) -> Result<()> {
        if let Some(name) = &self.username {
            let valid = (3..=16).contains(&name.len())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                return Err(Error::usage(
                    format!("`username` of {origin} is not a valid player name: `{name}`"),
                    "use 3 to 16 letters, digits or `_`",
                ));
            }
        }
        if let Some(memory) = &self.memory {
            let digits = memory.trim_end_matches(['k', 'K', 'm', 'M', 'g', 'G']);
            let valid = !digits.is_empty()
                && memory.len() - digits.len() <= 1
                && digits.chars().all(|c| c.is_ascii_digit());
            if !valid {
                return Err(Error::usage(
                    format!("`memory` of {origin} is not a heap size: `{memory}`"),
                    "write it as `-Xmx` takes it, such as `6G` or `4096M`",
                ));
            }
        }
        for (key, value) in &self.options {
            let scalar = matches!(
                value,
                toml::Value::String(_)
                    | toml::Value::Integer(_)
                    | toml::Value::Float(_)
                    | toml::Value::Boolean(_)
            );
            if !scalar {
                return Err(Error::usage(
                    format!("option `{key}` of {origin} is not a string, a number or a boolean"),
                    "write it as options.txt holds it, such as `guiScale = 3` or `lang = \"fr_fr\"`",
                ));
            }
            let multiline = matches!(value, toml::Value::String(s) if s.contains('\n'));
            if key.contains(':') || key.contains('\n') || multiline {
                return Err(Error::usage(
                    format!("option `{key}` of {origin} cannot be written to options.txt"),
                    "keep keys without `:` and values on one line",
                ));
            }
        }
        for (key, value) in [("width", self.width), ("height", self.height)] {
            if value == Some(0) {
                return Err(Error::usage(
                    format!("`{key}` of {origin} is 0"),
                    "give the window size in pixels, such as `width = 1600`",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_takes_over_the_user_key_by_key() {
        let user = ClientPrefs {
            username: Some("Alice".into()),
            memory: Some("4G".into()),
            options: toml::toml! { guiScale = 2
            lang = "fr_fr" },
            ..ClientPrefs::default()
        };
        let project = ClientPrefs {
            memory: Some("6G".into()),
            width: Some(1600),
            options: toml::toml! { guiScale = 3 },
            ..ClientPrefs::default()
        };
        let prefs = project.over(user);
        assert_eq!(prefs.username(), "Alice");
        assert_eq!(prefs.memory.as_deref(), Some("6G"));
        assert_eq!(prefs.width, Some(1600));
        assert_eq!(prefs.height, None);
        assert_eq!(
            prefs.options,
            toml::toml! { guiScale = 3
            lang = "fr_fr" }
        );
    }

    #[test]
    fn without_a_name_the_player_is_the_default_one() {
        assert_eq!(ClientPrefs::default().username(), DEFAULT_USERNAME);
    }

    #[test]
    /// A key another version of `mod` knows (`fov` here) is ignored there,
    /// while `client.toml`, versioned with the socle, refuses it.
    fn the_user_table_is_read_and_the_others_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "[identity]\nauthor = \"Payangar\"\n\n[client]\nusername = \"Payangar\"\nmemory = \"6G\"\nfov = 90\n\n[client.options]\nguiScale = 3\n",
        )
        .unwrap();
        let prefs = ClientPrefs::load_user(&path).unwrap();
        assert_eq!(prefs.username(), "Payangar");
        assert_eq!(prefs.memory.as_deref(), Some("6G"));
        assert_eq!(prefs.options, toml::toml! { guiScale = 3 });
        assert_eq!(
            ClientPrefs::load_user(&dir.path().join("none.toml")).unwrap(),
            ClientPrefs::default()
        );
    }

    #[test]
    fn a_missing_project_file_is_no_preference() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            ClientPrefs::load_project(dir.path()).unwrap(),
            ClientPrefs::default()
        );
    }

    #[test]
    fn wrong_values_are_usage_errors_naming_the_file() {
        let dir = tempfile::tempdir().unwrap();
        for (text, what) in [
            ("username = \"a b\"\n", "username"),
            ("username = \"ab\"\n", "username"),
            ("memory = \"6 GB\"\n", "memory"),
            ("memory = \"G\"\n", "memory"),
            ("width = 0\n", "width"),
            ("[options]\nguiScale = [3]\n", "guiScale"),
            ("[options]\nlang = \"a\\nb\"\n", "lang"),
            ("fullscreen = true\n", "fullscreen"),
        ] {
            std::fs::write(dir.path().join(FILE), text).unwrap();
            let err = ClientPrefs::load_project(dir.path()).unwrap_err();
            assert_eq!(err.kind(), mc_core::error::ErrorKind::Usage, "{text}");
            let message = err.to_string();
            assert!(message.contains(FILE), "{text}: {message}");
            assert!(message.contains(what), "{text}: {message}");
        }
        std::fs::write(
            dir.path().join(FILE),
            "username = \"Pay_42\"\nmemory = \"4096m\"\nwidth = 1\n",
        )
        .unwrap();
        assert!(ClientPrefs::load_project(dir.path()).is_ok());
    }
}
