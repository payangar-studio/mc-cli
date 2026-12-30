//! `mod port <version>`: moves the mod to another Minecraft version, on a new
//! branch named after it, with the versions the socle pins for it and the
//! shared library written for it. The mod's code that breaks is fixed
//! afterwards, with the socle's `mod-port` skill.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::context::Context;
use crate::error::{Context as _, Error, Result};
use crate::model::socle::{SocleConfig, SocleLock, Versions};
use crate::socle::SOCLE;
use crate::versions::{self, Pinned};

#[derive(Debug, clap::Args)]
pub struct Args {
    /// Minecraft version to port the mod to, which names the new branch
    pub version: String,
}

pub fn run(args: Args, ctx: &Context) -> Result<()> {
    let root = ctx.require_root()?;
    let ported = port(root, &args.version, versions::SUPPORTED)?;
    print!("{}", summary(&args.version, &ported));
    Ok(())
}

/// What [`port`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ported {
    /// The branch the new one starts from.
    from_branch: String,
    from: Versions,
    to: Versions,
}

/// Ports the mod at `root` to Minecraft `target`, whose versions come from
/// `table`: lays the socle down again with the versions pinned for `target`
/// and the shared library for it, then creates the branch `target` from the
/// current commit and switches to it. Touches none of the mod's own files and
/// commits nothing.
///
/// The socle must be this CLI's, with no file edited by hand: the versions of
/// `table` go with the build it lays down. Branches are looked up locally and
/// among the remote-tracking branches, without fetching.
fn port(root: &Path, target: &str, table: &[Pinned]) -> Result<Ported> {
    let pinned = table.iter().find(|p| p.minecraft == target).ok_or_else(|| {
        let supported: Vec<&str> = table.iter().map(|p| p.minecraft).collect();
        Error::usage(
            format!(
                "Minecraft {target} is not supported by this mc-cli ({}), which supports: {}",
                SOCLE.version,
                supported.join(", ")
            ),
            format!(
                "update mc-cli to a release that supports Minecraft {target}, then rerun `mod port {target}`"
            ),
        )
    })?;
    let config = SocleConfig::load(&SOCLE, root)?;
    if config.version != SOCLE.version {
        return Err(Error::usage(
            format!(
                "this repository uses socle {}, but the versions this mc-cli pins go with the build of socle {}",
                config.version, SOCLE.version
            ),
            format!("run `mod update`, commit, then rerun `mod port {target}`"),
        ));
    }
    if config.init.minecraft == target {
        return Err(Error::usage(
            format!("the mod is already on Minecraft {target}"),
            "pass another Minecraft version",
        ));
    }

    let from_branch = git(root, &["branch", "--show-current"])?;
    let from_branch = if from_branch.is_empty() {
        git(root, &["rev-parse", "--short", "HEAD"])?
    } else {
        from_branch
    };
    let changed = git(root, &["status", "--porcelain"])?;
    if !changed.is_empty() {
        return Err(Error::usage(
            format!("the working tree has uncommitted changes:\n{changed}"),
            format!(
                "commit or stash them on {from_branch}, then rerun `mod port {target}`: they would move to the new branch"
            ),
        ));
    }
    if git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{target}"),
        ],
    )
    .is_ok()
    {
        return Err(Error::usage(
            format!("branch {target} already exists"),
            format!("the mod is already ported: `git switch {target}`"),
        ));
    }
    let remote = git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            &format!("refs/remotes/*/{target}"),
        ],
    )?;
    if let Some(remote) = remote.lines().next() {
        let name = remote.strip_suffix(&format!("/{target}")).unwrap_or(remote);
        return Err(Error::usage(
            format!("branch {target} already exists on {name} ({remote})"),
            format!("the mod is already ported: `git switch {target}`"),
        ));
    }

    let to = pinned.versions();
    let old = SocleLock::load(&SOCLE, root)?;
    let files = SOCLE.files_in(root, &to)?;
    if let Some(what) = SOCLE.overwrites(root, &old, &files)? {
        return Err(Error::blocked(
            what,
            format!(
                "move your changes out of these files, run `mod update --force` to restore the socle's own, commit, then rerun `mod port {target}`"
            ),
        ));
    }

    // The socle is laid down first: `git switch --create` carries it to the
    // new branch, and a failed write leaves no branch behind.
    let created: Vec<PathBuf> = files
        .iter()
        .map(|t| root.join(&t.path))
        .filter(|path| !path.exists())
        .collect();
    let laid_down = SOCLE
        .lay_down(root, &old, &files, to.clone())
        .and_then(|_| {
            git_or(root, &["switch", "--quiet", "--create", target], |what| {
                Error::internal(
                    what,
                    format!(
                        "the files are left as they were; fix the error above, then rerun `mod port {target}`"
                    ),
                )
            })
        });
    if let Err(err) = laid_down {
        restore(root, &created)?;
        return Err(err);
    }
    Ok(Ported {
        from_branch,
        from: config.init,
        to,
    })
}

