//! Southstar xtask — profile-guided optimization: trains an instrumented JavaScript shell and hands its profile to the build.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use std::env;
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::time::SystemTime;

pub const SHELL: &str = "southstar-jsshell";
const WORKLOAD: &str = "scripts/pgo/workload.js";
const MERGED_EXTENSION: &str = "profdata";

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

fn llvm_major(version_output: &str) -> Option<u32> {
    let (_, after) = version_output.split_once("LLVM version")?;
    let digits: String = after
        .trim_start_matches([':', ' '])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

pub fn unavailable() -> Option<String> {
    let tool = profdata_tool();
    let Some(tool_major) = Process::new(&tool)
        .arg("--version")
        .output()
        .ok()
        .and_then(|output| llvm_major(&String::from_utf8_lossy(&output.stdout)))
    else {
        return Some(format!(
            "{} was not found (install LLVM or rustup's llvm-tools component, or set LLVM_PROFDATA)",
            tool.to_string_lossy()
        ));
    };
    let rustc_major = rustc_output(&["-vV"]).and_then(|version| llvm_major(&version));
    match rustc_major {
        Some(major) if major != tool_major => Some(format!(
            "{} is LLVM {tool_major} and rustc uses LLVM {major}",
            tool.to_string_lossy()
        )),
        _ => None,
    }
}

fn files_with_extension(directory: &Path, wanted: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == wanted)
        })
        .collect()
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn merged_profiles(work: &Path) -> Vec<PathBuf> {
    files_with_extension(work, MERGED_EXTENSION)
}

fn current_profile(work: &Path, inputs: &[&Path]) -> Option<PathBuf> {
    let [profile] = <[PathBuf; 1]>::try_from(merged_profiles(work)).ok()?;
    let trained = modified(&profile)?;
    inputs
        .iter()
        .all(|input| modified(input).is_some_and(|changed| changed <= trained))
        .then_some(profile)
}

fn content_name(path: &Path) -> Result<String, String> {
    let bytes =
        std::fs::read(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    Ok(format!("{:016x}.{MERGED_EXTENSION}", hasher.finish()))
}

pub fn work_dir(target_dir: &Path) -> Result<PathBuf, String> {
    std::path::absolute(target_dir)
        .map(|target| target.join("pgo"))
        .map_err(|err| format!("cannot resolve {}: {err}", target_dir.display()))
}

fn profile_use(profile: &Path) -> String {
    rustflags(&format!("-Cprofile-use={}", profile.display()))
}

pub fn train(mut instrumented: Process, root: &Path, work: &Path) -> Result<String, String> {
    let raw = work.join("raw");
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

    let shell = work
        .join("release")
        .join(format!("{SHELL}{}", env::consts::EXE_SUFFIX));
    let workload = root.join(WORKLOAD);
    if let Some(profile) = current_profile(work, &[&shell, &workload]) {
        eprintln!("southstar: reusing the profile {}", profile.display());
        return Ok(profile_use(&profile));
    }

    for stale in files_with_extension(&raw, "profraw") {
        std::fs::remove_file(&stale)
            .map_err(|err| format!("cannot remove {}: {err}", stale.display()))?;
    }
    eprintln!("southstar: running {WORKLOAD}");
    run(
        Process::new(shell)
            .current_dir(root)
            .args(["run", WORKLOAD])
            .env("LLVM_PROFILE_FILE", raw.join("shell-%p.profraw")),
        "the training run",
    )?;

    let profiles = files_with_extension(&raw, "profraw");
    if profiles.is_empty() {
        return Err(format!(
            "the training run wrote no profile into {}",
            raw.display()
        ));
    }
    let merging = raw.join("merged");
    run(
        Process::new(profdata_tool())
            .arg("merge")
            .arg("-o")
            .arg(&merging)
            .args(profiles),
        "llvm-profdata",
    )?;
    for old in merged_profiles(work) {
        std::fs::remove_file(&old)
            .map_err(|err| format!("cannot remove {}: {err}", old.display()))?;
    }
    let profile = work.join(content_name(&merging)?);
    std::fs::rename(&merging, &profile)
        .map_err(|err| format!("cannot write {}: {err}", profile.display()))?;
    Ok(profile_use(&profile))
}
