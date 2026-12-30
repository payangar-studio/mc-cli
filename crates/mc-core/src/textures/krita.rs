//! Krita, driven through the `mc_textures` Python plugin the CLI installs:
//! a local socket for the CLI's commands, and a docker of the vanilla
//! textures (`templates/krita/`).
//!
//! The plugin goes into the `pykrita/` directory of Krita's data and is
//! enabled in `kritarc`. Next to it the CLI writes `settings.json` (the
//! socket's name, the index directory) and `VERSION`, a digest of the
//! plugin's files: a running Krita whose plugin answers another version
//! started before the last update.
//!
//! Krita has a single instance: a second `krita` hands its arguments to the
//! running one and exits, except `--export`, which runs on its own. The
//! socket is therefore the only way into a running Krita, and a headless
//! `--export` the way to export without it.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use include_dir::{Dir, include_dir};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Editor, NewSource, kra};
use crate::error::{Context as _, Error, Result};

static PLUGIN: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/templates/krita");

/// The plugin's name: its module, and `enable_<name>` in `kritarc`.
pub const NAME: &str = "mc_textures";
const SETTINGS: &str = "settings.json";
const VERSION: &str = "VERSION";
/// How long Krita may take to start and open its socket.
const START_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a command may take.
const REPLY_TIMEOUT: Duration = Duration::from_secs(120);
/// What to do when Krita's program cannot start.
const INSTALL_HINT: &str = if cfg!(windows) {
    "install Krita from krita.org, or set `krita` in the `[textures]` table of the machine configuration to the path of its krita.exe"
} else {
    "install Krita (on Ubuntu: `sudo apt install krita python3-pyqt6`) and put `krita` on the PATH, or set `krita` in the `[textures]` table of the machine configuration to the path of its program"
};

/// Krita on this machine.
#[derive(Debug, Clone)]
pub struct Krita {
    /// Krita's `pykrita/` directory.
    pub pykrita: PathBuf,
    /// Krita's settings file.
    pub kritarc: PathBuf,
    /// The socket's name as Qt's `QLocalServer` takes it: a path on Unix, a
    /// pipe name on Windows.
    pub socket: String,
    /// The program to run.
    pub program: PathBuf,
}

impl Krita {
    /// Krita's locations on this machine. They are the directories Krita
    /// itself reads, so they come from `directories` and not from
    /// `crate::dirs`: Krita ignores `XDG_*` outside Linux. Its program is
    /// `configured` when given, else the first found on the PATH or where
    /// its installer puts it.
    pub fn from_env(configured: Option<PathBuf>) -> Result<Self> {
        let dirs = directories::BaseDirs::new().ok_or_else(|| {
            Error::internal(
                "cannot find the user's home directory",
                "set HOME to the user's home directory",
            )
        })?;
        // `preference_dir` is the config directory on Linux and
        // `~/Library/Preferences` on macOS, where Krita keeps it.
        let kritarc = if cfg!(windows) {
            dirs.data_local_dir().join("kritarc")
        } else {
            dirs.preference_dir().join("kritarc")
        };
        let socket = if cfg!(windows) {
            "mc-cli-krita".to_owned()
        } else {
            let dir = dirs
                .runtime_dir()
                .map_or_else(std::env::temp_dir, Path::to_path_buf);
            dir.join("mc-cli-krita.sock").display().to_string()
        };
        Ok(Self {
            pykrita: dirs.data_dir().join("krita").join("pykrita"),
            kritarc,
            socket,
            program: configured
                .unwrap_or_else(|| find_program(std::env::var_os("PATH"), &known_locations())),
        })
    }

