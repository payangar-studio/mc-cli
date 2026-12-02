//! `mod rcon`: a command on the dev server a `mod run --server` or `--human`
//! started, through RCON, such as setting up a scene before a person plays
//! it. Prints the server's answer.

use crate::context::Context;
use crate::error::{Error, Result};
use crate::model::test_profile;
use crate::run::{self, ONE_SHOT, RUNS, SERVER_DIR, files};

#[derive(Debug, clap::Args)]
pub struct Args {
    /// The test profile the server runs with; the one-shot run when absent
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// The server command, without its slash, such as `give Player diamond 3`
    #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
}

pub fn run(args: Args, ctx: &Context) -> Result<()> {
    let root = ctx.require_root()?;
    let name = match &args.profile {
        Some(name) => {
            test_profile::check_name(name)?;
            name.as_str()
        }
        None => ONE_SHOT,
    };
    let dir = root.join(RUNS).join(name).join(SERVER_DIR);
    let start = match &args.profile {
        Some(name) => format!("mod run --profile {name} --human"),
        None => "mod run --human".to_owned(),
    };
    let (Some(port), Some(password)) = (files::rcon_port(&dir), files::rcon_password(&dir)) else {
        return Err(Error::usage(
            format!("no dev server in {}", dir.display()),
            format!("start one with `{start}`, or pass the --profile it runs with"),
        ));
    };
    let command = args.command.join(" ");
    let answer = run::rcon::command(port, &password, &command).map_err(|e| {
        Error::usage(
            format!("cannot reach the dev server of {} ({e})", dir.display()),
            format!(
                "start it with `{start}` and wait for its `Done`, or pass the --profile it runs with"
            ),
        )
    })?;
    println!("{answer}");
    Ok(())
}
