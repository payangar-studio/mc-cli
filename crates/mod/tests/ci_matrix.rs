//! The jobs of this repository's CI that build and start generated mods run
//! once per Minecraft version the socle supports.

use std::fs;
use std::path::Path;

use mc_mod::versions::SUPPORTED;
use yaml_rust2::YamlLoader;

#[test]
fn the_ci_covers_every_supported_version() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let text = fs::read_to_string(&file).unwrap();
    let workflow = &YamlLoader::load_from_str(&text).unwrap()[0];
    let supported: Vec<&str> = SUPPORTED.iter().map(|p| p.minecraft).collect();
    for name in ["mod-build", "mod-tests", "mod-run"] {
        let job = &workflow["jobs"][name];
        let versions: Vec<&str> = job["strategy"]["matrix"]["minecraft"]
            .as_vec()
            .unwrap_or_else(|| panic!("{name}: no `minecraft` matrix"))
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(versions, supported, "{name}");
        assert_eq!(
            job["env"]["MOD_TESTS_MINECRAFT"].as_str(),
            Some("${{ matrix.minecraft }}"),
            "{name}"
        );
    }
}
