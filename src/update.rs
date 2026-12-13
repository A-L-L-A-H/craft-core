//! Uses `curl` and `sh` (PowerShell on Windows), which every system has, so CraftZero
//! needs no HTTP client of its own.

#[cfg(unix)]
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

const RELEASES: &str = "https://github.com/A-L-L-A-H/craft-zero/releases/latest/download";

/// A CraftZero from Homebrew asks Homebrew: a release reaches it hours later, once its tests pass,
/// and until then `brew upgrade craft-zero` has nothing to install.
const HOMEBREW_FORMULA: &str = "https://formulae.brew.sh/api/formula/craft-zero.json";

const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[cfg(not(unix))]
const SERVICE_STOP: Duration = Duration::from_secs(10);

static LATEST: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);

fn releases() -> String {
    std::env::var("CRAFT_ZERO_RELEASES_URL").unwrap_or_else(|_| RELEASES.into())
}

fn curl(url: &str) -> Option<Vec<u8>> {
    let out = Command::new("curl").args(["-fsSL", "--max-time", "20", url]).output().ok()?;
    out.status.success().then_some(out.stdout)
}

pub fn latest(now: bool) -> Option<String> {
    let mut cached = LATEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, version)) = &*cached
        && !now
        && at.elapsed() < CHECK_EVERY
    {
        return version.clone();
    }
    let version = match updated_by() {
        Some(_) => curl(HOMEBREW_FORMULA).and_then(|body| homebrew_version(&body)),
        None => curl(&format!("{}/dist-manifest.json", releases())).and_then(|body| {
            let manifest: serde_json::Value = serde_json::from_slice(&body).ok()?;
            let release = manifest["releases"].as_array()?.iter().find(|r| r["app_name"] == "craft-zero")?;
            release["app_version"].as_str().map(String::from)
        }),
    };
    *cached = Some((Instant::now(), version.clone()));
    version
}

fn homebrew_version(formula: &[u8]) -> Option<String> {
    let formula: serde_json::Value = serde_json::from_slice(formula).ok()?;
    formula["versions"]["stable"].as_str().map(String::from)
}

/// Tests answer from this instead of asking GitHub.
#[cfg(test)]
pub fn pretend_latest(version: &str) {
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), Some(version.into())));
}

pub fn newer(version: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect() };
    parts(version) > parts(CURRENT)
}

pub fn install() -> Result<PathBuf, String> {
    let exe = program().map_err(|e| e.to_string())?;
    let dir = install_dir(&exe)?;
    let ext = if cfg!(windows) { "ps1" } else { "sh" };
    let script = curl(&format!("{}/craft-zero-installer.{ext}", releases())).ok_or("cannot download the installer")?;
    // Windows can't replace a running program, but can rename it; see `remove_old_exes`.
    let old = old_exe(&exe);
    if cfg!(windows) {
        std::fs::rename(&exe, &old).map_err(|e| format!("cannot move {}: {e}", exe.display()))?;
    }
    let out = run_installer(&script, &dir);
    if cfg!(windows) && !out.as_ref().is_ok_and(|o| o.status.success()) {
        let _ = std::fs::rename(&old, &exe);
    }
    let out = out?;
    if !out.status.success() {
        let log = String::from_utf8_lossy(&out.stderr);
        let last = log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no output");
        return Err(format!("the installer failed: {}", last.trim()));
    }
    Ok(exe)
}

/// The folder the installer writes `bin/craft-zero` into: the one this program came from, unless
/// Homebrew keeps it.
fn install_dir(exe: &Path) -> Result<PathBuf, String> {
    if homebrew(exe).is_some() {
        return Err(HOMEBREW_UPDATES.into());
    }
    match exe.parent() {
        Some(bin) if bin.file_name().is_some_and(|n| n == "bin") => Ok(bin.parent().unwrap_or(bin).to_path_buf()),
        _ => Err(format!(
            "CraftZero runs from {}, which the installer can't update; reinstall it with the command in the README",
            exe.display()
        )),
    }
}

pub const BREW_UPGRADE: &str = "brew upgrade craft-zero";
pub const HOMEBREW_UPDATES: &str = "CraftZero came from Homebrew, which updates it: run brew upgrade craft-zero";

/// Homebrew keeps each version in `<prefix>/Cellar/craft-zero/<version>/bin`, and upgrades CraftZero
/// itself. For a program there, the path that follows upgrades: `<prefix>/opt/craft-zero/bin/craft-zero`,
/// as the version's folder goes away with the next upgrade.
fn homebrew(exe: &Path) -> Option<PathBuf> {
    let bin = exe.parent().filter(|bin| bin.ends_with("bin"))?;
    let cellar = bin.parent()?.parent().filter(|formula| formula.ends_with("Cellar/craft-zero"))?;
    Some(cellar.parent()?.parent()?.join("opt/craft-zero/bin").join(exe.file_name()?))
}

