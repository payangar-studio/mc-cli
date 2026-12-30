//! Textures drawn by a person in their painting program, prepared and
//! exported by the CLI: the vanilla textures and their index ([`vanilla`]),
//! the person's editor ([`Editor`], chosen by the `[textures]` table of the
//! machine configuration), Krita first ([`krita`]).
//!
//! ```toml
//! [textures]
//! editor = "krita"
//! # Krita's program, when it is neither on the PATH nor where its installer puts it.
//! krita = "D:/Apps/Krita/bin/krita.exe"
//! ```

pub mod kra;
pub mod krita;
pub mod sprite;
pub mod vanilla;

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::model::{parse_toml, read_file};

/// A texture source to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSource {
    /// Where the source is saved.
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    /// PNGs loaded as layers, bottom first, under an empty `texture` layer.
    pub layers: Vec<PathBuf>,
    /// PNGs shown as reference images, beside the canvas.
    pub references: Vec<PathBuf>,
    /// Leaves on screen the document the person looks at, if there is one.
    pub background: bool,
}

/// A painting program the CLI drives.
pub trait Editor {
    /// Its name, for messages.
    fn name(&self) -> &'static str;
    /// Creates `source`, then shows it ready to draw. `index` is the
    /// directory of the vanilla textures the editor offers.
    fn create(&self, source: &NewSource, index: &Path) -> Result<()>;
    /// Shows the existing source at `path`, ready to draw.
    fn open(&self, path: &Path, index: &Path) -> Result<()>;
    /// Puts the PNG `draft` on a new layer of the source at `path`, above the
    /// others, and hides the previous drafts. Opens the source if it is not,
    /// without taking the place of the document the person looks at.
    fn draft(&self, path: &Path, draft: &[u8], index: &Path) -> Result<()>;
    /// The visible image of the source at `path`, as a PNG: as the editor
    /// holds it, saved or not, else as it was last saved.
    fn image(&self, path: &Path) -> Result<Vec<u8>>;
    /// The source the editor shows, if it runs and shows a saved one.
    fn active(&self) -> Result<Option<PathBuf>>;
    /// Saves the source at `path` when the editor has it open, then writes
    /// its image to `png`.
    fn export(&self, path: &Path, png: &Path) -> Result<()>;
}

/// The editors the CLI knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorKind {
    #[default]
    Krita,
}

impl EditorKind {
    pub const ALL: [EditorKind; 1] = [EditorKind::Krita];

    pub fn key(self) -> &'static str {
        match self {
            EditorKind::Krita => "krita",
        }
    }
}

/// The person's choice of editor, from the `[textures]` table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Preference {
    pub editor: EditorKind,
    /// `krita`: Krita's program, found on its own when unset.
    pub krita: Option<PathBuf>,
}

impl Preference {
    /// The editor, set up for this machine.
    pub fn editor(&self) -> Result<Box<dyn Editor>> {
        match self.editor {
            EditorKind::Krita => Ok(Box::new(krita::Krita::from_env(self.krita.clone())?)),
        }
    }
}

/// The table of the machine configuration.
const TABLE: &str = "textures";
/// The keys of the table.
const KEYS: [&str; 2] = ["editor", "krita"];

/// The person's editor: the `[textures]` table of the machine configuration
/// at `path`, Krita when unset. Unknown keys are ignored with a warning:
/// another version of the CLI may know them.
pub fn preferred(path: &Path) -> Result<Preference> {
    if !path.is_file() {
        return Ok(Preference::default());
    }
    let known = EditorKind::ALL.map(EditorKind::key).join("`, `");
    let hint = format!("set `editor` of the `[{TABLE}]` table to one of `{known}`");
    let mut file: toml::Table = parse_toml(&read_file(path)?, &path.display().to_string(), &hint)?;
    let Some(table) = file.remove(TABLE) else {
        return Ok(Preference::default());
    };
    let toml::Value::Table(table) = table else {
        return Err(Error::usage(
            format!("`{TABLE}` in {} is not a table", path.display()),
            format!("make it a `[{TABLE}]` table"),
        ));
    };
    for key in table.keys().filter(|k| !KEYS.contains(&k.as_str())) {
        tracing::warn!(
            "unknown key `{key}` in [{TABLE}] of {}, ignored",
            path.display()
        );
    }
    let editor = match table.get("editor") {
        None => EditorKind::Krita,
        Some(toml::Value::String(name)) => EditorKind::ALL
            .into_iter()
            .find(|k| k.key() == name)
            .ok_or_else(|| {
                Error::usage(
                    format!(
                        "unknown texture editor `{name}` in [{TABLE}] of {}",
                        path.display()
                    ),
                    hint.clone(),
                )
            })?,
        Some(_) => {
            return Err(Error::usage(
                format!(
                    "`editor` in [{TABLE}] of {} is not a string",
                    path.display()
                ),
                hint,
            ));
        }
    };
    let krita = match table.get("krita") {
        None => None,
        Some(toml::Value::String(program)) => Some(PathBuf::from(program)),
        Some(_) => {
            return Err(Error::usage(
                format!("`krita` in [{TABLE}] of {} is not a string", path.display()),
                "set `krita` to the path of Krita's program, or remove it",
            ));
        }
    };
    Ok(Preference { editor, krita })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    fn config(text: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, text).unwrap();
        (dir, path)
    }

    #[test]
    fn krita_without_a_file_a_table_or_a_key() {
        assert_eq!(
            preferred(Path::new("/nowhere/config.toml")).unwrap(),
            Preference::default()
        );
        let (_d, path) = config("[identity]\nauthor = \"A\"\n");
        assert_eq!(preferred(&path).unwrap(), Preference::default());
        let (_d, path) = config("[textures]\n");
        assert_eq!(preferred(&path).unwrap(), Preference::default());
    }

    #[test]
    fn the_editor_is_read_and_other_keys_ignored() {
        let (_d, path) = config("[textures]\neditor = \"krita\"\nlater = 1\n");
        assert_eq!(preferred(&path).unwrap(), Preference::default());
    }

    #[test]
    fn krita_s_program_is_read() {
        let (_d, path) = config("[textures]\nkrita = \"D:/Krita/bin/krita.exe\"\n");
        assert_eq!(
            preferred(&path).unwrap().krita,
            Some(PathBuf::from("D:/Krita/bin/krita.exe"))
        );
        let (_d, path) = config("[textures]\nkrita = 3\n");
        assert_eq!(preferred(&path).unwrap_err().kind(), ErrorKind::Usage);
    }

    #[test]
    fn an_unknown_editor_names_the_known_ones() {
        let (_d, path) = config("[textures]\neditor = \"gimp\"\n");
        let err = preferred(&path).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Usage);
        assert!(
            err.to_string().contains("unknown texture editor `gimp`"),
            "{err}"
        );
        assert!(err.hint().contains("`krita`"), "{}", err.hint());
    }

    #[test]
    fn a_table_of_the_wrong_shape_is_refused() {
        let (_d, path) = config("textures = 3\n");
        assert_eq!(preferred(&path).unwrap_err().kind(), ErrorKind::Usage);
        let (_d, path) = config("[textures]\neditor = 3\n");
        assert_eq!(preferred(&path).unwrap_err().kind(), ErrorKind::Usage);
    }
}
