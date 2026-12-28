//! Finds a newer release on GitHub and installs it when the user asks for that.
//!
//! The network is used through the `curl` of the system, so the program itself needs no code for it.

#[cfg(target_os = "linux")]
#[path = "update/linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "update/macos.rs"]
mod system;
#[cfg(windows)]
#[path = "update/windows.rs"]
mod system;

pub mod choice;

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const NAME: &str = env!("CARGO_PKG_NAME");
const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const LOOKUP_SECONDS: &str = "20";
const DOWNLOAD_SECONDS: &str = "900";
const MAX_DOWNLOAD_BYTES: &str = "500000000";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
}

impl Version {
    /// Accepts three numbers only, because the text becomes part of addresses and file names.
    fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.split('.').map(|number| {
            let is_plain = number.bytes().all(|byte| byte.is_ascii_digit());
            is_plain.then(|| number.parse().ok()).flatten()
        });
        let version = Self { major: numbers.next()??, minor: numbers.next()??, patch: numbers.next()?? };
        numbers.next().is_none().then_some(version)
    }

    fn current() -> Option<Self> {
        Self::parse(env!("CARGO_PKG_VERSION"))
    }

    /// Where a person can download this version.
    pub fn page(self) -> String {
        format!("{RELEASES}/tag/v{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// How this copy of the program can get a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The program replaces itself.
    Install,
    /// It came from a package manager or an archive, so the user gets the page of the release.
    Page,
}

pub fn way() -> Way {
    match std::env::current_exe() {
        Ok(program) if system::can_replace(&program) => Way::Install,
        _ => Way::Page,
    }
}

/// The newest release if it is newer than this program. Waits for the network.
pub fn find_newer() -> io::Result<Option<Version>> {
    // The address of the newest release leads to the address of its tag.
    let latest = format!("{RELEASES}/latest");
    let nowhere = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let arguments = ["--head", "--output", nowhere, "--write-out", "%{redirect_url}", &latest];
    let output = curl(LOOKUP_SECONDS).args(arguments).output()?;
    let address = String::from_utf8_lossy(&succeeded(output)?).into_owned();
    let newest = version_of(&address).ok_or_else(|| io::Error::other("GitHub gave no version"))?;
    Ok((Some(newest) > Version::current()).then_some(newest))
}

fn version_of(address: &str) -> Option<Version> {
    Version::parse(address.trim().strip_prefix(RELEASES)?.strip_prefix("/tag/v")?)
}

/// Returns the downloaded installer. Waits for the network.
pub fn download(version: Version) -> io::Result<PathBuf> {
    let folder = std::env::temp_dir().join(format!("{NAME}-update"));
    // An earlier download that was not installed.
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir(&folder)?;
    let installer = fetch(version, &system::installer_name(version), &folder)?;
    system::check_download(&installer, version)?;
    Ok(installer)
}

fn fetch(version: Version, name: &str, folder: &Path) -> io::Result<PathBuf> {
    let path = folder.join(name);
    let address = format!("{RELEASES}/download/v{version}/{name}");
    let mut command = curl(DOWNLOAD_SECONDS);
    command.args(["--location", "--proto-redir", "=https", "--max-filesize", MAX_DOWNLOAD_BYTES]);
    succeeded(command.arg("--output").arg(&path).arg(address).output()?)?;
    Ok(path)
}

/// Installs what `download` returned. The new version starts as soon as this program has ended.
pub fn install(installer: &Path, version: Version) -> io::Result<()> {
    system::install(&std::env::current_exe()?, installer, version)
}

fn curl(seconds: &str) -> Command {
    let mut command = quiet(system::CURL);
    // The settings of the user for curl must come first to be left out.
    command.args(["--disable", "--silent", "--show-error", "--fail", "--proto", "=https"]);
    command.args(["--max-time", seconds]);
    command
}

/// Without input, and on Windows without a console window.
fn quiet(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// What a command printed, or its last message when it failed.
fn succeeded(output: std::process::Output) -> io::Result<Vec<u8>> {
    if output.status.success() {
        return Ok(output.stdout);
    }
    let messages = String::from_utf8_lossy(&output.stderr);
    let reason = messages.lines().rfind(|line| !line.trim().is_empty());
    Err(io::Error::other(reason.map_or_else(|| output.status.to_string(), str::to_string)))
}

#[cfg(test)]
mod tests;