    /// Writes the plugin, its settings and its version, and enables it.
    /// Rewrites only what changed.
    pub fn install(&self, index: &Path) -> Result<()> {
        let module = self.pykrita.join(NAME);
        // A link (a development copy) would have the files written through it.
        for path in [&module, &self.pykrita.join(format!("{NAME}.desktop"))] {
            if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
                fs::remove_file(path).context(format!("removing the link {}", path.display()))?;
            }
        }
        let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        collect(&PLUGIN, &mut files);
        files.push((PathBuf::from(NAME).join(VERSION), version().into_bytes()));
        let settings = json!({"socket": self.socket, "index": index});
        files.push((
            PathBuf::from(NAME).join(SETTINGS),
            settings.to_string().into_bytes(),
        ));
        for (relative, bytes) in files {
            let path = self.pykrita.join(relative);
            if fs::read(&path).is_ok_and(|old| old == bytes) {
                continue;
            }
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir).context(format!("creating {}", dir.display()))?;
            }
            fs::write(&path, bytes).context(format!("writing {}", path.display()))?;
        }
        let rc = fs::read_to_string(&self.kritarc).unwrap_or_default();
        if let Some(enabled) = enable(&rc) {
            if let Some(dir) = self.kritarc.parent() {
                fs::create_dir_all(dir).context(format!("creating {}", dir.display()))?;
            }
            fs::write(&self.kritarc, enabled)
                .context(format!("writing {}", self.kritarc.display()))?;
        }
        Ok(())
    }

    /// Sends one command to the running plugin; `None` when no Krita
    /// listens on the socket.
    fn try_request(&self, request: &Value) -> Result<Option<Value>> {
        let Some(stream) = connect(&self.socket) else {
            return Ok(None);
        };
        let mut writer = stream.try_clone().context("opening Krita's socket")?;
        writeln!(writer, "{request}").context("writing to Krita's socket")?;
        let cmd = request["cmd"].as_str().unwrap_or("?");
        // Read aside: a pipe on Windows has no read timeout.
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = BufReader::new(stream).read_line(&mut line).map(|_| line);
            let _ = sender.send(read);
        });
        let line = match receiver.recv_timeout(REPLY_TIMEOUT) {
            Ok(read) => read.context("reading Krita's answer")?,
            Err(_) => {
                return Err(Error::internal(
                    format!(
                        "Krita did not answer `{cmd}` within {} s",
                        REPLY_TIMEOUT.as_secs()
                    ),
                    "check Krita's window for a dialog waiting for you, then rerun the command",
                ));
            }
        };
        if line.is_empty() {
            return Err(Error::internal(
                "Krita closed its socket without answering",
                "Krita may have crashed: start it again, then rerun the command",
            ));
        }
        let reply: Value = serde_json::from_str(&line).context("reading Krita's answer")?;
        if reply["ok"] != Value::Bool(true) {
            let error = reply["error"].as_str().unwrap_or("no reason given");
            return Err(Error::internal(
                format!("Krita refused `{cmd}`: {error}"),
                "check Krita's window for a message, then rerun the command",
            ));
        }
        Ok(Some(reply))
    }

    fn request(&self, request: Value) -> Result<Value> {
        self.try_request(&request)?.ok_or_else(|| {
            Error::internal(
                "Krita stopped answering on its socket",
                "start Krita again, then rerun the command",
            )
        })
    }

    /// The running Krita, started when none answers, with this CLI's plugin.
    fn running(&self) -> Result<()> {
        let reply = match self.try_request(&json!({"cmd": "version"}))? {
            Some(reply) => reply,
            None => {
                self.start()?;
                self.request(json!({"cmd": "version"}))?
            }
        };
        let running = reply["version"].as_str().unwrap_or_default();
        if running != version() {
            return Err(Error::blocked(
                "Krita runs an older version of the mc-cli plugin, loaded before the last update",
                "save your work, close Krita, then rerun the command",
            ));
        }
        Ok(())
    }

    /// Whether the running Krita has the source at `path` open; `None` when
    /// no Krita runs.
    fn has_open(&self, path: &Path) -> Result<Option<bool>> {
        let Some(state) = self.try_request(&json!({"cmd": "state"}))? else {
            return Ok(None);
        };
        let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let target = real(path);
        let documents = state["documents"].as_array().into_iter().flatten();
        let open = documents
            .filter_map(Value::as_str)
            .any(|d| real(Path::new(d)) == target);
        Ok(Some(open))
    }

    fn start(&self) -> Result<()> {
        let mut command = Command::new(&self.program);
        command
            .arg("--nosplash")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Out of the terminal's process group: closing the terminal or
            // pressing Ctrl+C does not close Krita.
            command.process_group(0);
        }
        #[cfg(windows)]
        stop_inheriting_std_handles();
        command.spawn().map_err(|e| {
            Error::usage(
                format!("cannot start `{}`", self.program.display()),
                INSTALL_HINT,
            )
            .with_source(e)
        })?;
        let start = Instant::now();
        while start.elapsed() < START_TIMEOUT {
            if connect(&self.socket).is_some() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(Error::internal(
            format!(
                "Krita did not open the mc-cli plugin's socket within {} s",
                START_TIMEOUT.as_secs()
            ),
            "if Krita was already open, close it so that it loads the plugin, then rerun; otherwise check that the plugin is enabled in Krita (Settings > Configure Krita > Python Plugin Manager) and, on Linux, that python3-pyqt6 is installed",
        ))
    }

    /// Exports `path` to `png` with a Krita of its own, without a window.
    fn export_headless(&self, path: &Path, png: &Path) -> Result<()> {
        // A PNG left by an earlier export must not pass for this one.
        let modified = || fs::metadata(png).and_then(|m| m.modified()).ok();
        let before = modified();
        let status = Command::new(&self.program)
            .arg(path)
            .arg("--export")
            .arg("--export-filename")
            .arg(png)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| {
                Error::usage(
                    format!("cannot start `{}`", self.program.display()),
                    INSTALL_HINT,
                )
                .with_source(e)
            })?;
        if !status.success() || modified().is_none() || modified() == before {
            return Err(Error::internal(
                format!("Krita could not export {} ({status})", path.display()),
                "open the file in Krita to check it, then rerun",
            ));
        }
        Ok(())
    }
}

