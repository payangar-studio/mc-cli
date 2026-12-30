//! Integration tests of `mod init` and `mod update`, in temporary directories.
//! The builds of the generated project are in `gradle_build.rs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Process;

use assert_cmd::Command;
use mc_mod::model::mod_toml::{Loader, ModToml, Side};
use mc_mod::model::socle::{LockedFile, LockedKind, SocleConfig, SocleLock};
use mc_mod::model::{sha256_bytes, sha256_file};
use mc_mod::socle::{SOCLE, library};
use mc_mod::versions;
use predicates::prelude::*;

const INIT_ARGS: &[&str] = &[
    "--id=swift_blades",
    "--name=Swift Blades",
    "--package=com.payangar.swiftblades",
    "--side=both-required",
    "--loaders=fabric,neoforge",
    "--license=MIT",
    "--mc-version=26.3",
];

/// The binary without a terminal (assert_cmd pipes stdin and stdout), with a
/// machine configuration of its own.
fn bin(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("mod").unwrap();
    cmd.current_dir(dir)
        .env_remove("RUST_LOG")
        .env("XDG_CONFIG_HOME", dir.join(".machine-config"));
    cmd
}

/// A fresh repository in `<tmp>/swift-blades`.
fn init_repo() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    bin(tmp.path())
        .arg("init")
        .arg("swift-blades")
        .args(INIT_ARGS)
        .assert()
        .success()
        .stdout(predicate::str::contains("Created mod `Swift Blades`"));
    let root = tmp.path().join("swift-blades");
    (tmp, root)
}

/// Pretends the repository was written by an older CLI, so that `update` runs.
fn make_older(root: &Path) {
    let mut config = SocleConfig::load(&SOCLE, root).unwrap();
    config.version = "0.0.1".into();
    config.save(&SOCLE, root).unwrap();
}

#[test]
fn init_creates_a_complete_repository() {
    let (_tmp, root) = init_repo();
    for path in [
        "mod.toml",
        ".mod/socle.toml",
        ".mod/socle.lock",
        ".gitignore",
        "settings.gradle.kts",
        "gradlew",
        "gradle/wrapper/gradle-wrapper.jar",
        "build-logic/build.gradle.kts",
        "common/build.gradle.kts",
        "fabric/build.gradle.kts",
        "neoforge/build.gradle.kts",
        "common/src/main/java/com/payangar/swiftblades/CommonEntrypoint.java",
        "common/src/client/java/com/payangar/swiftblades/client/ClientEntrypoint.java",
        "page/page.toml",
        "changelogs/README.md",
    ] {
        assert!(root.join(path).is_file(), "{path} missing");
    }

    let module = ModToml::load(&root).unwrap();
    assert_eq!(module.id, "swift_blades");
    assert_eq!(module.side, Side::BothRequired);
    assert_eq!(module.loaders, [Loader::Fabric, Loader::Neoforge]);
    assert_eq!(module.dependencies[0].id, "fabric-api");

    let config = SocleConfig::load(&SOCLE, &root).unwrap();
    assert_eq!(config.version, SOCLE.cli_version().to_string());
    assert_eq!(config.init.minecraft, "26.3");
    assert!(config.init.fabric_api.ends_with("+26.3"));

    let lock = SocleLock::load(&SOCLE, &root).unwrap();
    assert_eq!(
        lock.files.len(),
        SOCLE.socle_files().len()
            + SOCLE.socle_blocks().len()
            + library::files(&module, "26.3").unwrap().len()
    );
    assert!(SOCLE.edited_by_hand(&root, &lock).unwrap().is_empty());
    // The mod's own files are not the socle's.
    assert!(lock.files.iter().all(|f| f.path != "mod.toml"));

    let branch = Process::new("git")
        .args(["branch", "--show-current"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&branch.stdout).trim(), "26.3");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(root.join("gradlew"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "gradlew is not executable");
    }
}

