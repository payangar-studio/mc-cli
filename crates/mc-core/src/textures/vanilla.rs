//! The vanilla textures of a Minecraft version and their search index, built
//! once per version into the machine's cache:
//! `<cache dir>/minecraft/textures/<version>/`, holding `textures/**.png`
//! and `index.json`.
//!
//! An index entry names a texture in English (the client jar's `en_us.json`)
//! and French (`fr_fr.json`, from Mojang's asset index), and carries the
//! block and item tags of the things it draws, minus the tags that describe
//! a behaviour. The search itself is the Krita plugin's.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::error::{Context as _, Error, Result};
use crate::fetch::Fetch;
use crate::server::java::MOJANG_VERSIONS;

/// Where Mojang serves the files of an asset index.
pub const RESOURCES: &str = "https://resources.download.minecraft.net";
/// The index file of a version's directory.
pub const INDEX: &str = "index.json";
/// The directory of a version's PNGs, by their path under `textures/`.
pub const TEXTURES: &str = "textures";

const JAR_TEXTURES: &str = "assets/minecraft/textures/";
const FRENCH: &str = "minecraft/lang/fr_fr.json";

/// A texture of the index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Path under `textures/`, extension included: `block/oak_log.png`.
    pub path: String,
    /// First directory of the path: `block`, `gui`, `entity`...
    pub category: String,
    pub en: Vec<String>,
    pub fr: Vec<String>,
    pub tags: Vec<String>,
}

/// The cache directory of `version`'s textures under `cache` (the machine's
/// `<cache dir>/minecraft/textures`).
pub fn dir(cache: &Path, version: &str) -> PathBuf {
    cache.join(version)
}

/// The machine's cache of vanilla textures, `<cache dir>/minecraft/textures`.
pub fn machine_cache() -> Result<PathBuf> {
    Ok(crate::dirs::cache_dir()?.join("minecraft").join(TEXTURES))
}

/// The directory of `version`'s textures, downloaded and indexed on first use.
pub fn ensure(cache: &Path, version: &str, fetch: &dyn Fetch) -> Result<PathBuf> {
    let dir = dir(cache, version);
    if dir.join(INDEX).is_file() {
        return Ok(dir);
    }
    tracing::info!("indexing the vanilla textures of Minecraft {version}");
    let sources = download(version, fetch)?;
    fs::create_dir_all(cache).context(format!("creating {}", cache.display()))?;
    // Built aside, then renamed: an interrupted build leaves no index behind.
    let tmp = tempfile::Builder::new()
        .prefix(".building-")
        .tempdir_in(cache)
        .context(format!("creating a directory in {}", cache.display()))?;
    build(&sources, tmp.path())?;
    put(tmp.path(), &dir)?;
    Ok(dir)
}

/// Moves the index `built` to `dir`. Agents working side by side build the
/// same one at the same time: the first to finish wins, and its index stays,
/// as another process may already read it.
fn put(built: &Path, dir: &Path) -> Result<()> {
    if fs::rename(built, dir).is_ok() || dir.join(INDEX).is_file() {
        return Ok(());
    }
    if dir.exists() {
        fs::remove_dir_all(dir).context(format!("removing {}", dir.display()))?;
    }
    fs::rename(built, dir).context(format!("writing {}", dir.display()))
}

/// What an index is built from.
pub struct Sources {
    /// The client jar.
    pub jar: Vec<u8>,
    /// `fr_fr.json`.
    pub french: Vec<u8>,
}

