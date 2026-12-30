//! `mod port` through the binary: a generated mod moved to a later and to an
//! earlier version, and the refusals that leave the repository as it was. The
//! port to a fixture version table is tested in the module
//! (`src/cli/port.rs`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Process;

use assert_cmd::Command;
use mc_mod::model::socle::{SocleConfig, SocleLock};
use mc_mod::socle::SOCLE;
use mc_mod::versions;
use predicates::prelude::*;

/// The binary without a terminal, with a machine configuration of its own.
fn bin(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("mod").unwrap();
    cmd.current_dir(dir)
        .env_remove("RUST_LOG")
        .env("XDG_CONFIG_HOME", dir.join(".machine-config"));
    cmd
}

/// Runs git in `dir`, which must succeed; its stdout without the trailing
/// newline.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Process::new("git")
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

/// A mod generated on `minecraft`, committed on the branch named after it.
fn mod_on(minecraft: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    bin(tmp.path())
        .args(["init", "swift-blades"])
        .args([
            "--id=swift_blades",
            "--name=Swift Blades",
            "--package=com.payangar.swiftblades",
            "--side=both-required",
            "--loaders=fabric,neoforge",
            "--license=MIT",
        ])
        .arg(format!("--mc-version={minecraft}"))
        .assert()
        .success();
    let root = tmp.path().join("swift-blades");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    assert_eq!(git(&root, &["branch", "--show-current"]), minecraft);
    (tmp, root)
}

/// Every socle file of `root` with its contents, by path.
fn socle_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let lock = SocleLock::load(&SOCLE, root).unwrap();
    lock.files
        .into_iter()
        .map(|f| (f.path.clone(), fs::read(root.join(&f.path)).unwrap()))
        .collect()
}

/// The new branch holds the socle a mod created on that version gets, and the
/// mod's own files as they were, whichever way the port goes. 26.2 and 26.3
/// have the same library: only the settings change between them.
#[test]
fn port_lays_down_the_socle_of_the_version() {
    for (from, to, other_library) in [("26.3", "26.4.1", true), ("26.3", "26.2", false)] {
        let (_tmp, root) = mod_on(from);
        let head = git(&root, &["rev-parse", "HEAD"]);

        let pinned = |minecraft| versions::of(minecraft).unwrap().versions();
        let changes = pinned(from).changes(&pinned(to));
        assert!(changes.contains(&format!("  minecraft: {from} -> {to}\n")));
        bin(&root)
            .args(["port", to])
            .assert()
            .success()
            .stdout(predicate::str::starts_with(format!(
                "Created branch {to} from {from}, with the shared library for Minecraft {to} and these versions in .mod/socle.toml:\n{changes}Nothing is committed.",
            )));

        assert_eq!(git(&root, &["branch", "--show-current"]), to);
        assert_eq!(git(&root, &["rev-parse", "HEAD"]), head);
        assert_eq!(git(&root, &["rev-parse", from]), head);
        let (_fresh, fresh) = mod_on(to);
        assert_eq!(socle_files(&root), socle_files(&fresh), "{from} -> {to}");
        assert_eq!(
            fs::read_to_string(root.join(".mod/socle.toml")).unwrap(),
            fs::read_to_string(fresh.join(".mod/socle.toml")).unwrap()
        );
        let changed = git(&root, &["status", "--porcelain", "--untracked-files=all"]);
        assert_eq!(
            changed.contains("/vendor/gui/game/Game.java"),
            other_library,
            "{changed}"
        );
        for line in changed.lines() {
            let path = &line[3..];
            assert!(
                path.starts_with(".mod/") || path.contains("/vendor/"),
                "{changed}"
            );
        }
    }
}

/// The table of the CLI only knows released versions: an unknown one is a
/// usage error that leaves the repository untouched.
#[test]
fn an_unknown_version_says_to_update_mc_cli() {
    let (_tmp, root) = mod_on("26.3");

    bin(&root)
        .args(["port", "1.21.1"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "Minecraft 1.21.1 is not supported by this mc-cli",
        ))
        .stderr(predicate::str::contains("26.3"))
        .stderr(predicate::str::contains("update mc-cli"));

    assert_eq!(git(&root, &["branch", "--list"]), "* 26.3\n  design");
    assert_eq!(git(&root, &["status", "--porcelain"]), "");
}

#[test]
fn the_version_the_mod_is_on_is_refused() {
    let (_tmp, root) = mod_on("26.3");

    bin(&root)
        .args(["port", "26.3"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("already on Minecraft 26.3"));
    assert_eq!(git(&root, &["branch", "--list"]), "* 26.3\n  design");
}

/// The versions of the CLI's table go with the build of its own socle: an
/// older `build-logic/` might not build them, so `mod update` comes first.
#[test]
fn an_older_socle_is_refused_until_mod_update() {
    let (_tmp, root) = mod_on("26.2");
    let mut config = SocleConfig::load(&SOCLE, &root).unwrap();
    config.version = "0.0.1".into();
    config.save(&SOCLE, &root).unwrap();
    git(&root, &["commit", "-q", "-am", "edit"]);

    bin(&root)
        .args(["port", "26.3"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "error: this repository uses socle 0.0.1",
        ))
        .stderr(predicate::str::contains(
            "run `mod update`, commit, then rerun `mod port 26.3`",
        ));

    assert_eq!(git(&root, &["branch", "--list"]), "* 26.2\n  design");
    assert_eq!(git(&root, &["status", "--porcelain"]), "");
}

#[test]
fn uncommitted_changes_are_refused() {
    let (_tmp, root) = mod_on("26.2");
    fs::write(root.join("mod.toml"), "changed\n").unwrap();
    fs::write(root.join("notes.txt"), "wip\n").unwrap();

    bin(&root)
        .args(["port", "26.3"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "uncommitted changes:\n M mod.toml\n?? notes.txt",
        ));

    assert_eq!(git(&root, &["branch", "--list"]), "* 26.2\n  design");
}

#[test]
fn an_existing_branch_is_refused() {
    let (_tmp, root) = mod_on("26.2");
    git(&root, &["branch", "26.3"]);

    bin(&root)
        .args(["port", "26.3"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("branch 26.3 already exists"));

    assert_eq!(git(&root, &["branch", "--show-current"]), "26.2");
    assert_eq!(git(&root, &["status", "--porcelain"]), "");
}

#[test]
fn the_skill_is_posed_and_cited_in_the_agents_block() {
    let (_tmp, root) = mod_on("26.3");
    let skill = fs::read_to_string(root.join(".claude/skills/mod-port/SKILL.md")).unwrap();
    assert!(skill.starts_with("---\nname: mod-port\n"), "{skill}");
    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents.contains("`mod port <version>`"), "{agents}");
    assert!(agents.contains("`mod-port` skill"), "{agents}");
}