impl Editor for Krita {
    fn name(&self) -> &'static str {
        "Krita"
    }

    fn create(&self, source: &NewSource, index: &Path) -> Result<()> {
        self.install(index)?;
        self.running()?;
        self.request(json!({"cmd": "reload"}))?;
        let path = source.path.display().to_string();
        self.request(json!({
            "cmd": "new",
            "path": path,
            "width": source.width,
            "height": source.height,
            "layers": source.layers,
        }))?;
        if source.references.is_empty() {
            return Ok(());
        }
        // Krita has no call for reference images: they are written into the
        // closed file, which is then opened again, even when writing them
        // failed, so that the person still gets the source.
        let pngs = source
            .references
            .iter()
            .map(|p| fs::read(p).context(format!("reading {}", p.display())))
            .collect::<Result<Vec<_>>>()?;
        self.request(json!({"cmd": "close", "path": path}))?;
        let added = kra::add_references(&source.path, &pngs);
        self.request(json!({"cmd": "open", "path": path}))?;
        added
    }

    fn open(&self, path: &Path, index: &Path) -> Result<()> {
        self.install(index)?;
        self.running()?;
        self.request(json!({"cmd": "reload"}))?;
        self.request(json!({"cmd": "open", "path": path}))?;
        Ok(())
    }

    fn draft(&self, path: &Path, draft: &[u8], index: &Path) -> Result<()> {
        self.install(index)?;
        self.running()?;
        // Opening shows the source: one that is open already stays where it
        // is, so that the person keeps drawing in the one they look at.
        if self.has_open(path)? != Some(true) {
            self.request(json!({"cmd": "reload"}))?;
            self.request(json!({"cmd": "open", "path": path}))?;
        }
        let dir = tempfile::tempdir().context("creating a temporary directory")?;
        let png = dir.path().join("draft.png");
        fs::write(&png, draft).context(format!("writing {}", png.display()))?;
        self.request(json!({"cmd": "draft", "path": path, "png": png}))?;
        Ok(())
    }

    fn image(&self, path: &Path) -> Result<Vec<u8>> {
        if self.has_open(path)? != Some(true) {
            return kra::merged_image(path);
        }
        self.running()?;
        let dir = tempfile::tempdir().context("creating a temporary directory")?;
        let png = dir.path().join("image.png");
        self.request(json!({"cmd": "image", "path": path, "png": png}))?;
        fs::read(&png).context(format!("reading {}", png.display()))
    }

    fn active(&self) -> Result<Option<PathBuf>> {
        let Some(state) = self.try_request(&json!({"cmd": "state"}))? else {
            return Ok(None);
        };
        Ok(state["active"].as_str().map(PathBuf::from))
    }

    fn export(&self, path: &Path, png: &Path) -> Result<()> {
        if let Some(open) = self.has_open(path)? {
            if !open {
                // A second Krita, as `--export` starts, waits for the
                // running one to close (seen on Windows).
                return Err(Error::usage(
                    format!("Krita is open without {}", path.display()),
                    "open the source in Krita with `mod texture open`, or close Krita, then rerun",
                ));
            }
            self.request(json!({"cmd": "export", "path": path, "png": png}))?;
            return Ok(());
        }
        if let Some(dir) = png.parent() {
            fs::create_dir_all(dir).context(format!("creating {}", dir.display()))?;
        }
        self.export_headless(path, png)
    }
}