/// What updates this CraftZero, when that's not CraftZero itself.
pub fn updated_by() -> Option<&'static str> {
    program().ok().and_then(|exe| homebrew(&exe)).map(|_| BREW_UPGRADE)
}

/// How to run this program again after an upgrade, for a service or a restart.
pub fn lasting(exe: PathBuf) -> PathBuf {
    exe.canonicalize().ok().and_then(|real| homebrew(&real)).unwrap_or(exe)
}

/// Where this program is, past any symlink. On Windows that comes back as `\\?\C:\…`, which
/// the PowerShell installer can't install to, so it goes back to `C:\…`.
fn program() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    match exe.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => Ok(PathBuf::from(plain)),
        _ => Ok(exe),
    }
}

/// Named for its version: an agent's `craft-zero mcp` can keep an older one running, and locked.
fn old_exe(exe: &Path) -> PathBuf {
    exe.with_extension(format!("exe.{CURRENT}.old"))
}

pub fn remove_old_exes(exe: &Path) {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name()) else { return };
    let prefix = format!("{}.", name.to_string_lossy());
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = entry.file_name();
        let file = file.to_string_lossy();
        if file.starts_with(&prefix) && file.ends_with(".old") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn run_installer(script: &[u8], dir: &Path) -> Result<Output, String> {
    // PowerShell runs a script from a file, not from stdin.
    let file = std::env::temp_dir().join("craft-zero-installer.ps1");
    let mut cmd = if cfg!(windows) {
        std::fs::write(&file, script).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        let mut ps = Command::new("powershell");
        ps.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&file).stdin(Stdio::null());
        ps
    } else {
        let mut sh = Command::new("sh");
        sh.arg("-s").stdin(Stdio::piped());
        sh
    };
    let out = (|| {
        let mut child = cmd
            .env("CRAFT_ZERO_INSTALL_DIR", dir)
            .env("CRAFT_ZERO_NO_MODIFY_PATH", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run the installer: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(script).map_err(|e| e.to_string())?;
        }
        child.wait_with_output().map_err(|e| e.to_string())
    })();
    if cfg!(windows) {
        let _ = std::fs::remove_file(&file);
    }
    out
}

#[cfg(unix)]
fn restart_args(args: impl Iterator<Item = OsString>) -> Vec<OsString> {
    let mut args: Vec<OsString> = args.collect();
    // First, since it isn't an option of a subcommand like `network on`.
    if !args.iter().any(|a| a == "--no-open") {
        args.insert(0, "--no-open".into());
    }
    args
}

/// Same process, so the port, the data folder and a running service stay.
#[cfg(unix)]
pub fn restart(exe: &Path) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    Command::new(exe).args(restart_args(std::env::args_os().skip(1))).exec()
}

#[cfg(not(unix))]
pub fn restart(_exe: &Path) -> std::io::Error {
    if let Err(e) = crate::service::restart() {
        return std::io::Error::other(e.to_string());
    }
    std::thread::sleep(SERVICE_STOP);
    std::io::Error::other("the service did not restart")
}

/// On Windows only the service's board can restart: a running program can't replace itself there.
pub fn can_restart(home: &Path) -> bool {
    cfg!(unix) || crate::service::is_task_board(home)
}

/// The program file this process started from. `craft-zero update`, the installer, Homebrew or
/// `cargo install` replace it with a new file, and a running process keeps the old one, so
/// each long-running process watches for that and runs the new program in its place.
#[cfg(unix)]
#[derive(Clone)]
pub struct Exe {
    path: PathBuf,
    stamp: (u64, std::time::SystemTime),
}

#[cfg(unix)]
impl Exe {
    pub fn current() -> Option<Exe> {
        let path = lasting(std::env::current_exe().ok()?);
        let stamp = stamp(&path)?;
        Some(Exe { path, stamp })
    }

    /// One `stat`, cheap enough to check on every message.
    pub fn changed(&self) -> bool {
        stamp(&self.path).is_some_and(|s| s != self.stamp)
    }

    /// The new program, once it runs: a file still being written doesn't, and the next check tries again.
    pub fn replacement(&self) -> Option<&Path> {
        let runs = Command::new(&self.path)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        (self.changed() && runs).then_some(&self.path)
    }
}

#[cfg(unix)]
fn stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.ino(), meta.modified().ok()?))
}

