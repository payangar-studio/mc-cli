//! `mod rcon` on a repository made by `mod init`, against a fake RCON server
//! standing for the dev server of `mod run`.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;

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
            "swift-blades",
            "--id=swift_blades",
            "--name=Swift Blades",
            "--package=com.payangar.swiftblades",
            "--side=both-required",
            "--loaders=fabric",
            "--license=MIT",
            "--mc-version=26.3",
        ])
        .assert()
        .success();
    let root = tmp.path().join("swift-blades");
    (tmp, root)
}

/// One RCON packet: its id, type and body.
fn packet(stream: &mut std::net::TcpStream) -> (i32, i32, String) {
    let mut len = [0; 4];
    stream.read_exact(&mut len).unwrap();
    let mut rest = vec![0; i32::from_le_bytes(len) as usize];
    stream.read_exact(&mut rest).unwrap();
    let int = |i: usize| i32::from_le_bytes(rest[i..i + 4].try_into().unwrap());
    let body = String::from_utf8(rest[8..rest.len() - 2].to_vec()).unwrap();
    (int(0), int(4), body)
}

fn reply(stream: &mut std::net::TcpStream, id: i32, body: &str) {
    let mut packet = (body.len() as i32 + 10).to_le_bytes().to_vec();
    packet.extend(id.to_le_bytes());
    packet.extend(0i32.to_le_bytes());
    packet.extend(body.as_bytes());
    packet.extend([0, 0]);
    stream.write_all(&packet).unwrap();
}

/// The human run's server by default, a profile's with `--profile`.
#[test]
fn the_command_reaches_the_dev_server_of_the_run() {
    let (_tmp, root) = init_repo();
    for (run, profile) in [
        (".human", &[][..]),
        ("sodium", &["--profile", "sodium"][..]),
    ] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = root.join("runs").join(run).join("server");
        fs::create_dir_all(&server).unwrap();
        fs::write(
            server.join("server.properties"),
            format!("enable-rcon=true\nrcon.port={port}\nrcon.password=secret\n"),
        )
        .unwrap();
        let got = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (id, _, password) = packet(&mut stream);
            reply(&mut stream, id, "");
            let (id, _, command) = packet(&mut stream);
            reply(&mut stream, id, "Gave 3 [Diamond] to Player");
            (password, command)
        });

        bin(&root)
            .arg("rcon")
            .args(profile)
            .args(["give", "Player", "diamond", "3"])
            .assert()
            .success()
            .stdout("Gave 3 [Diamond] to Player\n");
        assert_eq!(
            got.join().unwrap(),
            ("secret".to_owned(), "give Player diamond 3".to_owned()),
            "{run}"
        );
    }
}

#[test]
fn without_a_dev_server_it_says_how_to_start_one() {
    let (_tmp, root) = init_repo();
    bin(&root)
        .args(["rcon", "list"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("mod run --human"));
}
