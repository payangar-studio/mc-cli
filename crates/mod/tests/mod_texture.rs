//! `mod texture` on a repository made by `mod init`, for what runs before
//! the network and the editor: names, sources and the editor preference.
//! Driving Krita is checked by hand, on a machine where it is installed.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;

#[cfg(unix)]
#[path = "../../modpack/tests/common/mod.rs"]
mod common;

/// The binary without a terminal, with a machine configuration of its own.
fn bin(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("mod").unwrap();
    cmd.current_dir(dir)
        .env_remove("RUST_LOG")
        .env_remove("ORCA_CLI_COMMAND")
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env_remove("ORCA_DEV_REPO_ROOT")
        .env("XDG_CONFIG_HOME", dir.join(".machine-config"));
    cmd
}

fn init_repo() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    bin(tmp.path())
        .args([
            "init",
            "ruby-mod",
            "--id=ruby_mod",
            "--name=Ruby Mod",
            "--package=com.payangar.rubymod",
            "--side=both-required",
            "--loaders=fabric",
            "--license=MIT",
            "--mc-version=26.3",
        ])
        .assert()
        .success();
    let root = tmp.path().join("ruby-mod");
    (tmp, root)
}

#[test]
fn a_texture_name_that_is_not_a_path_is_a_usage_error() {
    let (tmp, root) = init_repo();
    bin(tmp.path())
        .current_dir(&root)
        .args(["texture", "open", "Block/Ruby.png"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "`Block/Ruby.png` is not a texture path",
        ));
}

#[test]
fn exporting_a_texture_without_source_names_the_command_creating_it() {
    let (tmp, root) = init_repo();
    bin(tmp.path())
        .current_dir(&root)
        .args(["texture", "export", "block/ruby_ore"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "art/textures/block/ruby_ore.kra does not exist",
        ))
        .stderr(predicate::str::contains("mod texture open block/ruby_ore"));
}

