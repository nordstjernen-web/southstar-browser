//! Southstar xtask — profile-guided optimization: trains an instrumented JavaScript shell and hands its profile to the build.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command as Process;

pub const SHELL: &str = "southstar-jsshell";
const WORKLOAD: &str = "scripts/pgo/workload.js";

fn run(process: &mut Process, what: &str) -> Result<(), String> {
    let status = process
        .status()
        .map_err(|err| format!("cannot run {what}: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed"))
    }
}

const FLAG_SEPARATOR: char = '\u{1f}';

fn rustflags(flag: &str) -> String {
    let mut flags: Vec<String> = match (env::var("CARGO_ENCODED_RUSTFLAGS"), env::var("RUSTFLAGS"))
    {
        (Ok(encoded), _) => encoded.split(FLAG_SEPARATOR).map(str::to_owned).collect(),
        (_, Ok(plain)) => plain.split_whitespace().map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    flags.retain(|existing| !existing.is_empty());
    flags.push(flag.to_owned());
    flags.join(&FLAG_SEPARATOR.to_string())
}

fn rustc_output(arguments: &[&str]) -> Option<String> {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let output = Process::new(rustc).args(arguments).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn toolchain_profdata() -> Option<PathBuf> {
    let sysroot = rustc_output(&["--print", "sysroot"])?;
    let version = rustc_output(&["-vV"])?;
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))?;
    let tool = Path::new(sysroot.trim())
        .join("lib/rustlib")
        .join(host.trim())
        .join("bin")
        .join(format!("llvm-profdata{}", env::consts::EXE_SUFFIX));
    tool.is_file().then_some(tool)
}

fn profdata_tool() -> OsString {
    env::var_os("LLVM_PROFDATA")
        .or_else(|| toolchain_profdata().map(PathBuf::into_os_string))
        .unwrap_or_else(|| OsString::from("llvm-profdata"))
}

fn raw_profiles(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "profraw")
        })
        .collect()
}

pub fn work_dir(target_dir: &Path) -> Result<PathBuf, String> {
    std::path::absolute(target_dir)
        .map(|target| target.join("pgo"))
        .map_err(|err| format!("cannot resolve {}: {err}", target_dir.display()))
}

pub fn train(mut instrumented: Process, root: &Path, work: &Path) -> Result<String, String> {
    let raw = work.join("raw");
    let merged = work.join("southstar.profdata");
    if raw.exists() {
        std::fs::remove_dir_all(&raw)
            .map_err(|err| format!("cannot clear {}: {err}", raw.display()))?;
    }
    std::fs::create_dir_all(&raw)
        .map_err(|err| format!("cannot create {}: {err}", raw.display()))?;

    eprintln!("southstar: building the instrumented JavaScript shell");
    run(
        instrumented.args(["--bin", SHELL]).env(
            "CARGO_ENCODED_RUSTFLAGS",
            rustflags(&format!("-Cprofile-generate={}", raw.display())),
        ),
        "the instrumented build",
    )?;

    eprintln!("southstar: running {WORKLOAD}");
    let shell = work
        .join("release")
        .join(format!("{SHELL}{}", env::consts::EXE_SUFFIX));
    run(
        Process::new(shell)
            .current_dir(root)
            .args(["run", WORKLOAD])
            .env("LLVM_PROFILE_FILE", raw.join("shell-%p.profraw")),
        "the training run",
    )?;

    let profiles = raw_profiles(&raw);
    if profiles.is_empty() {
        return Err(format!(
            "the training run wrote no profile into {}",
            raw.display()
        ));
    }
    run(
        Process::new(profdata_tool())
            .arg("merge")
            .arg("-o")
            .arg(&merged)
            .args(profiles),
        "llvm-profdata (install LLVM or rustup's llvm-tools component, or set LLVM_PROFDATA)",
    )?;
    Ok(rustflags(&format!("-Cprofile-use={}", merged.display())))
}
