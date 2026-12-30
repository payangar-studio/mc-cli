//! `mod texture` on a repository made by `mod init`, for what runs before
//! the network and the editor: names, sources and the editor preference.
//! Driving Krita is checked by hand, on a machine where it is installed.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;

/// The binary without a terminal, with a machine configuration of its own.
fn bin(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("mod").unwrap();
    cmd.current_dir(dir)
        .env_remove("RUST_LOG")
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
