//! The Minecraft version the suites that build and start generated mods run
//! on: `MOD_TESTS_MINECRAFT`, else the latest supported one. CI runs them once
//! per supported version.

use mc_mod::versions::{self, Pinned};

/// The version under test, with what the socle pins for it.
pub fn tested() -> &'static Pinned {
    match std::env::var("MOD_TESTS_MINECRAFT") {
        Ok(version) => versions::of(&version).unwrap_or_else(|| {
            panic!(
                "MOD_TESTS_MINECRAFT={version} is not supported: {}",
                versions::supported()
            )
        }),
        Err(_) => &versions::SUPPORTED[0],
    }
}
