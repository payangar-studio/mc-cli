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
        .stderr(predicate::str::contains(format!(
            "{} does not exist",
            ["art", "textures", "block", "ruby_ore.kra"]
                .iter()
                .collect::<PathBuf>()
                .display()
        )))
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