fn download(version: &str, fetch: &dyn Fetch) -> Result<Sources> {
    #[derive(Deserialize)]
    struct Versions {
        versions: Vec<Listed>,
    }
    #[derive(Deserialize)]
    struct Listed {
        id: String,
        url: String,
    }
    #[derive(Deserialize)]
    struct Meta {
        downloads: Downloads,
        #[serde(rename = "assetIndex")]
        asset_index: Url,
    }
    #[derive(Deserialize)]
    struct Downloads {
        client: Download,
    }
    #[derive(Deserialize)]
    struct Download {
        url: String,
        sha1: String,
    }
    #[derive(Deserialize)]
    struct Url {
        url: String,
    }
    #[derive(Deserialize)]
    struct Assets {
        objects: BTreeMap<String, Object>,
    }
    #[derive(Deserialize)]
    struct Object {
        hash: String,
    }

    let versions: Versions = json(fetch, MOJANG_VERSIONS)?;
    let listed = versions
        .versions
        .into_iter()
        .find(|v| v.id == version)
        .ok_or_else(|| {
            Error::usage(
                format!("Minecraft {version} is not in Mojang's version list"),
                "check the Minecraft version of this branch",
            )
        })?;
    let meta: Meta = json(fetch, &listed.url)?;
    let jar = bytes(fetch, &meta.downloads.client.url)?;
    let sha1 = hex(&Sha1::digest(&jar));
    if sha1 != meta.downloads.client.sha1 {
        return Err(Error::internal(
            format!(
                "the client jar of Minecraft {version} does not match its sha1 ({sha1} instead of {})",
                meta.downloads.client.sha1
            ),
            "rerun the command; if it fails again, the download is corrupted on the way",
        ));
    }
    let assets: Assets = json(fetch, &meta.asset_index.url)?;
    let french = assets.objects.get(FRENCH).ok_or_else(|| {
        Error::internal(
            format!("the asset index of Minecraft {version} has no {FRENCH}"),
            "report it: the French names come from that file",
        )
    })?;
    let hash = &french.hash;
    let prefix = hash.get(..2).ok_or_else(|| {
        Error::internal(
            format!("the asset index of Minecraft {version} gives {FRENCH} the hash `{hash}`"),
            "rerun the command; if it fails again, report it",
        )
    })?;
    let french = bytes(fetch, &format!("{RESOURCES}/{prefix}/{hash}"))?;
    Ok(Sources { jar, french })
}

fn bytes(fetch: &dyn Fetch, url: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    fetch
        .get(url)?
        .read_to_end(&mut out)
        .context(format!("downloading {url}"))?;
    Ok(out)
}

