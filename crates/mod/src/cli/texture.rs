//! `mod texture`: a texture a person draws in their editor, or reworks from
//! an agent's draft. The CLI prepares the source (vanilla layers and
//! references, the editor set up for pixel art), carries drafts into it and
//! the image back, then writes the PNG into the mod's assets. The editor is
//! the person's, `[textures]` of the machine configuration; the socle's
//! `mod-texture` skill drives the commands.

use std::path::{Path, PathBuf};

use clap::Subcommand;
use mc_core::fetch::Http;
use mc_core::orca::Orca;
use mc_core::textures::sprite::Sprite;
use mc_core::textures::{self, EditorKind, NewSource, kra, vanilla};
use mc_core::{claude, machine_config};

use crate::context::Context;
use crate::error::{Context as _, Error, Result};
use crate::model::mod_toml::ModToml;
use crate::model::socle::SocleConfig;
use crate::socle::SOCLE;
use crate::textures::{check_name, png, shown, source, texture_of, view as view_png, worker_spec};

/// The size of a new source, that of a vanilla block or item.
const DEFAULT_SIZE: (u32, u32) = (16, 16);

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
    /// Open a Claude conversation that drafts a texture and reworks it with the person, in this terminal or, with --worker, in an Orca tab
    Generate(GenerateArgs),
    /// Put a draft on a new layer of a texture's source in the person's editor, and hide the previous drafts; a missing source is created
    Draft(DraftArgs),
    /// Print a texture as sprite text, as the editor shows it, saved or not, and write it enlarged to a PNG
    View(ViewArgs),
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

#[derive(Debug, clap::Args)]
pub struct GenerateArgs {
    /// The texture's path under textures/, without extension: block/ruby_ore
    pub texture: String,
    /// What the texture shows, in the person's words
    pub request: String,
    /// Size of a new source, <width>x<height>; 16x16 by default
    #[arg(long)]
    pub size: Option<String>,
    /// A vanilla texture to study before drawing, such as block/diamond_ore; repeatable
    #[arg(long = "reference", value_name = "VANILLA")]
    pub references: Vec<String>,
    /// The editor to draw in; by default the machine configuration's
    #[arg(long = "in", value_name = "EDITOR", value_parser = EditorKind::ALL.map(EditorKind::key))]
    pub editor: Option<String>,
    /// Hand the texture to a Claude agent in a new Orca tab and return at once; an agent running this is woken once the texture is exported
    #[arg(long)]
    pub worker: bool,
}

#[derive(Debug, clap::Args)]
pub struct DraftArgs {
    /// The texture's path under textures/, without extension: block/ruby_ore
    pub texture: String,
    /// The draft: a PNG, or a sprite text (a palette such as `r = #c2304a  note`, a `---` line, one character per pixel, `.` being transparent)
    pub file: PathBuf,
    /// Size of a new source, <width>x<height>; 16x16 by default
    #[arg(long)]
    pub size: Option<String>,
}

#[derive(Debug, clap::Args)]
pub struct ViewArgs {
    /// The texture's path under textures/, without extension: block/ruby_ore
    pub texture: String,
    /// Look at this file, a PNG or a sprite text, as the texture: a draft before it goes to the editor
    #[arg(long, conflicts_with = "vanilla")]
    pub file: Option<PathBuf>,
    /// Look at Minecraft's own texture of that path
    #[arg(long)]
    pub vanilla: bool,
}

pub fn run(args: Args, ctx: &Context) -> Result<()> {
    let root = ctx.require_root()?;
    let editor = textures::preferred(&machine_config::default_path()?)?.editor()?;
    match args.action {
        Action::Open(args) => open(root, args, editor.as_ref()),
        Action::Export(args) => export(root, args, editor.as_ref()),
        Action::Generate(args) => generate(root, args, ctx),
        Action::Draft(args) => draft(root, args, editor.as_ref()),
        Action::View(args) => view(root, args, editor.as_ref()),
    }
}

fn open(root: &Path, args: OpenArgs, editor: &dyn textures::Editor) -> Result<()> {
    check_name(&args.texture, "texture")?;
    for vanilla in args.bases.iter().chain(&args.references) {
        check_name(vanilla, "vanilla texture")?;
    }
    let size = args.size.as_deref().map(parse_size).transpose()?;
    let (index, minecraft) = vanilla_index(root)?;
    let path = source(root, &args.texture);
    let shown = shown(root, &path);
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
                kra::png_size(&bytes).unwrap_or(DEFAULT_SIZE)
            }
            (None, None) => DEFAULT_SIZE,
        };
        editor.create(
            &NewSource {
                path: path.clone(),
                width,
                height,
                layers,
                references,
                background: false,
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
            format!("{} does not exist", shown(root, &path)),
            format!("create it first: `mod texture open {texture}`"),
        ));
    }
    let mod_toml = ModToml::load(root)?;
    let target = png(root, &mod_toml.id, &mod_toml.loaders, &texture);
    editor.export(&path, &target)?;
    println!("exported {}", shown(root, &target));
    Ok(())
}