/// Puts the files of the mod at `root` back as they are in the last commit,
/// without the `created` ones: the working tree was clean before.
fn restore(root: &Path, created: &[PathBuf]) -> Result<()> {
    for path in created.iter().filter(|p| p.exists()) {
        std::fs::remove_file(path).context(format!("removing {}", path.display()))?;
    }
    git_or(root, &["restore", "--", "."], |what| {
        Error::internal(
            what,
            "`mod port` stopped halfway: run `git restore .` to put the files back, then rerun it",
        )
    })?;
    Ok(())
}

/// What `mod port` prints once the mod is ported to `target`.
fn summary(target: &str, ported: &Ported) -> String {
    format!(
        "Created branch {target} from {}, with the shared library for Minecraft {target} and these versions in {}:\n{}\
         Nothing is committed. Build with `./gradlew build`, then follow the `mod-port` skill to fix what breaks.\n",
        ported.from_branch,
        SOCLE.config_path(),
        ported.from.changes(&ported.to),
    )
}

/// Runs git in `root` for a check made before any change: a failure means the
/// mod is not a git repository `mod port` can work in.
fn git(root: &Path, args: &[&str]) -> Result<String> {
    git_or(root, args, |what| {
        Error::usage(
            what,
            "the mod must be a git repository with at least one commit; fix the error above, then rerun `mod port`",
        )
    })
}

