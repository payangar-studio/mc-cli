//! Claude Code, opened in the person's terminal.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Context as _, Error, Result};

/// The names of Claude Code's program: npm installs it as a script on Windows.
const PROGRAMS: &[&str] = if cfg!(windows) {
    &["claude.exe", "claude.cmd"]
} else {
    &["claude"]
};

/// Opens a conversation in `dir` that starts with `prompt`, in this terminal,
/// and waits for the person to leave it.
pub fn converse(dir: &Path, prompt: &str) -> Result<()> {
    let program = find(std::env::var_os("PATH"))?;
    let status = Command::new(&program)
        .arg(one_line(prompt))
        .current_dir(dir)
        .status()
        .context(format!("starting {}", program.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::internal(
            format!("Claude Code ended with an error ({status})"),
            "read what it printed above, then rerun the command",
        ))
    }
}

/// Claude Code's program in the directories of `path`.
fn find(path: Option<OsString>) -> Result<PathBuf> {
    on_path(path, PROGRAMS).ok_or_else(|| {
        Error::usage(
            "Claude Code is not installed: no `claude` on the PATH",
            "install it (https://code.claude.com/docs/en/setup), then rerun the command",
        )
    })
}

/// The first program called one of `names` in the directories of `path`.
pub(crate) fn on_path(path: Option<OsString>, names: &[&str]) -> Option<PathBuf> {
    path.iter()
        .flat_map(std::env::split_paths)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|program| program.is_file())
}

/// `text` on one line: a script takes no line break in an argument on Windows.
pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    #[test]
    fn claude_is_found_on_the_path_and_its_absence_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().as_os_str().to_owned());
        for missing in [None, path.clone()] {
            let err = find(missing).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Usage);
            assert!(err.to_string().contains("not installed"), "{err}");
        }
        let program = dir.path().join(PROGRAMS[0]);
        std::fs::write(&program, b"").unwrap();
        assert_eq!(find(path).unwrap(), program);
    }

    #[test]
    fn a_prompt_is_one_line() {
        assert_eq!(one_line("a ruby\n  ore\r\n"), "a ruby ore");
    }
}
