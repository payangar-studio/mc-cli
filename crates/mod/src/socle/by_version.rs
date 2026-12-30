//! The templates that differ between Minecraft versions
//! (`templates/versions/<minecraft>/`), beside the common ones.
//!
//! A version's folder holds only what changes with that version: a mod takes
//! each path from the latest folder that is not after its own version. So a
//! new Minecraft version adds the files it breaks, and a fix to a file serves
//! every version that takes it.
//!
//! In a version's folder, `library/` and `skeleton/` mirror
//! `templates/library/` and `templates/skeleton/`. A path is either common or
//! versioned, never both.

use std::collections::BTreeMap;

use include_dir::{Dir, File, include_dir};

use crate::versions;

static VERSIONS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/templates/versions");

/// The files of `family` (`library`, `skeleton`) for a mod on `minecraft`, by
/// path under the family's folder, with `/` separators.
pub fn files(family: &str, minecraft: &str) -> BTreeMap<String, &'static File<'static>> {
    let mut folders: Vec<_> = VERSIONS
        .dirs()
        .map(|dir| (versions::key(name(dir)), dir))
        .filter(|(since, _)| *since <= versions::key(minecraft))
        .collect();
    folders.sort_by(|(a, _), (b, _)| a.cmp(b));
    let mut files = BTreeMap::new();
    for (_, folder) in folders {
        let root = folder.path().join(family);
        if let Some(dir) = VERSIONS.get_dir(&root) {
            for file in all(dir) {
                let path = file.path().strip_prefix(&root).expect("under its folder");
                files.insert(slashed(path), file);
            }
        }
    }
    files
}

/// Every file under `dir`, recursively.
pub fn all(dir: &'static Dir<'static>) -> Vec<&'static File<'static>> {
    let mut files: Vec<_> = dir.files().collect();
    for sub in dir.dirs() {
        files.extend(all(sub));
    }
    files
}

/// `path` with `/` separators on every platform.
pub fn slashed(path: &std::path::Path) -> String {
    let parts: Vec<_> = path.iter().map(|p| p.to_string_lossy()).collect();
    parts.join("/")
}

/// The Minecraft version a folder is named after.
fn name(dir: &Dir<'static>) -> &'static str {
    dir.path().to_str().expect("a version's folder is ASCII")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAMILIES: [&str; 2] = ["library", "skeleton"];

    /// A folder of a version that left the table would silently serve the
    /// versions after it: it is renamed to the oldest of them instead.
    #[test]
    fn every_folder_is_a_supported_version_with_known_families() {
        for dir in VERSIONS.dirs() {
            assert!(versions::of(name(dir)).is_some(), "{}", name(dir));
            for family in dir.dirs() {
                let family = family.path().file_name().unwrap().to_str().unwrap();
                assert!(FAMILIES.contains(&family), "{}/{family}", name(dir));
            }
        }
    }

    #[test]
    fn a_path_is_common_or_versioned() {
        let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("templates");
        for pinned in versions::SUPPORTED {
            for family in FAMILIES {
                for path in files(family, pinned.minecraft).keys() {
                    let common = templates.join(family).join(path);
                    assert!(!common.exists(), "{} is versioned too", common.display());
                }
            }
        }
    }

    /// A folder holds only what its version changes: a copy of the previous
    /// version's file would miss the fixes made to that one.
    #[test]
    fn no_folder_repeats_the_file_it_replaces() {
        for pair in versions::SUPPORTED.windows(2) {
            let (newer, older) = (pair[0].minecraft, pair[1].minecraft);
            for family in FAMILIES {
                let before = files(family, older);
                for (path, file) in files(family, newer) {
                    let Some(replaced) = before.get(&path) else {
                        continue;
                    };
                    assert!(
                        file.path() == replaced.path() || file.contents() != replaced.contents(),
                        "{} repeats {}",
                        file.path().display(),
                        replaced.path().display()
                    );
                }
            }
        }
    }

    /// A version without a folder takes the latest one before it, whatever
    /// the number of its parts, and none of the later ones.
    #[test]
    fn a_version_takes_the_latest_folder_not_after_it() {
        let from = |minecraft: &str| -> Vec<&str> {
            files("library", minecraft)
                .values()
                .map(|f| f.path().to_str().unwrap().split('/').next().unwrap())
                .collect()
        };
        for pinned in versions::SUPPORTED {
            assert!(!from(pinned.minecraft).is_empty(), "{}", pinned.minecraft);
        }
        assert_eq!(from("26.4.1.1"), from("26.4.1"));
        assert_ne!(from("26.4"), from("26.4.1"));
        assert_eq!(from("26.4"), from("26.3"));
        assert!(from("26.1").is_empty());
    }
}