/// Each supported version gets its own versions, library and skeleton.
#[test]
fn init_lays_down_a_mod_for_each_supported_version() {
    for pinned in versions::SUPPORTED {
        let tmp = tempfile::tempdir().unwrap();
        let args = INIT_ARGS.iter().filter(|a| !a.starts_with("--mc-version"));
        bin(tmp.path())
            .arg("init")
            .args(args)
            .arg(format!("--mc-version={}", pinned.minecraft))
            .assert()
            .success();
        let root = tmp.path();
        let config = SocleConfig::load(&SOCLE, root).unwrap();
        assert_eq!(config.init, pinned.versions());
        let module = ModToml::load(root).unwrap();
        for file in library::files(&module, pinned.minecraft).unwrap() {
            assert_eq!(
                fs::read(root.join(&file.path)).unwrap(),
                *file.contents,
                "{} on {}",
                file.path,
                pinned.minecraft
            );
        }
        let lock = SocleLock::load(&SOCLE, root).unwrap();
        assert!(SOCLE.edited_by_hand(root, &lock).unwrap().is_empty());
    }
}

#[test]
fn init_takes_the_package_from_the_machine_configuration() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join(".machine-config/minecraft");
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("config.toml"),
        "[identity]\npackage = \"com.payangar\"\n",
    )
    .unwrap();
    let args = INIT_ARGS.iter().filter(|a| !a.starts_with("--package"));
    bin(tmp.path()).arg("init").args(args).assert().success();
    let module = ModToml::load(tmp.path()).unwrap();
    assert_eq!(module.package, "com.payangar.swiftblades");
}

#[test]
fn init_without_a_terminal_names_the_missing_argument() {
    let tmp = tempfile::tempdir().unwrap();
    for missing in [
        "--id",
        "--name",
        "--package",
        "--side",
        "--loaders",
        "--license",
        "--mc-version",
    ] {
        let args = INIT_ARGS.iter().filter(|a| !a.starts_with(missing));
        bin(tmp.path())
            .arg("init")
            .args(args)
            .assert()
            .code(2)
            .stderr(predicate::str::contains(format!("pass {missing}")));
    }
    assert!(!tmp.path().join(".mod").exists());
}

#[test]
fn init_refuses_bad_values() {
    for (bad, message) in [
        ("--id=Swift", "not a valid mod id"),
        ("--package=Com.Payangar", "not a valid Java package"),
        ("--side=everywhere", "unknown side"),
        ("--loaders=forge", "unknown loader"),
        ("--mc-version=1.21.1", "not supported"),
        ("--name=", "pass --name"),
        ("--license= ", "pass --license"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let name = bad.split('=').next().unwrap();
        let args = INIT_ARGS.iter().filter(|a| !a.starts_with(name));
        bin(tmp.path())
            .arg("init")
            .args(args)
            .arg(bad)
            .assert()
            .code(2)
            .stderr(predicate::str::contains(message));
        assert!(!tmp.path().join(".mod").exists(), "{bad}");
    }
}

#[test]
fn init_refuses_an_existing_socle() {
    let (_tmp, root) = init_repo();
    bin(&root)
        .arg("init")
        .args(INIT_ARGS)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("already holds a mod socle"));
}

/// An init that stopped before writing the socle settings left `.mod/` without
/// its marker: the directory is not a mod repository yet, and init resumes.
#[test]
fn init_resumes_after_an_interrupted_init() {
    let (_tmp, root) = init_repo();
    fs::remove_file(root.join(".mod/socle.toml")).unwrap();
    bin(&root).arg("init").args(INIT_ARGS).assert().success();
    assert!(root.join(".mod/socle.toml").is_file());
}