fn generate(root: &Path, args: GenerateArgs, ctx: &Context) -> Result<()> {
    check_name(&args.texture, "texture")?;
    for vanilla in &args.references {
        check_name(vanilla, "vanilla texture")?;
    }
    args.size.as_deref().map(parse_size).transpose()?;
    // Krita is the only editor so far, so `--in` changes nothing yet.
    if args.worker {
        return hand_over(root, &args, ctx);
    }
    if !ctx.prompt.is_interactive() {
        return Err(Error::usage(
            "`mod texture generate` opens a Claude conversation, which needs an interactive terminal",
            "an agent draws the texture itself: follow the `mod-texture` skill (.claude/skills/mod-texture/SKILL.md), or pass --worker to hand it to another agent in Orca",
        ));
    }
    claude::converse(root, &request(&args))
}

/// Gives the texture to an agent in an Orca tab. An agent supervises it and
/// learns when it is done; for a person, it is a conversation like any other.
fn hand_over(root: &Path, args: &GenerateArgs, ctx: &Context) -> Result<()> {
    let texture = &args.texture;
    let orca = Orca::find("--worker")?;
    if ctx.prompt.is_interactive() {
        // The tab opens in the Orca workspace, which may hold several mods.
        let prompt = format!(
            "{} The mod is in {root}: run every command there; the skill is {root}/.claude/skills/mod-texture/SKILL.md.",
            request(args),
            root = root.display(),
        );
        println!("{}", orca.launch(root, &prompt)?);
        println!("Claude drafts {texture} in a new Orca tab: rework it with Claude there");
        return Ok(());
    }
    let mod_toml = ModToml::load(root)?;
    let target = png(root, &mod_toml.id, &mod_toml.loaders, texture);
    let spec = worker_spec(root, texture);
    if let Some(dir) = spec.parent() {
        std::fs::create_dir_all(dir).context(format!("creating {}", dir.display()))?;
    }
    std::fs::write(&spec, task(root, args, &target))
        .context(format!("writing {}", spec.display()))?;
    let receipt = orca.start_worker(root, &format!("Texture {texture}"), &spec)?;
    println!("{receipt}");
    println!(
        "an agent drafts {texture} in its own Orca tab and reworks it with the person: go on with other work, leave this texture to it"
    );
    Ok(())
}

/// The task of an agent another one started. Orca's own instructions tell it
/// that nobody sees its tab, and to report as soon as it only waits: the
/// task says otherwise.
fn task(root: &Path, args: &GenerateArgs, target: &Path) -> String {
    let texture = &args.texture;
    let source = shown(root, &source(root, texture));
    let target = shown(root, target);
    let mut out = format!(
        "Draft the texture `{texture}` of the Minecraft mod in {root}, rework it with the person, then export it. \
         Run every command from that directory, and follow the `mod-texture` skill \
         ({root}/.claude/skills/mod-texture/SKILL.md).\n\n\
         The request: {request}\n",
        root = root.display(),
        request = args.request,
    );
    if let Some(size) = &args.size {
        out.push_str(&format!("Size: {size}.\n"));
    }
    if !args.references.is_empty() {
        let names = args.references.join("`, `");
        out.push_str(&format!("Vanilla textures to study: `{names}`.\n"));
    }
    out.push_str(&format!(
        "\n\
         The person works with you in this tab: they read what you write here and answer here.\n\
         \n\
         1. Put your draft in their editor with `mod texture draft {texture} <file>`, tell them it is there, and end your turn to wait for their answer. This task asks you to wait: do not report, and do not ask your coordinator, whatever time the person takes.\n\
         2. Make the corrections they ask for, and wait again after each one.\n\
         3. Once they say the texture is good, and only then, run `mod texture export {texture}`.\n\
         4. Report `worker_done`, naming the texture `{texture}` and its PNG `{target}`, and saying that you drafted it. If they give the texture up, report that instead, without exporting.\n\
         \n\
         Other agents work in the same checkout. Write only `{source}`, `{target}` and your drafts in `build/textures/`, and commit nothing: your coordinator does.\n"
    ));
    out
}

/// What the conversation starts with.
fn request(args: &GenerateArgs) -> String {
    let mut out = format!(
        "Follow the `mod-texture` skill to draft the texture `{}` and rework it with me.",
        args.texture
    );
    if let Some(size) = &args.size {
        out.push_str(&format!(" Size: {size}."));
    }
    if !args.references.is_empty() {
        let names = args.references.join("`, `");
        out.push_str(&format!(" Vanilla textures to study: `{names}`."));
    }
    out.push_str(&format!(" My request: {}", args.request));
    out
}

