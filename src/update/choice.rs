//! Whether the program looks for new versions by itself. A file stands for "no".

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const FILE: &str = "no-update-check";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checks {
    On,
    Off,
}

impl Checks {
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }
}

pub fn read() -> Checks {
    folder().map_or(Checks::On, |folder| read_in(&folder))
}

pub fn write(checks: Checks) -> io::Result<()> {
    write_in(&folder().ok_or_else(|| io::Error::other("your home folder is not known"))?, checks)
}

fn folder() -> Option<PathBuf> {
    let settings = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::home_dir().map(|home| home.join("Library/Application Support"))
    } else {
        let chosen = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let usual = || std::env::home_dir().map(|home| home.join(".config"));
        chosen.filter(|folder| folder.is_absolute()).or_else(usual)
    };
    Some(settings?.join(super::NAME))
}

fn read_in(folder: &Path) -> Checks {
    if folder.join(FILE).exists() { Checks::Off } else { Checks::On }
}

fn write_in(folder: &Path, checks: Checks) -> io::Result<()> {
    let file = folder.join(FILE);
    match checks {
        Checks::Off => {
            fs::create_dir_all(folder)?;
            fs::write(file, "")
        }
        Checks::On => match fs::remove_file(file) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests;