#[test]
fn init_refuses_to_overwrite_existing_build_files_unless_forced() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("swift-blades");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("gradle.properties"), "mod_version=1.4.2\n").unwrap();
    fs::write(root.join("settings.gradle.kts"), "// mine\n").unwrap();
    let mine = |root: &Path| {
        (
            fs::read_to_string(root.join("gradle.properties")).unwrap(),
            fs::read_to_string(root.join("settings.gradle.kts")).unwrap(),
        )
    };
    let before = mine(&root);

    bin(tmp.path())
        .arg("init")
        .arg("swift-blades")
        .args(INIT_ARGS)
        .assert()
        .code(3)
        .stderr(predicate::str::contains("gradle.properties"))
        .stderr(predicate::str::contains("settings.gradle.kts"))
        .stderr(predicate::str::contains("--force"));
    assert_eq!(mine(&root), before);
    assert!(!root.join(".mod").exists());
    assert!(!root.join("mod.toml").exists());

    bin(tmp.path())
        .arg("init")
        .arg("swift-blades")
        .args(INIT_ARGS)
        .arg("--force")
        .assert()
        .success();
    let lock = SocleLock::load(&SOCLE, &root).unwrap();
    assert!(SOCLE.edited_by_hand(&root, &lock).unwrap().is_empty());
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Process::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn git_ignores_the_dev_runs_but_not_a_run_package() {
    let (_tmp, root) = init_repo();
    let ignored = |path: &str| {
        Process::new("git")
            .args(["check-ignore", "--quiet", "--no-index", path])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    };
    for path in [
        "fabric/run/options.txt",
        "neoforge/run/logs/latest.log",
        "runs/sodium/options.txt",
    ] {
        assert!(ignored(path), "{path} is not ignored");
    }
    assert!(!ignored("common/src/main/java/com/x/run/Run.java"));
}

#[test]
fn init_names_the_branch_of_an_empty_repository() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "--quiet", "--initial-branch=main"]);
    bin(tmp.path())
        .arg("init")
        .args(INIT_ARGS)
        .assert()
        .success();
    assert_eq!(git(tmp.path(), &["branch", "--show-current"]), "26.3");
}

#[test]
fn init_warns_when_the_branch_is_not_the_minecraft_version() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "--quiet", "--initial-branch=main"]);
    git(
        tmp.path(),
        &["commit", "--quiet", "--allow-empty", "-m", "start"],
    );
    bin(tmp.path())
        .arg("init")
        .args(INIT_ARGS)
        .assert()
        .success()
        .stderr(predicate::str::contains("`main`"))
        .stderr(predicate::str::contains("26.3"));
    assert_eq!(git(tmp.path(), &["branch", "--show-current"]), "main");
}

#[test]
fn update_is_a_no_op_when_versions_match() {
    let (_tmp, root) = init_repo();
    let lock = fs::read_to_string(root.join(".mod/socle.lock")).unwrap();
    bin(&root)
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing to update"));
    assert_eq!(
        fs::read_to_string(root.join(".mod/socle.lock")).unwrap(),
        lock
    );
}

/// A clone with Git for Windows' default settings, which check text files
/// out with CRLF: the socle's files are still the ones it wrote, the batch
/// wrapper in CRLF and the shell one in LF.
#[test]
fn update_accepts_a_clone_that_checks_out_crlf() {
    let (tmp, root) = init_repo();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "init"]);
    git(
        tmp.path(),
        &[
            "clone",
            "-q",
            "-c",
            "core.autocrlf=true",
            "swift-blades",
            "clone",
        ],
    );
    let clone = tmp.path().join("clone");
    make_older(&clone);

    bin(&clone)
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains("Updated the socle from 0.0.1"));
    let read = |path: &str| fs::read_to_string(clone.join(path)).unwrap();
    assert!(!read("gradlew").contains('\r'));
    assert!(read("gradlew.bat").contains("\r\n"));
}

#[test]
fn update_refuses_a_hand_edited_file_and_force_restores_it() {
    let (_tmp, root) = init_repo();
    let path = root.join("build-logic/build.gradle.kts");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, "// mine\n").unwrap();
    make_older(&root);

    bin(&root)
        .arg("update")
        .assert()
        .code(3)
        .stderr(predicate::str::contains("edited by hand"))
        .stderr(predicate::str::contains("build-logic/build.gradle.kts"))
        .stderr(predicate::str::contains("mod update --force"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "// mine\n");

    bin(&root).args(["update", "--force"]).assert().success();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let config = SocleConfig::load(&SOCLE, &root).unwrap();
    assert_eq!(config.version, SOCLE.cli_version().to_string());
    assert_eq!(config.init.minecraft, "26.3", "update keeps the version");
}

