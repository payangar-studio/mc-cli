//! Where a mod's textures live: the source a person draws, versioned in
//! `art/textures/<texture>.kra` out of every subproject, and the PNG the
//! game reads, `assets/<modid>/textures/<texture>.png` in the resources of
//! `common/` or of the only loader subproject.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::model::mod_toml::Loader;

/// The directory of the sources, from the repository root.
pub const ART: &str = "art/textures";
/// The sources' extension.
pub const SOURCE_EXTENSION: &str = "kra";

/// Checks a texture's path under `textures/`: `block/ruby_ore`.
pub fn check_name(name: &str, what: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        })
        && !name.ends_with(".png");
    if valid {
        Ok(())
    } else {
        Err(Error::usage(
            format!("`{name}` is not a {what} path"),
            "give the path under textures/, without extension, in lower case: `block/ruby_ore`",
        ))
    }
}

/// The source of `texture`.
pub fn source(root: &Path, texture: &str) -> PathBuf {
    under(root, &format!("{ART}/{texture}.{SOURCE_EXTENSION}"))
}

/// `relative`, a path with `/`, under `dir`, with the platform's separator.
fn under(dir: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(dir.to_path_buf(), |p, s| p.join(s))
}

/// The texture whose source is `path`, if `path` is one of the repository's.
pub fn texture_of(root: &Path, path: &Path) -> Option<String> {
    let art = fs::canonicalize(under(root, ART)).ok()?;
    let path = fs::canonicalize(path).ok()?;
    let relative = path.strip_prefix(art).ok()?;
    let text = relative.to_str()?.replace('\\', "/");
    text.strip_suffix(&format!(".{SOURCE_EXTENSION}"))
        .map(str::to_owned)
}

/// The PNG of `texture`: where it already is in the repository, else in the
/// main resources of `common/` when the mod has it, else of its first
/// loader's subproject.
pub fn png(root: &Path, modid: &str, loaders: &[Loader], texture: &str) -> PathBuf {
    let tail = under(
        Path::new("resources"),
        &format!("assets/{modid}/textures/{texture}.png"),
    );
    let subprojects = std::iter::once("common").chain(loaders.iter().map(|l| l.as_str()));
    for sub in subprojects.clone() {
        let Ok(sets) = fs::read_dir(root.join(sub).join("src")) else {
            continue;
        };
        let mut sets: Vec<PathBuf> = sets.flatten().map(|e| e.path()).collect();
        sets.sort();
        if let Some(found) = sets
            .into_iter()
            .map(|s| s.join(&tail))
            .find(|p| p.is_file())
        {
            return found;
        }
    }
    let home = if root.join("common").is_dir() {
        "common"
    } else {
        loaders.first().map_or("common", |l| l.as_str())
    };
    root.join(home).join("src").join("main").join(tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_lower_case_paths_without_extension() {
        for ok in ["block/ruby_ore", "gui/container/forge-2", "item/a.b"] {
            check_name(ok, "texture").unwrap();
        }
        for bad in [
            "",
            "Block/x",
            "block//x",
            "../x",
            "block/x.png",
            "/block/x",
            "block/ x",
        ] {
            assert!(check_name(bad, "texture").is_err(), "{bad}");
        }
    }

    #[test]
    fn a_new_png_goes_to_common_else_to_the_first_loader() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("fabric")).unwrap();
        assert_eq!(
            png(root, "m", &[Loader::Fabric], "block/x"),
            root.join("fabric/src/main/resources/assets/m/textures/block/x.png")
        );
        fs::create_dir_all(root.join("common")).unwrap();
        assert_eq!(
            png(root, "m", &[Loader::Fabric, Loader::Neoforge], "block/x"),
            root.join("common/src/main/resources/assets/m/textures/block/x.png")
        );
    }

    #[test]
    fn an_existing_png_keeps_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("common")).unwrap();
        let there = root.join("fabric/src/client/resources/assets/m/textures/gui/x.png");
        fs::create_dir_all(there.parent().unwrap()).unwrap();
        fs::write(&there, b"png").unwrap();
        assert_eq!(png(root, "m", &[Loader::Fabric], "gui/x"), there);
    }

    #[test]
    fn a_source_maps_back_to_its_texture() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let kra = source(root, "block/ruby_ore");
        fs::create_dir_all(kra.parent().unwrap()).unwrap();
        fs::write(&kra, b"kra").unwrap();
        assert_eq!(texture_of(root, &kra).as_deref(), Some("block/ruby_ore"));
        let outside = root.join("elsewhere.kra");
        fs::write(&outside, b"kra").unwrap();
        assert_eq!(texture_of(root, &outside), None);
    }
}