/// Runs the new program as this process, with the same arguments.
#[cfg(unix)]
pub fn exec(exe: &Path, env: Option<(&str, &std::ffi::OsStr)>) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(exe);
    cmd.args(std::env::args_os().skip(1));
    if let Some((key, value)) = env {
        cmd.env(key, value);
    }
    cmd.exec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("99.0.0"));
        assert!(!newer(CURRENT));
        assert!(!newer("0.0.1"));
        assert!(!newer("not a version"));
    }

    #[test]
    fn removes_only_old_programs() {
        let tmp = tempfile::tempdir().unwrap();
        let keep = ["craft-zero.exe", "craft-zero.exe.bak", "other.exe.old", "craft-zero.old"];
        for f in keep.iter().chain(&["craft-zero.exe.0.2.1.old", "craft-zero.exe.0.3.0.old"]) {
            std::fs::write(tmp.path().join(f), "").unwrap();
        }
        remove_old_exes(&tmp.path().join("craft-zero.exe"));
        let mut left: Vec<_> =
            std::fs::read_dir(tmp.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["craft-zero.exe", "craft-zero.exe.bak", "craft-zero.old", "other.exe.old"]);
    }

    #[test]
    #[cfg(unix)]
    fn homebrew_updates_its_own_copy() {
        let brew = |p: &str| homebrew(Path::new(p)).map(|p| p.display().to_string());
        assert_eq!(
            brew("/opt/homebrew/Cellar/craft-zero/0.4.3/bin/craft-zero").as_deref(),
            Some("/opt/homebrew/opt/craft-zero/bin/craft-zero")
        );
        assert_eq!(
            brew("/home/linuxbrew/.linuxbrew/Cellar/craft-zero/0.4.3_1/bin/craft-zero").as_deref(),
            Some("/home/linuxbrew/.linuxbrew/opt/craft-zero/bin/craft-zero")
        );
        for elsewhere in [
            "/Users/a/.cargo/bin/craft-zero",
            "/opt/homebrew/Cellar/other/1.0/bin/craft-zero",
            "/opt/homebrew/bin/craft-zero",
        ] {
            assert_eq!(brew(elsewhere), None, "{elsewhere}");
        }

        let formula =
            br#"{"name":"craft-zero","versions":{"stable":"0.4.4","head":"HEAD","bottle":true},"revision":1}"#;
        assert_eq!(homebrew_version(formula).as_deref(), Some("0.4.4"), "the version brew upgrade installs");
        assert_eq!(homebrew_version(b"<html>Not Found</html>"), None);

        let refused = install_dir(Path::new("/opt/homebrew/Cellar/craft-zero/0.4.3/bin/craft-zero")).unwrap_err();
        assert!(refused.contains("run brew upgrade craft-zero"), "{refused}");
        assert_eq!(install_dir(Path::new("/Users/a/.cargo/bin/craft-zero")), Ok(PathBuf::from("/Users/a/.cargo")));
        assert!(install_dir(Path::new("/Users/a/Downloads/craft-zero")).is_err());

        // A service and a restart run the link Homebrew moves to each new version.
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("Cellar/craft-zero/0.4.3/bin/craft-zero");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        let real = tmp.path().canonicalize().unwrap();
        assert_eq!(lasting(exe), real.join("opt/craft-zero/bin/craft-zero"));
        let cargo = tmp.path().join("craft-zero");
        assert_eq!(lasting(cargo.clone()), cargo);
    }

    #[test]
    fn the_installer_gets_a_folder_it_can_use() {
        let exe = program().unwrap();
        assert!(exe.is_absolute() && exe.is_file(), "{}", exe.display());
        assert!(!exe.to_string_lossy().starts_with(r"\\?\"), "{}", exe.display());
    }

    #[test]
    #[cfg(unix)]
    fn restarts_without_opening_a_tab() {
        let args = |v: &[&str]| v.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(restart_args(args(&["--port", "4300"]).into_iter()), args(&["--no-open", "--port", "4300"]));
        assert_eq!(restart_args(args(&["network", "on"]).into_iter()), args(&["--no-open", "network", "on"]));
        assert_eq!(restart_args(args(&["--no-open"]).into_iter()), args(&["--no-open"]));
    }
}

#[cfg(test)]
mod updater_tests {
    use super::*;

    /// The release the board points at must answer, or the updater never knows there is
    /// a new version. The check runs against the live release, so it is skipped when
    /// the machine has no network.
    #[test]
    fn the_release_the_board_points_at_answers() {
        let Some(body) = curl(&format!("{}/dist-manifest.json", releases())) else {
            eprintln!("no network; skipping");
            return;
        };
        let manifest: serde_json::Value = serde_json::from_slice(&body).expect("the manifest is not valid JSON");
        // The release under the old name is still the latest one for a while, so both count.
        let release = manifest["releases"]
            .as_array()
            .and_then(|r| r.iter().find(|r| r["app_name"] == "craft-zero" || r["app_name"] == "craft-core"))
            .expect("the manifest has no craft-zero release");
        let version = release["app_version"].as_str().expect("the release has no version");
        assert!(!version.is_empty());
        // The release the board finds is the one it is running, unless it is older.
        assert!(!newer(version), "{version} is not newer than itself");
        assert!(!newer(CURRENT) || version == CURRENT, "the board is behind its own release");
    }
}