/// The build and the library an update lays down are tested with the versions
/// of its own release: a branch takes them, and keeps its Minecraft version.
#[test]
fn update_raises_the_versions_and_says_which() {
    let (_tmp, root) = init_repo();
    let mut config = SocleConfig::load(&SOCLE, &root).unwrap();
    let pinned = config.init.clone();
    config.version = "0.0.1".into();
    config.init.loom = "1.19.4".into();
    config.init.neoforge = "26.3.0.113".into();
    config.save(&SOCLE, &root).unwrap();

    bin(&root)
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "Changed these versions in .mod/socle.toml:\n  loom: 1.19.4 -> {}\n  neoforge: 26.3.0.113 -> {}\n",
            pinned.loom, pinned.neoforge
        )));
    assert_eq!(SocleConfig::load(&SOCLE, &root).unwrap().init, pinned);
}

/// A branch whose Minecraft version left the table keeps the files it has.
#[test]
fn update_refuses_a_minecraft_version_it_does_not_support() {
    let (_tmp, root) = init_repo();
    let mut config = SocleConfig::load(&SOCLE, &root).unwrap();
    config.version = "0.0.1".into();
    config.init.minecraft = "26.0".into();
    config.save(&SOCLE, &root).unwrap();
    let settings = fs::read_to_string(root.join(".mod/socle.toml")).unwrap();

    bin(&root)
        .arg("update")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("on Minecraft 26.0"))
        .stderr(predicate::str::contains(versions::supported()));
    assert_eq!(
        fs::read_to_string(root.join(".mod/socle.toml")).unwrap(),
        settings
    );
}

#[test]
fn update_removes_files_that_left_the_socle() {
    let (_tmp, root) = init_repo();
    let stale = "build-logic/src/main/kotlin/Gone.kt";
    fs::write(root.join(stale), "// old\n").unwrap();
    let mut lock = SocleLock::load(&SOCLE, &root).unwrap();
    lock.files.push(LockedFile {
        path: stale.into(),
        sha256: sha256_bytes(b"// old\n"),
        kind: LockedKind::File,
    });
    lock.save(&SOCLE, &root).unwrap();
    make_older(&root);

    bin(&root)
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("Removed {stale}")));
    assert!(!root.join(stale).exists());
    let lock = SocleLock::load(&SOCLE, &root).unwrap();
    assert!(lock.files.iter().all(|f| f.path != stale));
    for entry in lock.files.iter().filter(|f| f.kind == LockedKind::File) {
        assert_eq!(sha256_file(&root.join(&entry.path)).unwrap(), entry.sha256);
    }
}

#[test]
fn update_keeps_the_mods_own_files() {
    let (_tmp, root) = init_repo();
    let entrypoint =
        root.join("common/src/main/java/com/payangar/swiftblades/CommonEntrypoint.java");
    fs::write(&entrypoint, "// mine\n").unwrap();
    let module = format!(
        "{}# mine\n",
        fs::read_to_string(root.join("mod.toml")).unwrap()
    );
    fs::write(root.join("mod.toml"), &module).unwrap();
    make_older(&root);
    bin(&root).arg("update").assert().success();
    assert_eq!(fs::read_to_string(&entrypoint).unwrap(), "// mine\n");
    assert_eq!(fs::read_to_string(root.join("mod.toml")).unwrap(), module);
}

const VENDOR: &str = "common/src/main/java/com/payangar/swiftblades/vendor";

