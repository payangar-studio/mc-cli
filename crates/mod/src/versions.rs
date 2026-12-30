//! The versions the socle pins for each Minecraft version it supports: the
//! loaders, Fabric API and the Gradle plugins. `mod init` copies the set of
//! its Minecraft version into `.mod/socle.toml`, which the build reads.
//!
//! Each set is read from the official maven metadata when it is added, never
//! guessed: maven.fabricmc.net (Loom, Fabric Loader, Fabric API),
//! maven.neoforged.net (NeoForge, ModDevGradle), maven.terraformersmc.com
//! (Mod Menu) and the Gradle plugin portal (mod-publish-plugin); Mixin and
//! MixinExtras from the build files of the pinned loaders.

use crate::model::socle::Versions;

/// One supported Minecraft version and what goes with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pinned {
    pub minecraft: &'static str,
    pub fabric_loader: &'static str,
    pub fabric_api: &'static str,
    /// Loom, as the `net.fabricmc.fabric-loom` plugin (no remapping).
    pub loom: &'static str,
    pub neoforge: &'static str,
    /// ModDevGradle, as the `net.neoforged.moddev` plugin.
    pub moddevgradle: &'static str,
    /// Mod Menu: compiled against for the shared library's config screen
    /// entrypoint, and loaded by the dev client of `mod run`.
    pub modmenu: &'static str,
    /// Mixin and MixinExtras, compiled against in `common`: the lower of the
    /// versions both loaders bundle.
    pub sponge_mixin: &'static str,
    pub mixinextras: &'static str,
    /// mod-publish-plugin, as the `me.modmuss50.mod-publish-plugin` plugin.
    pub mod_publish_plugin: &'static str,
}

/// Supported Minecraft versions, the latest first: it is the default.
///
/// A version stays here as long as a mod has a branch on it: `mod update`
/// refuses a branch whose version is gone, and `mod port` needs an up to date
/// one to start from.
pub const SUPPORTED: &[Pinned] = &[
    Pinned {
        minecraft: "26.4.1",
        fabric_loader: "0.20.1",
        fabric_api: "0.170.1+26.4.1",
        loom: "1.20.2",
        neoforge: "26.4.1.7-beta",
        moddevgradle: "2.0.152",
        modmenu: "22.0.0-rc.3",
        sponge_mixin: "0.17.5+mixin.0.8.7",
        mixinextras: "0.5.5",
        mod_publish_plugin: "2.2.1",
    },
    Pinned {
        minecraft: "26.3",
        fabric_loader: "0.20.1",
        fabric_api: "0.170.0+26.3",
        loom: "1.20.2",
        neoforge: "26.3.0.119",
        moddevgradle: "2.0.152",
        modmenu: "21.0.3",
        sponge_mixin: "0.17.5+mixin.0.8.7",
        mixinextras: "0.5.5",
        mod_publish_plugin: "2.2.1",
    },
    Pinned {
        minecraft: "26.2",
        fabric_loader: "0.20.1",
        fabric_api: "0.161.2+26.2",
        loom: "1.20.2",
        neoforge: "26.2.0.95",
        moddevgradle: "2.0.152",
        modmenu: "20.0.5",
        sponge_mixin: "0.17.4+mixin.0.8.7",
        mixinextras: "0.5.5",
        mod_publish_plugin: "2.2.1",
    },
    Pinned {
        minecraft: "26.1.2",
        fabric_loader: "0.20.1",
        fabric_api: "0.155.5+26.1.2",
        loom: "1.20.2",
        neoforge: "26.1.2.130",
        moddevgradle: "2.0.152",
        modmenu: "18.1.0-beta.2",
        sponge_mixin: "0.17.4+mixin.0.8.7",
        mixinextras: "0.5.5",
        mod_publish_plugin: "2.2.1",
    },
];

/// The pinned set of `minecraft`, if supported.
pub fn of(minecraft: &str) -> Option<&'static Pinned> {
    SUPPORTED.iter().find(|p| p.minecraft == minecraft)
}

/// The supported Minecraft versions, for a message.
pub fn supported() -> String {
    let names: Vec<&str> = SUPPORTED.iter().map(|p| p.minecraft).collect();
    names.join(", ")
}

/// The numbers of a Minecraft version (`26.3`, `1.21.10`), which order the
/// versions; `None` for anything else.
pub fn key(version: &str) -> Option<Vec<u64>> {
    let parts: Vec<u64> = version
        .split('.')
        .map(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse().ok())
                .flatten()
        })
        .collect::<Option<_>>()?;
    (parts.len() >= 2).then_some(parts)
}

impl Pinned {
    /// The values `.mod/socle.toml` records.
    pub fn versions(&self) -> Versions {
        Versions {
            minecraft: self.minecraft.into(),
            fabric_loader: self.fabric_loader.into(),
            fabric_api: self.fabric_api.into(),
            loom: self.loom.into(),
            neoforge: self.neoforge.into(),
            moddevgradle: self.moddevgradle.into(),
            modmenu: self.modmenu.into(),
            sponge_mixin: self.sponge_mixin.into(),
            mixinextras: self.mixinextras.into(),
            mod_publish_plugin: self.mod_publish_plugin.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fabric_api_matches_its_minecraft_version() {
        for pinned in SUPPORTED {
            let suffix = format!("+{}", pinned.minecraft);
            assert!(pinned.fabric_api.ends_with(&suffix), "{pinned:?}");
            assert!(
                pinned
                    .neoforge
                    .starts_with(&format!("{}.", pinned.minecraft)),
                "{pinned:?}"
            );
        }
    }

    /// The prompt of `mod init` offers them in this order.
    #[test]
    fn supported_versions_go_from_the_latest_to_the_oldest() {
        let keys: Vec<_> = SUPPORTED
            .iter()
            .map(|p| key(p.minecraft).unwrap())
            .collect();
        assert!(keys.windows(2).all(|w| w[0] > w[1]), "{keys:?}");
    }

    #[test]
    fn versions_are_ordered_by_their_numbers() {
        let mut versions = vec!["26.10", "1.21.10", "26.3", "26.9", "26.3.1"];
        versions.sort_by_key(|v| key(v));
        assert_eq!(versions, ["1.21.10", "26.3", "26.3.1", "26.9", "26.10"]);
        for other in ["design", "main", "26", "26.4/fix", "26.x", "26..3", "v26.3"] {
            assert_eq!(key(other), None, "{other}");
        }
    }

    #[test]
    fn unknown_version_has_no_set() {
        assert_eq!(of("26.3").unwrap().minecraft, "26.3");
        assert!(of("1.21.1").is_none());
    }
}