/// Makes the CLI's standard handles non-inheritable. A Windows child
/// inherits every inheritable handle, the CLI's output included: Krita,
/// which outlives the CLI, would keep that output open, and whoever reads it
/// to its end would wait for Krita to close. A child given a standard handle
/// explicitly still gets it, as Rust hands the child a duplicate.
#[cfg(windows)]
fn stop_inheriting_std_handles() {
    use windows_sys::Win32::Foundation::{
        HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
    };
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle returns a handle of this process, or null or
        // INVALID_HANDLE_VALUE, which are skipped; changing its inherit flag
        // leaves it valid. A failure only keeps the handle inheritable.
        unsafe {
            let handle = GetStdHandle(id);
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// Install locations to try after the PATH. On Windows, Krita's installer
/// puts it in its own directory of the program files, off the PATH.
fn known_locations() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows)
        && let Some(programs) = std::env::var_os("ProgramFiles")
    {
        dirs.push(PathBuf::from(programs).join("Krita (x64)").join("bin"));
    }
    dirs
}

/// Krita's program in the directories of `path`, then in `known`; plain
/// `krita` when none has it, so that starting it names what is missing.
fn find_program(path: Option<OsString>, known: &[PathBuf]) -> PathBuf {
    let name = format!("krita{}", std::env::consts::EXE_SUFFIX);
    path.iter()
        .flat_map(std::env::split_paths)
        .chain(known.iter().cloned())
        .map(|dir| dir.join(&name))
        .find(|program| program.is_file())
        .unwrap_or_else(|| PathBuf::from("krita"))
}

/// The plugin's files, by their path under `pykrita/`.
fn collect(dir: &Dir<'_>, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for file in dir.files() {
        out.push((file.path().to_path_buf(), file.contents().to_vec()));
    }
    for sub in dir.dirs() {
        collect(sub, out);
    }
}

