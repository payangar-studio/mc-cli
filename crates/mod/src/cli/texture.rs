//! `mod texture open|export`: a texture a person draws in their editor. The
//! CLI prepares the source (vanilla layers and references, the editor set up
//! for pixel art), then writes the PNG into the mod's assets. The editor is
//! the person's, `[textures]` of the machine configuration; the socle's
//! `mod-texture` skill drives both commands.

use std::path::{Path, PathBuf};

use clap::Subcommand;
use mc_core::fetch::Http;
use mc_core::machine_config;
use mc_core::textures::{self, NewSource, kra, vanilla};

use crate::context::Context;
use crate::error::{Context as _, Error, Result};
use crate::model::mod_toml::ModToml;
use crate::model::socle::SocleConfig;
use crate::socle::SOCLE;
use crate::textures::{check_name, png, source, texture_of};

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: Action,
}

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Open a texture's source (art/textures/<texture>.kra) in the person's editor, ready to draw; a missing source is created
    Open(OpenArgs),
    /// Write a texture's PNG into the mod's assets from its source
    Export(ExportArgs),
}

#[derive(Debug, clap::Args)]
pub struct OpenArgs {
    /// The texture's path under textures/, without extension: block/ruby_ore
    pub texture: String,
    /// A vanilla texture loaded as a layer of a new source, such as block/stone; repeatable, bottom first
    #[arg(long = "base", value_name = "VANILLA")]
    pub bases: Vec<String>,
    /// A vanilla texture shown beside the canvas of a new source, as a reference image; repeatable
    #[arg(long = "reference", value_name = "VANILLA")]
    pub references: Vec<String>,
    /// Size of a new source, <width>x<height>; by default the first base's, else 16x16
    #[arg(long)]
    pub size: Option<String>,
}

#[derive(Debug, clap::Args)]
pub struct ExportArgs {
    /// The texture's path under textures/; by default the source shown in the editor
    pub texture: Option<String>,
}

pub fn run(args: Args, ctx: &Context) -> Result<()> {
    let root = ctx.require_root()?;
    let editor = textures::preferred(&machine_config::default_path()?)?.editor()?;
    match args.action {
        Action::Open(args) => open(root, args, editor.as_ref()),
        Action::Export(args) => export(root, args, editor.as_ref()),
    }
}

fn open(root: &Path, args: OpenArgs, editor: &dyn textures::Editor) -> Result<()> {
    check_name(&args.texture, "texture")?;
    for vanilla in args.bases.iter().chain(&args.references) {
        check_name(vanilla, "vanilla texture")?;
    }
    let size = args.size.as_deref().map(parse_size).transpose()?;
    let minecraft = SocleConfig::load(&SOCLE, root)?.init.minecraft;
    let index = vanilla::ensure(&vanilla::machine_cache()?, &minecraft, &Http::new())?;
    let path = source(root, &args.texture);
    let shown = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .display()
        .to_string();
    if path.is_file() {
        if !args.bases.is_empty() || !args.references.is_empty() || size.is_some() {
            tracing::warn!(
                "{shown} exists: opened as it is, --base, --reference and --size apply to a new source only"
            );
        }
        editor.open(&path, &index)?;
    } else {
        let find = |name: &String| vanilla_png(&index, name, &minecraft);
        let layers = args.bases.iter().map(find).collect::<Result<Vec<_>>>()?;
        let references = args
            .references
            .iter()
            .map(find)
            .collect::<Result<Vec<_>>>()?;
        let (width, height) = match (size, layers.first()) {
            (Some(size), _) => size,
            (None, Some(first)) => {
                let bytes = std::fs::read(first).context(format!("reading {}", first.display()))?;
                kra::png_size(&bytes).unwrap_or((16, 16))
            }
            (None, None) => (16, 16),
        };
        editor.create(
            &NewSource {
                path: path.clone(),
                width,
                height,
                layers,
                references,
            },
            &index,
        )?;
    }
    println!(
        "{shown} is open in {}: draw, then run `mod texture export {}`",
        editor.name(),
        args.texture
    );
    Ok(())
}

fn export(root: &Path, args: ExportArgs, editor: &dyn textures::Editor) -> Result<()> {
    let texture = match args.texture {
        Some(texture) => texture,
        None => {
            let active = editor.active()?;
            active
                .as_deref()
                .and_then(|p| texture_of(root, p))
                .ok_or_else(|| {
                    Error::usage(
                        format!("{} shows no texture source of this mod", editor.name()),
                        "name the texture: `mod texture export <texture>`",
                    )
                })?
        }
    };
    check_name(&texture, "texture")?;
    let path = source(root, &texture);
    if !path.is_file() {
        return Err(Error::usage(
            format!(
                "{} does not exist",
                path.strip_prefix(root).unwrap_or(&path).display()
            ),
            format!("create it first: `mod texture open {texture}`"),
        ));
    }
    let mod_toml = ModToml::load(root)?;
    let target = png(root, &mod_toml.id, &mod_toml.loaders, &texture);
    editor.export(&path, &target)?;
    println!(
        "exported {}",
        target.strip_prefix(root).unwrap_or(&target).display()
    );
    Ok(())
}

/// The PNG of a vanilla texture, from the index of `minecraft`.
fn vanilla_png(index: &Path, name: &str, minecraft: &str) -> Result<PathBuf> {
    let path = index.join(vanilla::TEXTURES).join(format!("{name}.png"));
    if path.is_file() {
        Ok(path)
    } else {
        Err(Error::usage(
            format!("Minecraft {minecraft} has no texture `{name}`"),
            format!(
                "give its path under textures/, as in the client jar; the vanilla textures are in {}",
                index.join(vanilla::TEXTURES).display()
            ),
        ))
    }
}

/// `<width>x<height>`, each from 1 to 4096.
fn parse_size(text: &str) -> Result<(u32, u32)> {
    let parsed = text
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .filter(|(w, h)| (1..=4096).contains(w) && (1..=4096).contains(h));
    parsed.ok_or_else(|| {
        Error::usage(
            format!("`{text}` is not a size"),
            "give --size as <width>x<height>, such as 16x16 or 256x256",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_width_by_height() {
        assert_eq!(parse_size("16x16").unwrap(), (16, 16));
        assert_eq!(parse_size("256x128").unwrap(), (256, 128));
        for bad in ["16", "0x16", "16x", "axb", "5000x16", "16X16"] {
            assert!(parse_size(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_missing_vanilla_texture_is_a_usage_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = vanilla_png(dir.path(), "block/nope", "26.3").unwrap_err();
        assert_eq!(err.kind(), crate::error::ErrorKind::Usage);
        assert!(err.to_string().contains("no texture `block/nope`"), "{err}");
    }
}
