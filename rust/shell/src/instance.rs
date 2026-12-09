//! Southstar — crash detection: every running browser holds a lock file, and a lock file nobody holds is left by a run that crashed.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

const PREFIX: &str = "instance-";
const SUFFIX: &str = ".lock";

pub struct InstanceLock {
    path: PathBuf,
    file: File,
}

fn lock_dir() -> Option<PathBuf> {
    let config = southstar_glib::path_from_bytes(&southstar_glib::user_config_dir())?;
    Some(config.join("southstar"))
}

fn is_instance_lock(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(SUFFIX))
        .is_some_and(|id| id.len() == 36 && id.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit()))
}

#[cfg(not(windows))]
fn create_held(path: &Path) -> Option<File> {
    let mut pending = path.as_os_str().to_owned();
    pending.push(".new");
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&pending)
        .ok()?;
    if file.try_lock().is_err() || std::fs::rename(&pending, path).is_err() {
        let _ = std::fs::remove_file(&pending);
        return None;
    }
    Some(file)
}

#[cfg(windows)]
fn create_held(path: &Path) -> Option<File> {
    use std::os::windows::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)
        .ok()
}

#[cfg(not(windows))]
fn remove_if_abandoned(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    file.try_lock().is_ok() && std::fs::remove_file(path).is_ok()
}

#[cfg(windows)]
fn remove_if_abandoned(path: &Path) -> bool {
    std::fs::remove_file(path).is_ok()
}

fn remove_abandoned(dir: &Path, mine: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut removed = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let ours = path == mine;
        if !ours && entry.file_name().to_str().is_some_and(is_instance_lock) {
            removed |= remove_if_abandoned(&path);
        }
    }
    removed
}

impl InstanceLock {
    pub fn acquire() -> Option<(InstanceLock, bool)> {
        let dir = lock_dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        let id = southstar_sandbox::uuid_v4()?;
        let path = dir.join(format!("{PREFIX}{id}{SUFFIX}"));
        let file = create_held(&path)?;
        let previous_run_crashed = remove_abandoned(&dir, &path);
        Some((InstanceLock { path, file }, previous_run_crashed))
    }

    pub fn release(self) {
        let InstanceLock { path, file } = self;
        if cfg!(windows) {
            drop(file);
            let _ = std::fs::remove_file(&path);
        } else {
            let _ = std::fs::remove_file(&path);
            drop(file);
        }
    }
}
