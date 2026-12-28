//! Takes the new app from the disk image, checks who signed it and puts it in the place of the old one.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Version, quiet, succeeded};

pub const CURL: &str = "/usr/bin/curl";
/// Only apps with this name, signed by the developer of this program, are installed.
const REQUIREMENT: &str = concat!(
    "=anchor apple generic and identifier \"io.github.0furkancolak.",
    env!("CARGO_PKG_NAME"),
    "\" and certificate leaf[subject.OU] = \"8AVM64DR8S\""
);
/// Waits for the old program, whose window would otherwise come to the front again.
const START_AGAIN: &str =
    "while /bin/kill -0 \"$1\" 2>/dev/null; do /bin/sleep 0.2; done; /usr/bin/open -n \"$2\"";

/// The app must be in a folder that the user can change, and not in the disk image it came with.
pub fn can_replace(program: &Path) -> bool {
    let Some(app) = app_of(program) else { return false };
    let folder = app.parent().unwrap_or(&app);
    is_writable(folder) && is_writable(&app) && !is_translocated(&app)
}

/// `X.app` for `X.app/Contents/MacOS/x`.
fn app_of(program: &Path) -> Option<PathBuf> {
    let app = program.parent()?.parent()?.parent()?;
    let is_inside = program.strip_prefix(app).ok()?.starts_with("Contents/MacOS");
    (is_inside && app.extension() == Some(OsStr::new("app"))).then(|| app.to_path_buf())
}

/// macOS runs an app that was never moved out of the downloads from a changing place.
fn is_translocated(app: &Path) -> bool {
    app.components().any(|part| part.as_os_str() == "AppTranslocation")
}

fn is_writable(folder: &Path) -> bool {
    let test = quiet("/bin/test").arg("-w").arg(folder).status();
    test.is_ok_and(|status| status.success())
}

pub fn installer_name(version: Version) -> String {
    format!("{}-{version}-universal-apple-darwin.dmg", super::NAME)
}

/// The signature is checked on the copy that gets installed.
pub fn check_download(_installer: &Path, _version: Version) -> io::Result<()> {
    Ok(())
}

pub fn install(program: &Path, installer: &Path, version: Version) -> io::Result<()> {
    let app = app_of(program).ok_or_else(|| io::Error::other("this is not an installed app"))?;
    let new = app.with_file_name(format!(".{}-new.app", super::NAME));
    remove(&new)?;
    let result = copy_from_image(installer, &new)
        .and_then(|()| check(&new, version))
        .and_then(|()| replace(&app, &new));
    if result.is_err() {
        let _ = remove(&new);
    }
    result?;
    let _ = installer.parent().map(fs::remove_dir_all);
    start_after_the_end_of_this_program(&app)
}

fn copy_from_image(image: &Path, new: &Path) -> io::Result<()> {
    let mount = image.with_file_name("image");
    fs::create_dir(&mount).or_else(|error| if mount.is_dir() { Ok(()) } else { Err(error) })?;
    let mut attach = quiet("/usr/bin/hdiutil");
    attach.args(["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint"]).arg(&mount).arg(image);
    run(&mut attach)?;
    let copied = only_app_in(&mount).and_then(|app| run(quiet("/usr/bin/ditto").arg(app).arg(new)));
    run(quiet("/usr/bin/hdiutil").args(["detach", "-quiet", "-force"]).arg(&mount))?;
    copied
}

fn only_app_in(folder: &Path) -> io::Result<PathBuf> {
    let paths = fs::read_dir(folder)?.filter_map(|entry| Some(entry.ok()?.path()));
    let mut apps = paths.filter(|path| path.extension() == Some(OsStr::new("app")) && !path.is_symlink());
    apps.next().ok_or_else(|| io::Error::other("the disk image has no app"))
}

fn check(app: &Path, version: Version) -> io::Result<()> {
    run(quiet("/usr/bin/codesign").args(["--verify", "--deep", "--strict", "-R", REQUIREMENT]).arg(app))
        .map_err(|error| io::Error::other(format!("the signature of the download is not valid: {error}")))?;
    let mut read = quiet("/usr/bin/plutil");
    read.args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"));
    let found = succeeded(read.output()?)?;
    if String::from_utf8_lossy(&found).trim() == version.to_string() {
        Ok(())
    } else {
        Err(io::Error::other(format!("the download is not version {version}")))
    }
}

/// The old app comes back if the new one cannot take its place.
fn replace(app: &Path, new: &Path) -> io::Result<()> {
    let old = app.with_file_name(format!(".{}-old.app", super::NAME));
    remove(&old)?;
    fs::rename(app, &old)?;
    if let Err(error) = fs::rename(new, app) {
        fs::rename(&old, app)?;
        return Err(error);
    }
    // The new app is in place, so a rest of the old one is not worth a message.
    let _ = remove(&old);
    Ok(())
}

fn remove(app: &Path) -> io::Result<()> {
    if app.symlink_metadata().is_ok() { fs::remove_dir_all(app) } else { Ok(()) }
}

fn start_after_the_end_of_this_program(app: &Path) -> io::Result<()> {
    let id = std::process::id().to_string();
    quiet("/bin/sh").args(["-c", START_AGAIN, "sh", &id]).arg(app).spawn().map(drop)
}

fn run(command: &mut Command) -> io::Result<()> {
    succeeded(command.output()?).map(drop)
}

#[cfg(test)]
#[path = "macos/tests.rs"]
mod tests;
