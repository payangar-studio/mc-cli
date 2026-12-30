//! Orca, the application that runs agents side by side, each in its own tab:
//! hands a piece of work to a Claude agent there.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::claude::{on_path, one_line};
use crate::error::{Context as _, Error, Result};

/// The agent Orca starts, by its Orca id.
const AGENT: &str = "claude";

/// Orca's command line.
#[derive(Debug)]
pub struct Orca {
    program: PathBuf,
    /// Whether this process runs in a session Orca started.
    inside: bool,
    /// The option of the command that needs Orca, for messages.
    option: &'static str,
}

impl Orca {
    /// Finds Orca for `option`; without it, the error says that `option`
    /// needs it.
    pub fn find(option: &'static str) -> Result<Self> {
        Self::find_with(option, |name| std::env::var_os(name))
    }

    /// The executable is the one Orca names to its sessions, else the name its
    /// guide gives for this environment, looked up on the `PATH`.
    fn find_with(option: &'static str, var: impl Fn(&str) -> Option<OsString>) -> Result<Self> {
        let var = |name: &str| var(name).filter(|value| !value.is_empty());
        let named = var("ORCA_CLI_COMMAND").map(PathBuf::from);
        let in_terminal = var("ORCA_TERMINAL_HANDLE").is_some();
        let inside = named.is_some() || in_terminal;
        let program = named.or_else(|| {
            let names = names(var("ORCA_DEV_REPO_ROOT").is_some(), in_terminal);
            on_path(var("PATH"), names)
        });
        match program {
            Some(program) => Ok(Self {
                program,
                inside,
                option,
            }),
            None => Err(needs_orca(option)),
        }
    }

    /// Starts an agent on the task `spec` describes, supervised by the agent
    /// that runs this command: Orca wakes it when the worker reports. Returns
    /// what Orca says of the start.
    ///
    /// `spec` stays on disk: Orca may ask to run a failed start again with it.
    pub fn start_worker(&self, dir: &Path, title: &str, spec: &Path) -> Result<String> {
        self.run(
            dir,
            [
                "orchestration".as_ref(),
                "worker-start".as_ref(),
                "--environment".as_ref(),
                "local".as_ref(),
                "--worktree".as_ref(),
                "current".as_ref(),
                "--agent".as_ref(),
                AGENT.as_ref(),
                "--keep-open".as_ref(),
                "--task-title".as_ref(),
                title.as_ref(),
                "--spec-file".as_ref(),
                spec.as_os_str(),
            ],
        )
    }

    /// Opens an agent on `prompt` in a new tab of the workspace holding `dir`,
    /// for the person: nobody is told when it ends. Returns what Orca says of
    /// the launch, warnings included.
    pub fn launch(&self, dir: &Path, prompt: &str) -> Result<String> {
        let prompt = one_line(prompt);
        let args = [
            "agent",
            "launch",
            "--environment",
            "local",
            "--agent",
            AGENT,
            "--prompt",
            &prompt,
        ];
        self.run(dir, args)
    }

    fn run(&self, dir: &Path, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<String> {
        let output = Command::new(&self.program)
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .output()
            .context(format!("starting {}", self.program.display()))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if output.status.success() {
            return Ok(stdout);
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let said = [stderr, stdout].join("\n").trim().to_owned();
        Err(if self.inside {
            Error::internal(
                format!("Orca did not start the agent\n{said}"),
                "do what Orca says above; if it says nothing to do, do not start the agent again before checking that it has no tab",
            )
        } else {
            Error::usage(
                format!("{} needs Orca, and Orca refused the command from here", self.option),
                format!(
                    "if Orca asks above to run something again, do only that; otherwise run the command from a terminal of Orca, or without {}",
                    self.option
                ),
            )
            .with_source(said)
        })
    }
}

/// The executables Orca's guide gives when it does not name its own. A bare
/// `orca` on Linux outside Orca is the GNOME screen reader.
fn names(dev: bool, in_terminal: bool) -> &'static [&'static str] {
    match (dev, cfg!(windows)) {
        (true, true) => &["orca-dev.exe", "orca-dev.cmd"],
        (true, false) => &["orca-dev"],
        (false, true) => &["orca.exe", "orca.cmd"],
        (false, false) if cfg!(target_os = "linux") && !in_terminal => &["orca-ide"],
        (false, false) => &["orca"],
    }
}

fn needs_orca(option: &str) -> Error {
    Error::usage(
        format!("{option} needs Orca, which runs the agent in a tab of its own"),
        format!("run the command from a terminal of Orca, or without {option}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    fn find(vars: &[(&str, &OsStr)]) -> Result<Orca> {
        Orca::find_with("--worker", |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_os_string())
        })
    }

    #[test]
    fn the_executable_orca_names_comes_first() {
        let orca = find(&[("ORCA_CLI_COMMAND", "/opt/orca".as_ref())]).unwrap();
        assert_eq!(orca.program, Path::new("/opt/orca"));
        assert!(orca.inside);
    }

    #[test]
    fn without_orca_the_error_names_the_option() {
        let dir = tempfile::tempdir().unwrap();
        for vars in [
            vec![],
            vec![("PATH", dir.path().as_os_str())],
            vec![("ORCA_CLI_COMMAND", "".as_ref())],
        ] {
            let err = find(&vars).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Usage);
            assert!(err.to_string().contains("--worker needs Orca"), "{err}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_bare_orca_is_never_run_outside_orca_on_linux() {
        let dir = tempfile::tempdir().unwrap();
        let path = ("PATH", dir.path().as_os_str());
        std::fs::write(dir.path().join("orca"), b"").unwrap();
        assert!(find(&[path]).is_err());

        let handle = ("ORCA_TERMINAL_HANDLE", "term_1".as_ref());
        let orca = find(&[path, handle]).unwrap();
        assert_eq!(orca.program, dir.path().join("orca"));
        assert!(orca.inside);

        std::fs::write(dir.path().join("orca-ide"), b"").unwrap();
        let orca = find(&[path]).unwrap();
        assert_eq!(orca.program, dir.path().join("orca-ide"));
        assert!(!orca.inside);
    }
}