/// Runs git in `root`: its stdout without the trailing newline, or the error
/// `failed` makes of what went wrong.
fn git_or(root: &Path, args: &[&str], failed: impl FnOnce(String) -> Error) -> Result<String> {
    let command = format!("git {}", args.join(" "));
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| {
            Error::internal(
                format!("could not run `{command}`"),
                "install git, then rerun `mod port`",
            )
            .with_source(e)
        })?;
    if !output.status.success() {
        return Err(failed(format!(
            "`{command}` failed in {}: {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::model::mod_toml::{Loader, ModToml, Side};

    /// A version table with the version the fixture mod is on and a later one,
    /// each with its own `Game.java` in the shared library.
    const TABLE: &[Pinned] = &[
        Pinned {
            minecraft: "26.4.1",
            fabric_loader: "0.21.0",
            fabric_api: "0.170.0+26.4.1",
            loom: "1.20.1",
            neoforge: "26.4.1.7",
            moddevgradle: "2.0.150",
            modmenu: "21.1.0",
            sponge_mixin: "0.17.6+mixin.0.8.7",
            mixinextras: "0.5.6",
            mod_publish_plugin: "2.2.1",
        },
        Pinned {
            minecraft: "26.3",
            fabric_loader: "0.20.1",
            fabric_api: "0.166.2+26.3",
            loom: "1.19.4",
            neoforge: "26.3.0.113",
            moddevgradle: "2.0.148",
            modmenu: "21.0.1",
            sponge_mixin: "0.17.4+mixin.0.8.7",
            mixinextras: "0.5.5",
            mod_publish_plugin: "2.2.1",
        },
    ];

    /// Runs git in `dir`, which must succeed; its stdout without the
    /// trailing newline.
    fn sh_git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
    }

    /// The library file that differs between the versions of [`TABLE`].
    const GAME: &str = "fabric/src/client/java/com/example/blades/vendor/gui/game/Game.java";

    /// A mod on branch `26.3`, committed.
    fn mod_on_26_3() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        sh_git(root, &["init", "-q", "-b", "26.3"]);
        let module = ModToml {
            id: "blades".into(),
            name: "Blades".into(),
            package: "com.example.blades".into(),
            side: Side::Client,
            loaders: vec![Loader::Fabric],
            license: "MIT".into(),
            dependencies: Vec::new(),
        };
        crate::socle::init(root, &module, TABLE[1].versions()).unwrap();
        // The mod's hooks would check the fixture's own commits.
        sh_git(root, &["config", "core.hooksPath", "no-hooks"]);
        sh_git(root, &["add", "-A"]);
        sh_git(root, &["commit", "-q", "-m", "init"]);
        dir
    }

    fn read(root: &Path, path: &str) -> String {
        std::fs::read_to_string(root.join(path)).unwrap()
    }

    #[test]
    fn port_creates_the_version_branch_with_its_versions_and_library() {
        let dir = mod_on_26_3();
        let root = dir.path();
        let head = sh_git(root, &["rev-parse", "HEAD"]);
        let game = read(root, GAME);

        let ported = port(root, "26.4.1", TABLE).unwrap();

        assert_eq!(ported.from_branch, "26.3");
        assert_eq!(ported.from, TABLE[1].versions());
        assert_eq!(ported.to, TABLE[0].versions());
        // The new branch starts from the old one, which is left as it was.
        assert_eq!(sh_git(root, &["branch", "--show-current"]), "26.4.1");
        assert_eq!(sh_git(root, &["rev-parse", "HEAD"]), head);
        assert_eq!(sh_git(root, &["rev-parse", "26.3"]), head);
        // Only the socle changes, and it is whole.
        assert_ne!(read(root, GAME), game);
        let changed = sh_git(root, &["status", "--porcelain", "--untracked-files=all"]);
        for line in changed.lines() {
            let path = &line[3..];
            assert!(
                path.starts_with(".mod/") || path.contains("/vendor/"),
                "{changed}"
            );
        }
        let lock = SocleLock::load(&SOCLE, root).unwrap();
        assert!(SOCLE.edited_by_hand(root, &lock).unwrap().is_empty());
        let files = SOCLE.files_in(root, &TABLE[0].versions()).unwrap();
        assert!(
            files
                .iter()
                .all(|f| lock.files.iter().any(|l| l.path == f.path))
        );
        let after = SocleConfig::load(&SOCLE, root).unwrap();
        assert_eq!(after.version, SOCLE.version);
        assert_eq!(after.init, TABLE[0].versions());
        let text = read(root, &SOCLE.config_path());
        assert!(text.contains("minecraft = \"26.4.1\""), "{text}");
        assert!(text.contains("fabric-api = \"0.170.0+26.4.1\""), "{text}");
    }

    /// The port writes the library over the one there: a hand edit in it
    /// stops the port, as it stops `mod update`.
    #[test]
    fn a_library_edited_by_hand_is_refused() {
        let dir = mod_on_26_3();
        let root = dir.path();
        std::fs::write(root.join(GAME), "// mine\n").unwrap();
        sh_git(root, &["commit", "-q", "-a", "-m", "edit"]);

        let err = port(root, "26.4.1", TABLE).unwrap_err();

        assert_eq!(err.kind(), ErrorKind::Blocked, "{err}");
        assert!(err.to_string().contains(GAME), "{err}");
        assert!(err.hint().contains("mod update --force"), "{}", err.hint());
        assert_eq!(read(root, GAME), "// mine\n");
        assert_eq!(sh_git(root, &["branch", "--list"]), "* 26.3");
    }

    /// The socle is written before the branch is created: a failed write
    /// leaves no branch behind that would make a rerun say "already ported",
    /// and none of the files written before it.
    #[test]
    fn a_failed_write_creates_no_branch() {
        let dir = mod_on_26_3();
        let root = dir.path();
        // The settings are written last, through `socle.toml.tmp`; an empty
        // directory there makes the write fail and is invisible to git.
        std::fs::create_dir(root.join(".mod/socle.toml.tmp")).unwrap();

        port(root, "26.4.1", TABLE).unwrap_err();

        assert_eq!(sh_git(root, &["branch", "--list"]), "* 26.3");
        assert_eq!(sh_git(root, &["status", "--porcelain"]), "");
    }

    /// A branch that git cannot create is not a usage error, and leaves the
    /// files as they were.
    #[test]
    fn a_failed_branch_creation_restores_the_files() {
        let dir = mod_on_26_3();
        let root = dir.path();
        // `26.4.1/fix` keeps git from creating `26.4.1`.
        sh_git(root, &["branch", "26.4.1/fix"]);

        let err = port(root, "26.4.1", TABLE).unwrap_err();

        assert_eq!(err.kind(), ErrorKind::Internal, "{err}");
        assert!(err.to_string().contains("git switch"), "{err}");
        assert!(!err.hint().contains("git repository"), "{err}");
        assert_eq!(sh_git(root, &["branch", "--show-current"]), "26.3");
        assert_eq!(sh_git(root, &["status", "--porcelain"]), "");
    }

    /// A branch of the version fetched from any remote means the mod is
    /// already ported.
    #[test]
    fn a_remote_tracking_branch_is_refused() {
        let dir = mod_on_26_3();
        let root = dir.path();
        sh_git(
            root,
            &["update-ref", "refs/remotes/upstream/26.4.1", "HEAD"],
        );

        let err = port(root, "26.4.1", TABLE).unwrap_err();

        assert_eq!(err.kind(), ErrorKind::Usage);
        assert!(
            err.to_string()
                .contains("branch 26.4.1 already exists on upstream"),
            "{err}"
        );
        assert_eq!(sh_git(root, &["branch", "--list"]), "* 26.3");
    }

    #[test]
    fn the_summary_names_both_branches_and_each_changed_version() {
        let dir = mod_on_26_3();
        let ported = port(dir.path(), "26.4.1", TABLE).unwrap();

        assert_eq!(
            summary("26.4.1", &ported),
            "Created branch 26.4.1 from 26.3, with the shared library for Minecraft 26.4.1 and these versions in .mod/socle.toml:\n\
             \x20 minecraft: 26.3 -> 26.4.1\n\
             \x20 fabric-loader: 0.20.1 -> 0.21.0\n\
             \x20 fabric-api: 0.166.2+26.3 -> 0.170.0+26.4.1\n\
             \x20 loom: 1.19.4 -> 1.20.1\n\
             \x20 neoforge: 26.3.0.113 -> 26.4.1.7\n\
             \x20 moddevgradle: 2.0.148 -> 2.0.150\n\
             \x20 modmenu: 21.0.1 -> 21.1.0\n\
             \x20 sponge-mixin: 0.17.4+mixin.0.8.7 -> 0.17.6+mixin.0.8.7\n\
             \x20 mixinextras: 0.5.5 -> 0.5.6\n\
             Nothing is committed. Build with `./gradlew build`, then follow the `mod-port` skill to fix what breaks.\n"
        );
    }
}