/// The shared library is copied under the mod's own package, rewritten, and
/// recorded in the registry like every socle file.
#[test]
fn init_copies_the_library_under_the_mod_package() {
    let (_tmp, root) = init_repo();
    let schema = fs::read_to_string(root.join(VENDOR).join("config/ConfigSchema.java")).unwrap();
    assert!(schema.starts_with("package com.payangar.swiftblades.vendor.config;\n"));
    assert!(!schema.contains(library::TEMPLATE_PACKAGE));
    let test = root
        .join("common/src/test/java/com/payangar/swiftblades/vendor/config/ConfigSchemaTest.java");
    assert!(test.is_file(), "the library's tests are copied with it");
    assert!(root.join(library::LANG_DIR).join("en_us.json").is_file());
    assert!(
        !root
            .join("common/src/main/java/com/payangar/socle")
            .exists()
    );

    let lock = SocleLock::load(&SOCLE, &root).unwrap();
    let schema_path = format!("{VENDOR}/config/ConfigSchema.java");
    let entry = lock.files.iter().find(|f| f.path == schema_path).unwrap();
    assert_eq!(entry.sha256, sha256_bytes(schema.as_bytes()));
}

#[test]
fn update_refuses_a_hand_edited_vendor_file_and_force_restores_it() {
    let (_tmp, root) = init_repo();
    let path = root.join(VENDOR).join("config/Scope.java");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{original}// mine\n")).unwrap();
    make_older(&root);

    bin(&root)
        .arg("update")
        .assert()
        .code(3)
        .stderr(predicate::str::contains("edited by hand"))
        .stderr(predicate::str::contains(format!(
            "{VENDOR}/config/Scope.java"
        )))
        .stderr(predicate::str::contains("mod update --force"));
    assert!(fs::read_to_string(&path).unwrap().ends_with("// mine\n"));

    bin(&root).args(["update", "--force"]).assert().success();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

/// The library follows `mod.toml`: a new package moves it, and the copy under
/// the old one is removed.
#[test]
fn update_moves_the_library_with_the_package() {
    let (_tmp, root) = init_repo();
    let text = fs::read_to_string(root.join("mod.toml")).unwrap();
    fs::write(
        root.join("mod.toml"),
        text.replace("com.payangar.swiftblades", "com.payangar.blades"),
    )
    .unwrap();
    make_older(&root);
    bin(&root).arg("update").assert().success();

    let moved = root.join("common/src/main/java/com/payangar/blades/vendor/config/Scope.java");
    assert!(
        fs::read_to_string(&moved)
            .unwrap()
            .starts_with("package com.payangar.blades.vendor.config;")
    );
    assert!(!root.join(VENDOR).exists());
    let lock = SocleLock::load(&SOCLE, &root).unwrap();
    assert!(SOCLE.edited_by_hand(&root, &lock).unwrap().is_empty());
}

/// `update` lays the library out from `mod.toml`: one it cannot read stops it
/// before any file is written.
#[test]
fn update_refuses_an_invalid_mod_toml() {
    let (_tmp, root) = init_repo();
    fs::write(root.join("mod.toml"), "# mine\n").unwrap();
    make_older(&root);
    let lock = fs::read_to_string(root.join(".mod/socle.lock")).unwrap();
    bin(&root)
        .arg("update")
        .assert()
        .failure()
        .stderr(predicate::str::contains("mod.toml"));
    assert_eq!(
        fs::read_to_string(root.join(".mod/socle.lock")).unwrap(),
        lock
    );
}

/// `INIT_ARGS` with `--package=<package>`.
fn init_args_with_package(package: &str) -> Vec<String> {
    INIT_ARGS
        .iter()
        .map(|a| {
            if a.starts_with("--package=") {
                format!("--package={package}")
            } else {
                a.to_string()
            }
        })
        .collect()
}

/// An init that resumes keeps the `mod.toml` already there, and lays the
/// library out from it: the overwrite check covers that library, whatever
/// package the command line gives.
#[test]
fn init_checks_the_library_of_the_kept_mod_toml() {
    let (_tmp, root) = init_repo();
    fs::remove_file(root.join(".mod/socle.toml")).unwrap();
    let path = root.join(VENDOR).join("config/Scope.java");
    fs::write(&path, "// mine\n").unwrap();

    bin(&root)
        .arg("init")
        .args(init_args_with_package("com.payangar.blades"))
        .assert()
        .code(3)
        .stderr(predicate::str::contains(format!(
            "{VENDOR}/config/Scope.java"
        )))
        .stderr(predicate::str::contains("--force"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "// mine\n");
}

/// A kept `mod.toml` that cannot be read stops init before it writes anything.
#[test]
fn init_refuses_an_invalid_kept_mod_toml_before_writing() {
    let (_tmp, root) = init_repo();
    fs::remove_file(root.join(".mod/socle.toml")).unwrap();
    fs::write(root.join("mod.toml"), "# mine\n").unwrap();
    let entrypoint =
        root.join("common/src/main/java/com/payangar/swiftblades/CommonEntrypoint.java");
    fs::remove_file(&entrypoint).unwrap();

    bin(&root)
        .arg("init")
        .args(INIT_ARGS)
        .assert()
        .failure()
        .stderr(predicate::str::contains("mod.toml"));
    assert!(
        !entrypoint.exists(),
        "init wrote the skeleton before failing"
    );
    assert!(!root.join(".mod/socle.toml").exists());
}

/// Files the socle owns are checked before any question: without a terminal,
/// the conflict is reported, not the first missing argument.
#[test]
fn init_reports_existing_build_files_before_asking() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("swift-blades");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("gradle.properties"), "mod_version=1.4.2\n").unwrap();
    bin(tmp.path())
        .args(["init", "swift-blades"])
        .assert()
        .code(3)
        .stderr(predicate::str::contains("gradle.properties"));
}