fn json<T: serde::de::DeserializeOwned>(fetch: &dyn Fetch, url: &str) -> Result<T> {
    serde_json::from_slice(&bytes(fetch, url)?).map_err(|e| {
        Error::internal(
            format!("unexpected answer from {url}"),
            "check the network connection, then rerun the command",
        )
        .with_source(e)
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes the PNGs and the index of `sources` into `dir`.
pub fn build(sources: &Sources, dir: &Path) -> Result<()> {
    let mut jar =
        zip::ZipArchive::new(Cursor::new(&sources.jar)).context("reading the client jar")?;
    let english: BTreeMap<String, String> =
        serde_json::from_slice(&read(&mut jar, "assets/minecraft/lang/en_us.json")?)
            .context("reading en_us.json of the client jar")?;
    let french: BTreeMap<String, String> =
        serde_json::from_slice(&sources.french).context("reading fr_fr.json")?;
    let tags = tags(&mut jar)?;

    // Lang keys by their id: "horse" -> ["entity.minecraft.horse", ...].
    let mut keys: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for key in english.keys() {
        let mut parts = key.split('.');
        if let (Some(_), Some("minecraft"), Some(id), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        {
            keys.entry(id).or_default().push(key);
        }
    }

    let pngs: Vec<String> = names(&jar)
        .into_iter()
        .filter(|n| n.starts_with(JAR_TEXTURES) && n.ends_with(".png"))
        .collect();
    let mut entries = Vec::new();
    for name in pngs {
        let path = name[JAR_TEXTURES.len()..].to_owned();
        let target = dir.join(TEXTURES).join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).context(format!("creating {}", parent.display()))?;
        }
        fs::write(&target, read(&mut jar, &name)?)
            .context(format!("writing {}", target.display()))?;

        let segments: Vec<&str> = path.trim_end_matches(".png").split('/').collect();
        let ids: BTreeSet<&str> = segments
            .iter()
            .flat_map(|s| [*s, without_state(s)])
            .collect();
        let (mut en, mut fr, mut tagged) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for id in &ids {
            for key in keys.get(id).into_iter().flatten() {
                en.insert(english[*key].clone());
                if let Some(name) = french.get(*key) {
                    fr.insert(name.clone());
                }
            }
            tagged.extend(tags.get(*id).into_iter().flatten().cloned());
        }
        entries.push(Entry {
            category: segments[0].to_owned(),
            path,
            en: en.into_iter().collect(),
            fr: fr.into_iter().collect(),
            tags: tagged.into_iter().collect(),
        });
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let index = serde_json::to_string(&entries).context("writing the texture index")?;
    fs::write(dir.join(INDEX), index).context(format!("writing {}", dir.join(INDEX).display()))?;
    Ok(())
}

fn read(jar: &mut zip::ZipArchive<Cursor<&Vec<u8>>>, name: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    jar.by_name(name)
        .context(format!("reading {name} in the client jar"))?
        .read_to_end(&mut out)
        .context(format!("reading {name} in the client jar"))?;
    Ok(out)
}

/// The names of the jar's files; a name that is not valid text is skipped.
fn names(jar: &zip::ZipArchive<Cursor<&Vec<u8>>>) -> Vec<String> {
    jar.file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect()
}

/// A texture name without the suffix naming a face or a state of the thing
/// it draws: `furnace_front_on` gives `furnace_front`, `wheat_stage3` gives
/// `wheat`. One suffix only, as the lang keys rarely need more.
fn without_state(segment: &str) -> &str {
    const STATES: &[&str] = &[
        "top", "bottom", "side", "front", "back", "end", "inner", "outer", "overlay", "on", "off",
        "open", "closed", "lit",
    ];
    let Some((base, suffix)) = segment.rsplit_once('_') else {
        return segment;
    };
    let numbered = suffix.trim_start_matches("stage");
    if STATES.contains(&suffix)
        || (!numbered.is_empty() && numbered.bytes().all(|b| b.is_ascii_digit()))
    {
        base
    } else {
        segment
    }
}

/// Whether a tag describes a behaviour rather than what a thing looks like:
/// `mineable/axe`, `supports_vegetation`, `incorrect_for_wooden_tool`...
fn is_behaviour(tag: &str) -> bool {
    const PREFIXES: &[&str] = &["support", "blocks_", "causes_", "turns_", "needs_"];
    const PARTS: &[&str] = &[
        "/",
        "incorrect_for",
        "mineable",
        "_can_",
        "efficient",
        "enchantable",
        "replaceable",
        "dampens",
        "occludes",
        "overrides",
        "cannot",
        "prevent",
        "spawnable",
        "breaks",
        "ignite",
        "convertible",
        "grows",
        "holdable",
        "melts",
        "diggable",
        "swallowable",
        "archetype",
        "boost",
        "fuel",
        "hatch",
        "substrate",
        "dolphin",
        "plantable",
    ];
    PREFIXES.iter().any(|p| tag.starts_with(p))
        || PARTS.iter().any(|p| tag.contains(p))
        || tag.ends_with("_tool")
}

/// The block and item tags of the jar, resolved: id -> the tags holding it,
/// behaviour tags left out.
fn tags(jar: &mut zip::ZipArchive<Cursor<&Vec<u8>>>) -> Result<BTreeMap<String, BTreeSet<String>>> {
    #[derive(Deserialize)]
    struct Tag {
        values: Vec<Value>,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Id(String),
        Entry { id: String },
    }

    let mut raw: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let files: Vec<String> = names(jar)
        .into_iter()
        .filter(|n| {
            (n.starts_with("data/minecraft/tags/block/")
                || n.starts_with("data/minecraft/tags/item/"))
                && n.ends_with(".json")
        })
        .collect();
    for name in files {
        let tag = name
            .trim_start_matches("data/minecraft/tags/block/")
            .trim_start_matches("data/minecraft/tags/item/")
            .trim_end_matches(".json")
            .to_owned();
        let parsed: Tag =
            serde_json::from_slice(&read(jar, &name)?).context(format!("reading {name}"))?;
        raw.entry(tag)
            .or_default()
            .extend(parsed.values.into_iter().map(|v| match v {
                Value::Id(id) | Value::Entry { id } => id,
            }));
    }

    fn members(
        raw: &BTreeMap<String, Vec<String>>,
        tag: &str,
        seen: &mut Vec<String>,
        out: &mut BTreeSet<String>,
    ) {
        seen.push(tag.to_owned());
        for value in raw.get(tag).into_iter().flatten() {
            let id = value.rsplit(':').next().unwrap_or(value);
            if value.starts_with('#') {
                if !seen.iter().any(|s| s == id) {
                    members(raw, id, seen, out);
                }
            } else {
                out.insert(id.to_owned());
            }
        }
        seen.pop();
    }

    let mut by_id: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for tag in raw.keys().filter(|t| !is_behaviour(t)) {
        let mut ids = BTreeSet::new();
        members(&raw, tag, &mut Vec::new(), &mut ids);
        for id in ids {
            by_id.entry(id).or_default().insert(tag.clone());
        }
    }
    Ok(by_id)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;

    use super::*;
    use crate::fetch::fake::MapFetch;

    /// A client jar holding `files`.
    pub fn jar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(bytes).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    fn sample() -> Sources {
        Sources {
            jar: jar(&[
                ("assets/minecraft/textures/block/oak_log.png", b"log"),
                ("assets/minecraft/textures/block/oak_log_top.png", b"top"),
                ("assets/minecraft/textures/gui/container/horse.png", b"gui"),
                ("assets/minecraft/textures/block/stone.png", b"stone"),
                ("assets/minecraft/lang/en_us.json", br#"{"block.minecraft.oak_log":"Oak Log","entity.minecraft.horse":"Horse","block.minecraft.stone":"Stone","block.minecraft.oak_log.desc":"x"}"#),
                ("data/minecraft/tags/block/logs.json", br##"{"values":["#minecraft:oak_logs",{"id":"minecraft:crimson_stem","required":false}]}"##),
                ("data/minecraft/tags/block/oak_logs.json", br#"{"values":["minecraft:oak_log","minecraft:oak_wood"]}"#),
                ("data/minecraft/tags/block/mineable/axe.json", br#"{"values":["minecraft:oak_log"]}"#),
                ("data/minecraft/tags/block/supports_vegetation.json", br#"{"values":["minecraft:stone"]}"#),
                ("data/minecraft/tags/item/loop.json", br##"{"values":["#minecraft:loop","minecraft:stone"]}"##),
            ]),
            french: r#"{"block.minecraft.oak_log":"Bûche de chêne","entity.minecraft.horse":"Cheval"}"#.as_bytes().to_vec(),
        }
    }

    fn built() -> (tempfile::TempDir, Vec<Entry>) {
        let dir = tempfile::tempdir().unwrap();
        build(&sample(), dir.path()).unwrap();
        let entries = serde_json::from_slice(&fs::read(dir.path().join(INDEX)).unwrap()).unwrap();
        (dir, entries)
    }

    fn entry<'a>(entries: &'a [Entry], path: &str) -> &'a Entry {
        entries.iter().find(|e| e.path == path).unwrap()
    }

    #[test]
    fn an_index_built_meanwhile_stays_and_a_broken_one_is_replaced() {
        let cache = tempfile::tempdir().unwrap();
        let dir = cache.path().join("26.3");
        let building = |content: &str| {
            let built = cache.path().join("building");
            fs::create_dir_all(&built).unwrap();
            fs::write(built.join(INDEX), content).unwrap();
            built
        };
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("leftover"), b"").unwrap();
        put(&building("first"), &dir).unwrap();
        assert!(!dir.join("leftover").exists());
        put(&building("second"), &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join(INDEX)).unwrap(), "first");
    }

    #[test]
    fn every_png_is_written_and_indexed_by_its_path() {
        let (dir, entries) = built();
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "block/oak_log.png",
                "block/oak_log_top.png",
                "block/stone.png",
                "gui/container/horse.png"
            ]
        );
        assert_eq!(
            fs::read(dir.path().join("textures/gui/container/horse.png")).unwrap(),
            b"gui"
        );
        assert_eq!(entry(&entries, "gui/container/horse.png").category, "gui");
    }

    #[test]
    fn names_come_from_any_segment_in_both_languages() {
        let (_dir, entries) = built();
        let horse = entry(&entries, "gui/container/horse.png");
        assert_eq!(horse.en, ["Horse"]);
        assert_eq!(horse.fr, ["Cheval"]);
        // A face suffix is dropped to find the name.
        assert_eq!(
            entry(&entries, "block/oak_log_top.png").fr,
            ["Bûche de chêne"]
        );
        // A key with more than three parts is not a name.
        assert_eq!(entry(&entries, "block/oak_log.png").en, ["Oak Log"]);
    }

    #[test]
    fn tags_are_resolved_through_nested_tags_without_behaviours() {
        let (_dir, entries) = built();
        assert_eq!(
            entry(&entries, "block/oak_log.png").tags,
            ["logs", "oak_logs"]
        );
        // An item tag including itself does not loop.
        assert_eq!(entry(&entries, "block/stone.png").tags, ["loop"]);
    }

    #[test]
    fn states_and_faces_are_stripped_once() {
        assert_eq!(without_state("furnace_front_on"), "furnace_front");
        assert_eq!(without_state("wheat_stage3"), "wheat");
        assert_eq!(without_state("destroy_stage_0"), "destroy_stage");
        assert_eq!(without_state("oak_log"), "oak_log");
        assert_eq!(without_state("stone"), "stone");
    }

    #[test]
    fn behaviour_tags_are_recognised() {
        for tag in [
            "mineable/axe",
            "supports_vegetation",
            "incorrect_for_wooden_tool",
            "blocks_motion",
        ] {
            assert!(is_behaviour(tag), "{tag}");
        }
        for tag in ["logs", "planks", "wooden_doors", "wool", "leaves"] {
            assert!(!is_behaviour(tag), "{tag}");
        }
    }

    fn mojang(sources: &Sources, sha1: &str) -> MapFetch {
        MapFetch::default()
            .with(MOJANG_VERSIONS, br#"{"versions":[{"id":"26.3","url":"https://meta/26.3.json"}]}"#)
            .with(
                "https://meta/26.3.json",
                format!(r#"{{"downloads":{{"client":{{"url":"https://jar","sha1":"{sha1}"}}}},"assetIndex":{{"url":"https://assets"}}}}"#).as_bytes(),
            )
            .with("https://jar", &sources.jar)
            .with("https://assets", br#"{"objects":{"minecraft/lang/fr_fr.json":{"hash":"abcdef"}}}"#)
            .with(&format!("{RESOURCES}/ab/abcdef"), &sources.french)
    }

    #[test]
    fn ensure_downloads_once_then_reuses_the_cache() {
        let sources = sample();
        let fetch = mojang(&sources, &hex(&Sha1::digest(&sources.jar)));
        let cache = tempfile::tempdir().unwrap();
        let dir = ensure(cache.path(), "26.3", &fetch).unwrap();
        assert!(dir.join(INDEX).is_file());
        assert_eq!(
            fs::read(dir.join("textures/block/stone.png")).unwrap(),
            b"stone"
        );
        // A second call fetches nothing.
        let again = ensure(cache.path(), "26.3", &crate::fetch::fake::NoFetch).unwrap();
        assert_eq!(again, dir);
    }

    #[test]
    fn a_corrupted_jar_is_refused_and_leaves_no_index() {
        let sources = sample();
        let fetch = mojang(&sources, "0000");
        let cache = tempfile::tempdir().unwrap();
        let err = ensure(cache.path(), "26.3", &fetch).unwrap_err();
        assert!(err.to_string().contains("does not match its sha1"), "{err}");
        assert!(!dir(cache.path(), "26.3").exists());
    }

    #[test]
    fn an_unknown_version_is_a_usage_error() {
        let fetch = MapFetch::default().with(MOJANG_VERSIONS, br#"{"versions":[]}"#);
        let cache = tempfile::tempdir().unwrap();
        let err = ensure(cache.path(), "99.9", &fetch).unwrap_err();
        assert_eq!(err.kind(), crate::error::ErrorKind::Usage);
    }
}
