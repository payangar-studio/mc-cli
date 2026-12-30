//! `.mod/socle.toml` and `.mod/socle.lock`, in the formats of the shared socle
//! ([`mc_core::model::socle`]), with the versions `mod init` pins.

use serde::{Deserialize, Serialize};

pub use mc_core::model::socle::{LockedFile, LockedKind, SocleLock};

/// `.mod/socle.toml`.
pub type SocleConfig = mc_core::model::socle::SocleConfig<Versions>;

/// The versions pinned for the branch's Minecraft version, under `[init]`.
/// The build reads them (`build-logic/`); `update` raises them to those its
/// CLI pins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Versions {
    pub minecraft: String,
    pub fabric_loader: String,
    pub fabric_api: String,
    pub loom: String,
    pub neoforge: String,
    pub moddevgradle: String,
    pub modmenu: String,
    pub sponge_mixin: String,
    pub mixinextras: String,
    pub mod_publish_plugin: String,
}

impl Versions {
    /// What changes from these versions to `to`, one line each.
    pub fn changes(&self, to: &Versions) -> String {
        [
            ("minecraft", &self.minecraft, &to.minecraft),
            ("fabric-loader", &self.fabric_loader, &to.fabric_loader),
            ("fabric-api", &self.fabric_api, &to.fabric_api),
            ("loom", &self.loom, &to.loom),
            ("neoforge", &self.neoforge, &to.neoforge),
            ("moddevgradle", &self.moddevgradle, &to.moddevgradle),
            ("modmenu", &self.modmenu, &to.modmenu),
            ("sponge-mixin", &self.sponge_mixin, &to.sponge_mixin),
            ("mixinextras", &self.mixinextras, &to.mixinextras),
            (
                "mod-publish-plugin",
                &self.mod_publish_plugin,
                &to.mod_publish_plugin,
            ),
        ]
        .into_iter()
        .filter(|(_, from, to)| from != to)
        .map(|(name, from, to)| format!("  {name}: {from} -> {to}\n"))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::versions;

    #[test]
    fn only_changed_versions_are_listed() {
        let from = versions::of("26.3").unwrap().versions();
        let mut to = from.clone();
        to.minecraft = "26.4".into();
        to.loom = "2.0.0".into();
        assert_eq!(
            from.changes(&to),
            format!(
                "  minecraft: 26.3 -> 26.4\n  loom: {} -> 2.0.0\n",
                from.loom
            )
        );
        assert_eq!(from.changes(&from), "");
    }
}