/// A digest of the plugin's files: changes whenever one of them does.
pub fn version() -> String {
    let mut files = Vec::new();
    collect(&PLUGIN, &mut files);
    files.sort();
    let mut hash = Sha256::new();
    for (path, bytes) in files {
        hash.update(path.to_string_lossy().as_bytes());
        hash.update([0]);
        hash.update(&bytes);
    }
    hash.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `kritarc` with the plugin enabled, or `None` when it already is.
fn enable(rc: &str) -> Option<String> {
    let key = format!("enable_{NAME}");
    let line = format!("{key}=true");
    let mut out: Vec<String> = Vec::new();
    let mut done = false;
    let mut lines = rc.lines().peekable();
    while let Some(current) = lines.next() {
        let trimmed = current.trim();
        if trimmed.starts_with('[') {
            out.push(current.to_owned());
            if trimmed == "[python]" && !done {
                // Replace an existing value further down, or insert here.
                let mut section: Vec<String> = Vec::new();
                while let Some(next) = lines.peek() {
                    if next.trim().starts_with('[') {
                        break;
                    }
                    section.push(lines.next().unwrap_or_default().to_owned());
                }
                match section
                    .iter()
                    .position(|l| l.trim().split('=').next() == Some(key.as_str()))
                {
                    Some(at) if section[at].trim() == line => return None,
                    Some(at) => section[at] = line.clone(),
                    None => section.insert(0, line.clone()),
                }
                out.extend(section);
                done = true;
            }
            continue;
        }
        out.push(current.to_owned());
    }
    if !done {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push("[python]".to_owned());
        out.push(line);
    }
    Some(out.join("\n") + "\n")
}

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = fs::File;

/// The plugin's socket, if a Krita listens on it.
fn connect(socket: &str) -> Option<Stream> {
    #[cfg(unix)]
    {
        std::os::unix::net::UnixStream::connect(socket).ok()
    }
    #[cfg(windows)]
    {
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\.\pipe\{socket}"))
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kritarc_without_python_section_gets_one() {
        assert_eq!(
            enable("[General]\nfoo=1\n").unwrap(),
            "[General]\nfoo=1\n\n[python]\nenable_mc_textures=true\n"
        );
        assert_eq!(enable("").unwrap(), "[python]\nenable_mc_textures=true\n");
    }

    #[test]
    fn kritarc_python_section_gets_the_key_and_keeps_the_others() {
        assert_eq!(
            enable("[python]\nenable_other=true\n[Zeta]\nx=1\n").unwrap(),
            "[python]\nenable_mc_textures=true\nenable_other=true\n[Zeta]\nx=1\n"
        );
    }

    #[test]
    fn kritarc_disabled_plugin_is_enabled_and_enabled_is_left_alone() {
        assert_eq!(
            enable("[python]\nenable_mc_textures=false\n").unwrap(),
            "[python]\nenable_mc_textures=true\n"
        );
        assert_eq!(enable("[a]\n[python]\nenable_mc_textures=true\n"), None);
    }

    fn krita(dir: &Path) -> Krita {
        Krita {
            pykrita: dir.join("pykrita"),
            kritarc: dir.join("kritarc"),
            socket: dir.join("s.sock").display().to_string(),
            program: dir.join("no-krita"),
        }
    }

    #[test]
    fn install_writes_the_plugin_its_settings_and_enables_it() {
        let dir = tempfile::tempdir().unwrap();
        let k = krita(dir.path());
        k.install(Path::new("/cache/26.3")).unwrap();
        let module = dir.path().join("pykrita").join(NAME);
        assert!(dir.path().join("pykrita/mc_textures.desktop").is_file());
        assert!(module.join("__init__.py").is_file());
        assert!(module.join("search.py").is_file());
        assert_eq!(fs::read_to_string(module.join(VERSION)).unwrap(), version());
        let settings: Value =
            serde_json::from_slice(&fs::read(module.join(SETTINGS)).unwrap()).unwrap();
        assert_eq!(settings["index"], "/cache/26.3");
        assert_eq!(settings["socket"], k.socket);
        assert!(
            fs::read_to_string(dir.path().join("kritarc"))
                .unwrap()
                .contains("enable_mc_textures=true")
        );
    }

    #[cfg(unix)]
    #[test]
    fn install_replaces_a_linked_development_copy_without_writing_through_it() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = dir.path().join("dev");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir_all(dir.path().join("pykrita")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, dir.path().join("pykrita").join(NAME)).unwrap();
        krita(dir.path()).install(Path::new("/i")).unwrap();
        assert!(fs::read_dir(&elsewhere).unwrap().next().is_none());
        assert!(
            dir.path()
                .join("pykrita")
                .join(NAME)
                .join("__init__.py")
                .is_file()
        );
    }

    #[test]
    fn without_krita_there_is_no_active_document_and_starting_names_the_install() {
        let dir = tempfile::tempdir().unwrap();
        let k = krita(dir.path());
        assert_eq!(k.active().unwrap(), None);
        let err = k.running().unwrap_err();
        assert!(err.hint().contains("`[textures]`"), "{}", err.hint());
    }

    #[test]
    fn the_program_is_found_on_the_path_then_where_krita_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("krita{}", std::env::consts::EXE_SUFFIX);
        let (on_path, installed) = (dir.path().join("path"), dir.path().join("installed"));
        for d in [&on_path, &installed] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(installed.join(&name), b"").unwrap();
        let path = Some(std::env::join_paths([&on_path]).unwrap());
        let known = [installed.clone()];
        assert_eq!(find_program(path.clone(), &known), installed.join(&name));
        fs::write(on_path.join(&name), b"").unwrap();
        assert_eq!(find_program(path, &known), on_path.join(&name));
        assert_eq!(find_program(None, &[]), PathBuf::from("krita"));
    }

    #[test]
    fn the_plugin_carries_no_compiled_file() {
        let mut files = Vec::new();
        collect(&PLUGIN, &mut files);
        assert!(
            files
                .iter()
                .all(|(p, _)| !p.to_string_lossy().contains("__pycache__"))
        );
    }
}
