//! A package needs the administrator, so on Linux the user gets the page of the release.

use std::io;
use std::path::Path;

use super::Version;

pub const CURL: &str = "curl";

pub fn can_replace(_program: &Path) -> bool {
    false
}

pub fn installer_name(version: Version) -> String {
    format!("{}_{version}_amd64.deb", super::NAME)
}

pub fn check_download(_installer: &Path, _version: Version) -> io::Result<()> {
    Ok(())
}

pub fn install(_program: &Path, _installer: &Path, _version: Version) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}