#[test]
fn an_unknown_editor_in_the_machine_configuration_is_a_usage_error() {
    let (tmp, root) = init_repo();
    let config = tmp.path().join(".machine-config/minecraft/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, "[textures]\neditor = \"paint\"\n").unwrap();
    bin(tmp.path())
        .current_dir(&root)
        .args(["texture", "export", "block/ruby_ore"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("unknown texture editor `paint`"));
}

#[test]
fn outside_a_mod_repository_the_command_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    bin(tmp.path())
        .args(["texture", "open", "block/ruby_ore"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("not inside a mod repository"));
}

#[test]
fn generating_without_a_terminal_points_to_the_skill() {
    let (tmp, root) = init_repo();
    bin(tmp.path())
        .current_dir(&root)
        .args(["texture", "generate", "block/ruby_ore", "a ruby ore"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("needs an interactive terminal"))
        .stderr(predicate::str::contains("mod-texture/SKILL.md"));
    assert!(root.join(".claude/skills/mod-texture/SKILL.md").is_file());
}

#[test]
fn a_draft_the_source_cannot_take_is_refused_with_its_place() {
    let (tmp, root) = init_repo();
    let row = "aaaaaaaaaaaaaaaa\n";
    for (text, message) in [
        (
            format!("a = #c2304a80\n---\n{}", row.repeat(16)),
            "256 semi-transparent pixel(s), the first at x=0, y=0",
        ),
        (
            format!("a = #c2304a\n---\n{}aaa\n", row.repeat(15)),
            "draft.txt, line 18: the row has 3 pixels",
        ),
        (
            format!("a = #c2304a\n---\n{}", row.repeat(15)),
            "draft.txt is 16x15, the new source would be 16x16",
        ),
    ] {
        fs::write(root.join("draft.txt"), text).unwrap();
        bin(tmp.path())
            .current_dir(&root)
            .args(["texture", "draft", "block/ruby_ore", "draft.txt"])
            .assert()
            .code(2)
            .stderr(predicate::str::contains(message));
    }
    assert!(!root.join("art").exists());
}

#[test]
fn a_draft_is_looked_at_before_it_goes_to_the_editor() {
    let (tmp, root) = init_repo();
    fs::write(root.join("draft.txt"), "r = #c2304a  ruby\n---\nr.\n.r\n").unwrap();
    let output = bin(tmp.path())
        .current_dir(&root)
        .args(["texture", "view", "block/ruby_ore", "--file", "draft.txt"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "# enlarged: build/textures/view/draft/block/ruby_ore.png\na = #c2304a\n---\na.\n.a\n",
        ))
        .get_output()
        .stdout
        .clone();
    let png = fs::read(root.join("build/textures/view/draft/block/ruby_ore.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    // What it prints is itself a draft.
    fs::write(root.join("again.txt"), output).unwrap();
    bin(tmp.path())
        .current_dir(&root)
        .args(["texture", "view", "block/ruby_ore", "--file", "again.txt"])
        .assert()
        .success();
}

#[test]
fn viewing_a_texture_without_source_names_the_ways_to_have_one() {
    let (tmp, root) = init_repo();
    bin(tmp.path())
        .current_dir(&root)
        .args(["texture", "view", "block/ruby_ore"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "art/textures/block/ruby_ore.kra does not exist",
        ))
        .stderr(predicate::str::contains("--vanilla"));
}

const HAND_OVER: [&str; 5] = [
    "texture",
    "generate",
    "block/ruby_ore",
    "a ruby ore, few big gems",
    "--worker",
];

/// Orca played by a script that writes its arguments, one per line, to
/// `orca-args`, then runs `end`.
#[cfg(unix)]
fn fake_orca(dir: &Path, end: &str) -> PathBuf {
    let orca = dir.join("fake-orca");
    let args = dir.join("orca-args");
    common::write_executable(
        &orca,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{end}\n",
            args.display()
        ),
    );
    orca
}

#[cfg(unix)]
#[test]
fn an_agent_hands_a_texture_to_a_worker_it_supervises() {
    let (tmp, root) = init_repo();
    let orca = fake_orca(tmp.path(), "echo 'the receipt'");
    bin(tmp.path())
        .current_dir(&root)
        .env("ORCA_CLI_COMMAND", &orca)
        .args(HAND_OVER)
        .args(["--size", "32x32", "--reference", "block/diamond_ore"])
        .assert()
        .success()
        .stdout(predicate::str::contains("the receipt"));

    let root = fs::canonicalize(&root).unwrap();
    let spec = root.join("build/textures/worker/block/ruby_ore.md");
    let args = fs::read_to_string(tmp.path().join("orca-args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "orchestration",
            "worker-start",
            "--environment",
            "local",
            "--worktree",
            "current",
            "--agent",
            "claude",
            "--keep-open",
            "--task-title",
            "Texture block/ruby_ore",
            "--spec-file",
            spec.to_str().unwrap(),
        ]
    );
    let spec = fs::read_to_string(spec).unwrap();
    for part in [
        root.to_str().unwrap(),
        "a ruby ore, few big gems",
        "Size: 32x32.",
        "`block/diamond_ore`",
        "art/textures/block/ruby_ore.kra",
        "fabric/src/main/resources/assets/ruby_mod/textures/block/ruby_ore.png",
        "commit nothing",
    ] {
        assert!(spec.contains(part), "{part} is missing from:\n{spec}");
    }
}

#[cfg(unix)]
#[test]
fn what_orca_says_of_a_failed_start_is_shown() {
    let (tmp, root) = init_repo();
    let orca = fake_orca(
        tmp.path(),
        "echo 'run it again with --retry-request 7' >&2; exit 1",
    );
    bin(tmp.path())
        .current_dir(&root)
        .env("ORCA_CLI_COMMAND", &orca)
        .args(HAND_OVER)
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "run it again with --retry-request 7",
        ));
}

#[test]
fn handing_a_texture_over_without_orca_says_the_option_needs_it() {
    let (tmp, root) = init_repo();
    bin(tmp.path())
        .current_dir(&root)
        .env("PATH", tmp.path())
        .args(HAND_OVER)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--worker needs Orca"));
    assert!(!root.join("build").exists());
}