fn draft(root: &Path, args: DraftArgs, editor: &dyn textures::Editor) -> Result<()> {
    check_name(&args.texture, "texture")?;
    let size = args.size.as_deref().map(parse_size).transpose()?;
    let draft = read_sprite(&args.file)?;
    let file = args.file.display();
    if let Some(found) = draft.semi_transparent() {
        return Err(Error::usage(
            format!("{file} has {found}"),
            "make each pixel opaque or fully transparent",
        ));
    }
    let path = source(root, &args.texture);
    let shown = shown(root, &path);
    let exists = path.is_file();
    let expected = if exists {
        if size.is_some() {
            tracing::warn!("{shown} exists: --size applies to a new source only");
        }
        Sprite::from_png(&editor.image(&path)?, &shown)?.size()
    } else {
        size.unwrap_or(DEFAULT_SIZE)
    };
    if draft.size() != expected {
        let ((w, h), (ew, eh)) = (draft.size(), expected);
        return Err(if exists {
            Error::usage(
                format!("{file} is {w}x{h}, {shown} is {ew}x{eh}"),
                "redraw the draft at the source's size",
            )
        } else {
            Error::usage(
                format!("{file} is {w}x{h}, the new source would be {ew}x{eh}"),
                format!("redraw the draft, or pass `--size {w}x{h}` if that is the texture's size"),
            )
        });
    }
    let (index, _) = vanilla_index(root)?;
    if !exists {
        let (width, height) = expected;
        let new = NewSource {
            path: path.clone(),
            width,
            height,
            layers: Vec::new(),
            references: Vec::new(),
            background: true,
        };
        editor.create(&new, &index)?;
    }
    editor.draft(&path, &draft.to_png()?, &index)?;
    println!(
        "{shown} shows the draft on a new layer in {}: read it back with `mod texture view {}` before the next one",
        editor.name(),
        args.texture
    );
    Ok(())
}

/// Prints a sprite text whose comments say what the image is and where the
/// enlarged one was written, so that the output is itself a draft.
fn view(root: &Path, args: ViewArgs, editor: &dyn textures::Editor) -> Result<()> {
    let texture = &args.texture;
    check_name(texture, "texture")?;
    let (sprite, name) = if let Some(file) = &args.file {
        (read_sprite(file)?, format!("draft/{texture}"))
    } else if args.vanilla {
        let (index, minecraft) = vanilla_index(root)?;
        let png = vanilla_png(&index, texture, &minecraft)?;
        (read_sprite(&png)?, format!("vanilla/{texture}"))
    } else {
        let path = source(root, texture);
        let shown = shown(root, &path);
        if !path.is_file() {
            return Err(Error::usage(
                format!("{shown} does not exist"),
                format!(
                    "create it first with `mod texture draft {texture} <file>` or `mod texture open {texture}`; for a texture of Minecraft, add --vanilla"
                ),
            ));
        }
        (
            Sprite::from_png(&editor.image(&path)?, &shown)?,
            format!("mod/{texture}"),
        )
    };
    let png = view_png(root, &name);
    if let Some(dir) = png.parent() {
        std::fs::create_dir_all(dir).context(format!("creating {}", dir.display()))?;
    }
    let block = texture.starts_with("block/");
    std::fs::write(&png, sprite.enlarged(block).to_png()?)
        .context(format!("writing {}", png.display()))?;

    let (width, height) = sprite.size();
    let colors = sprite.colors().len();
    println!("# {name}, {width}x{height}, {colors} color(s)");
    println!("# enlarged: {}", shown(root, &png));
    if let Some(found) = sprite.semi_transparent() {
        println!("# {found}: a draft refuses them");
    }
    match sprite.to_text() {
        Some(text) => print!("{text}"),
        None => println!("# too many colors for a sprite text: look at the enlarged image"),
    }
    Ok(())
}

fn read_sprite(file: &Path) -> Result<Sprite> {
    let shown = file.display().to_string();
    let bytes = std::fs::read(file).map_err(|e| {
        Error::usage(
            format!("cannot read {shown}"),
            "give the path of a PNG or of a sprite text",
        )
        .with_source(e)
    })?;
    Sprite::read(&bytes, &shown)
}

/// The directory of the vanilla textures of the mod's Minecraft version, and
/// that version.
fn vanilla_index(root: &Path) -> Result<(PathBuf, String)> {
    let minecraft = SocleConfig::load(&SOCLE, root)?.init.minecraft;
    let index = vanilla::ensure(&vanilla::machine_cache()?, &minecraft, &Http::new())?;
    Ok((index, minecraft))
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
    fn the_conversation_starts_with_the_skill_and_the_request() {
        let mut args = GenerateArgs {
            texture: "block/ruby_ore".into(),
            request: "a ruby ore, few big gems".into(),
            size: None,
            references: Vec::new(),
            editor: None,
            worker: false,
        };
        assert_eq!(
            request(&args),
            "Follow the `mod-texture` skill to draft the texture `block/ruby_ore` and rework it with me. My request: a ruby ore, few big gems"
        );
        args.size = Some("32x32".into());
        args.references = vec!["block/stone".into(), "block/diamond_ore".into()];
        assert!(request(&args).contains(
            " Size: 32x32. Vanilla textures to study: `block/stone`, `block/diamond_ore`. My request: "
        ));
    }

    #[test]
    fn a_missing_vanilla_texture_is_a_usage_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = vanilla_png(dir.path(), "block/nope", "26.3").unwrap_err();
        assert_eq!(err.kind(), crate::error::ErrorKind::Usage);
        assert!(err.to_string().contains("no texture `block/nope`"), "{err}");
    }
}
