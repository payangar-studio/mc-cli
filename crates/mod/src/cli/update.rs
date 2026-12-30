//! `mod update`: brings the repository's socle to this CLI's version, through
//! the shared socle mechanics ([`mc_core::socle::Socle::update`]), and its
//! pinned versions to those this CLI pins for the branch's Minecraft version.

use crate::context::Context;
use crate::error::Result;
use crate::model::socle::SocleConfig;
use crate::socle::SOCLE;

#[derive(Debug, clap::Args)]
pub struct Args {
    /// Overwrite socle files edited by hand
    #[arg(long)]
    pub force: bool,
}

pub fn run(args: Args, ctx: &Context) -> Result<()> {
    let root = ctx.require_root_unchecked()?;
    let before = SocleConfig::load(&SOCLE, root)?.init;
    SOCLE.update(root, args.force)?;
    let changes = before.changes(&SocleConfig::load(&SOCLE, root)?.init);
    if !changes.is_empty() {
        print!(
            "Changed these versions in {}:\n{changes}",
            SOCLE.config_path()
        );
    }
    if let Some(warning) = crate::socle::enable_hooks(root) {
        tracing::warn!("{warning}");
    }
    Ok(())
}