/// The library's layout follows `mod.toml`: at the same socle version, a new
/// package still moves it.
#[test]
fn update_moves_the_library_with_the_package_at_the_same_version() {
    let (_tmp, root) = init_repo();
    let text = fs::read_to_string(root.join("mod.toml")).unwrap();
    fs::write(
        root.join("mod.toml"),
        text.replace("com.payangar.swiftblades", "com.payangar.blades"),
    )
    .unwrap();
    bin(&root)
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing to update").not());

    let moved = root.join("common/src/main/java/com/payangar/blades/vendor/config/Scope.java");
    assert!(moved.is_file());
    assert!(!root.join(VENDOR).exists());
    let lock = SocleLock::load(&SOCLE, &root).unwrap();
    assert!(SOCLE.edited_by_hand(&root, &lock).unwrap().is_empty());
}

/// A path the socle writes for the first time is the project's until then: a
/// file already there with other contents stops `update` unless forced.
#[test]
fn update_refuses_to_overwrite_a_file_at_a_new_socle_path() {
    let (_tmp, root) = init_repo();
    let text = fs::read_to_string(root.join("mod.toml")).unwrap();
    fs::write(
        root.join("mod.toml"),
        text.replace("com.payangar.swiftblades", "com.payangar.blades"),
    )
    .unwrap();
    let mine = root.join("common/src/main/java/com/payangar/blades/vendor/config/Scope.java");
    fs::create_dir_all(mine.parent().unwrap()).unwrap();
    fs::write(&mine, "// mine\n").unwrap();
    make_older(&root);

    bin(&root)
        .arg("update")
        .assert()
        .code(3)
        .stderr(predicate::str::contains(
            "common/src/main/java/com/payangar/blades/vendor/config/Scope.java",
        ))
        .stderr(predicate::str::contains("mod update --force"));
    assert_eq!(fs::read_to_string(&mine).unwrap(), "// mine\n");
    assert!(root.join(VENDOR).exists(), "nothing moved");

    bin(&root).args(["update", "--force"]).assert().success();
    assert!(
        fs::read_to_string(&mine)
            .unwrap()
            .starts_with("package com.payangar.blades.vendor.config;")
    );
}
