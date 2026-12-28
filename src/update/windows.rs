//! Runs the setup program of the new version, which replaces the files and starts the program again.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Stdio;

use super::{Version, fetch, quiet, succeeded};

pub const CURL: &str = r"C:\Windows\System32\curl.exe";
const CERTUTIL: &str = r"C:\Windows\System32\certutil.exe";
const SUMS: &str = "SHA256SUMS";
/// Left by the setup program. Copies from Scoop or an archive do not have it.
const UNINSTALLER: &str = "unins000.exe";
const HASH_LENGTH: usize = 64;

pub fn can_replace(program: &Path) -> bool {
    program.with_file_name(UNINSTALLER).is_file()
}

pub fn installer_name(version: Version) -> String {
    format!("{}-{version}-x86_64-pc-windows-msvc-setup.exe", super::NAME)
}

/// The setup program is not signed, so its checksum has to be the one of the release.
pub fn check_download(installer: &Path, version: Version) -> io::Result<()> {
    let folder = installer.parent().unwrap_or(installer);
    let sums = fs::read_to_string(fetch(version, SUMS, folder)?)?;
    let expected = listed_hash(&sums, &installer_name(version));
    let output = quiet(CERTUTIL).arg("-hashfile").arg(installer).arg("SHA256").output()?;
    let actual = printed_hash(&String::from_utf8_lossy(&succeeded(output)?));
    match (expected, actual) {
        (Some(expected), Some(actual)) if expected == actual => Ok(()),
        _ => Err(io::Error::other("the download does not have the checksum of the release")),
    }
}

/// The line of a file in the format of `sha256sum`.
fn listed_hash(sums: &str, name: &str) -> Option<String> {
    let mut lines = sums.lines().filter_map(|line| line.split_once(' '));
    let (hash, _) = lines.find(|(_, file)| file.trim_start_matches([' ', '*']) == name)?;
    is_hash(hash).then(|| hash.to_lowercase())
}

/// `certutil` prints the hash between two sentences in the language of the system.
fn printed_hash(output: &str) -> Option<String> {
    let mut lines = output.lines().map(|line| line.replace(' ', ""));
    lines.find(|line| is_hash(line)).map(|line| line.to_lowercase())
}

fn is_hash(text: &str) -> bool {
    text.len() == HASH_LENGTH && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn install(_program: &Path, installer: &Path, _version: Version) -> io::Result<()> {
    // `/startagain` is read by packaging/windows/setup.iss.
    let arguments = ["/SILENT", "/NORESTART", "/STARTAGAIN=yes"];
    // The window has closed its console, so its output cannot be passed on.
    let mut setup = quiet(installer);
    setup.args(arguments).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
}

#[cfg(test)]
#[path = "windows/tests.rs"]
mod tests;
