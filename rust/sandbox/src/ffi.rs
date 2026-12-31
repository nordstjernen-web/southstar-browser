//! Southstar — startup security's entry points, and the system calls behind them.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use core::ffi::CStr;
#[cfg(target_os = "linux")]
use core::ffi::{c_char, c_int};
#[cfg(target_os = "linux")]
use southstar_unicode::until_nul;
use std::ffi::CString;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use southstar_glib::{self as glib, LogLevel};

#[cfg(any(target_os = "linux", target_os = "macos"))]
unsafe extern "C" {
    #[cfg(target_os = "linux")]
    fn g_printerr(format: *const c_char, ...);
    fn geteuid() -> u32;
    fn getuid() -> u32;
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions and touches no memory.
    let effective = unsafe { geteuid() };
    // SAFETY: getuid has no preconditions and touches no memory.
    let real = unsafe { getuid() };
    effective == 0 || real == 0
}

fn log(level: LogLevel, message: &str) {
    southstar_glib::log(level, message.as_bytes());
}

fn warning(message: &str) {
    log(LogLevel::Warning, message);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn info(message: &str) {
    log(LogLevel::Info, message);
}

#[cfg(target_os = "linux")]
fn strerror(errnum: c_int) -> String {
    let message = std::io::Error::from_raw_os_error(errnum).to_string();
    match message.rsplit_once(" (os error ") {
        Some((detail, _)) => detail.to_owned(),
        None => message,
    }
}

fn getenv(name: &CStr) -> Option<Vec<u8>> {
    glib::env_bytes(name.to_str().ok()?)
}

fn env_flag(name: &CStr) -> bool {
    getenv(name).is_some_and(|value| {
        let value = value.trim_ascii();
        !value.is_empty()
            && ![&b"0"[..], b"false", b"no", b"off"]
                .iter()
                .any(|off| value.eq_ignore_ascii_case(off))
    })
}

static WRITABLE_DIRS: Mutex<Vec<CString>> = Mutex::new(Vec::new());
static EXEC_DIRS: Mutex<Vec<CString>> = Mutex::new(Vec::new());
static GPU_DEVICES_ALLOWED: AtomicBool = AtomicBool::new(false);
static RENDERER: AtomicBool = AtomicBool::new(false);

fn remember(list: &Mutex<Vec<CString>>, dir: &[u8]) {
    if !dir.is_empty()
        && let Ok(dir) = CString::new(dir)
    {
        list.lock().unwrap_or_else(|e| e.into_inner()).push(dir);
    }
}

#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
fn remembered(list: &Mutex<Vec<CString>>) -> Vec<CString> {
    list.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn add_writable_dir(dir: &[u8]) {
    remember(&WRITABLE_DIRS, dir);
}

pub fn add_exec_dir(dir: &[u8]) {
    remember(&EXEC_DIRS, dir);
}

pub fn allow_gpu_devices() {
    GPU_DEVICES_ALLOWED.store(true, Ordering::Relaxed);
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn gpu_devices_allowed() -> bool {
    GPU_DEVICES_ALLOWED.load(Ordering::Relaxed)
}

pub fn confine_as_renderer() {
    RENDERER.store(true, Ordering::Relaxed);
}

#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
fn is_renderer() -> bool {
    RENDERER.load(Ordering::Relaxed)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn glib_dir(get: fn() -> Vec<u8>) -> Option<Vec<u8>> {
    Some(get()).filter(|dir| !dir.is_empty())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn build_filename(parts: &[&[u8]]) -> Vec<u8> {
    let mut result = Vec::new();
    let mut have_leading = false;
    let mut is_first = true;
    let mut single = None;
    let mut trailing: &[u8] = &[];
    for element in parts
        .iter()
        .copied()
        .filter(|e| !e.is_empty() && !e.contains(&0))
    {
        let start = element.iter().take_while(|&&b| b == b'/').count();
        let end = element[start..]
            .iter()
            .rposition(|&b| b != b'/')
            .map_or(start, |last| start + last + 1);
        let last_trailing = element[..end]
            .iter()
            .rposition(|&b| b != b'/')
            .map_or(0, |last| last + 1);
        trailing = &element[last_trailing..];
        if have_leading {
            single = None;
        } else {
            if last_trailing <= start {
                single = Some(element);
            }
            result.extend_from_slice(&element[..start]);
            have_leading = true;
        }
        if end == start {
            continue;
        }
        if !is_first {
            result.push(b'/');
        }
        result.extend_from_slice(&element[start..end]);
        is_first = false;
    }
    if let Some(single) = single {
        return single.to_vec();
    }
    result.extend_from_slice(trailing);
    result
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn os_path(path: &[u8]) -> Option<&std::path::Path> {
    use std::os::unix::ffi::OsStrExt;
    (!path.contains(&0)).then(|| std::path::Path::new(std::ffi::OsStr::from_bytes(path)))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn mkdir_with_parents(path: &[u8]) {
    use std::os::unix::fs::DirBuilderExt;
    if let Some(path) = os_path(path) {
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn own_dir(base: &[u8], rest: &[&[u8]]) -> Vec<u8> {
    let mut parts = vec![base];
    parts.extend_from_slice(rest);
    let dir = build_filename(&parts);
    mkdir_with_parents(&dir);
    dir
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn download_dir() -> Option<Vec<u8>> {
    glib_dir(glib::download_dir)
}

#[cfg(target_os = "linux")]
fn file_test(path: &[u8], test: glib::GFileTest) -> bool {
    let Some(metadata) = os_path(path).map(std::fs::metadata) else {
        return false;
    };
    let Ok(metadata) = metadata else {
        return false;
    };
    (test & glib::FILE_TEST_EXISTS != 0)
        || (test & glib::FILE_TEST_IS_REGULAR != 0 && metadata.is_file())
        || (test & glib::FILE_TEST_IS_DIR != 0 && metadata.is_dir())
}

#[cfg(target_os = "linux")]
fn dirname(path: &[u8]) -> Vec<u8> {
    let path = until_nul(path);
    let Some(mut base) = path.iter().rposition(|&b| b == b'/') else {
        return b".".to_vec();
    };
    while base > 0 && path[base] == b'/' {
        base -= 1;
    }
    path[..=base].to_vec()
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{
        EXEC_DIRS, WRITABLE_DIRS, build_filename, dirname, download_dir, env_flag, file_test,
        getenv, glib_dir, gpu_devices_allowed, info, is_renderer, own_dir, remembered, strerror,
        warning,
    };
    use crate::landlock::{self, Access};
    use core::ffi::{c_char, c_int, c_long, c_void};
    use core::ptr;
    use southstar_glib as glib;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;

    const SYS_LANDLOCK_CREATE_RULESET: c_long = 444;
    const SYS_LANDLOCK_ADD_RULE: c_long = 445;
    const SYS_LANDLOCK_RESTRICT_SELF: c_long = 446;
    const LANDLOCK_CREATE_RULESET_VERSION: u32 = 1;
    const LANDLOCK_RULE_PATH_BENEATH: c_int = 1;
    const O_PATH: c_int = 0o10000000;
    #[cfg(any(
        target_arch = "arm",
        target_arch = "aarch64",
        target_arch = "powerpc",
        target_arch = "powerpc64",
        target_arch = "m68k"
    ))]
    const O_DIRECTORY_NOFOLLOW: c_int = 0o40000 | 0o100000;
    #[cfg(not(any(
        target_arch = "arm",
        target_arch = "aarch64",
        target_arch = "powerpc",
        target_arch = "powerpc64",
        target_arch = "m68k"
    )))]
    const O_DIRECTORY_NOFOLLOW: c_int = 0o200000 | 0o400000;
    pub(super) const PR_SET_NO_NEW_PRIVS: c_int = 38;
    const ENOSYS: c_int = 38;
    const EOPNOTSUPP: c_int = 95;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
    }

    #[repr(C, packed)]
    struct PathBeneathAttr {
        allowed_access: u64,
        parent_fd: i32,
    }

    unsafe extern "C" {
        fn syscall(number: c_long, ...) -> c_long;
        pub(super) fn prctl(option: c_int, ...) -> c_int;
        fn _exit(status: c_int) -> !;
    }

    pub(super) fn set_no_new_privs() -> bool {
        // SAFETY: PR_SET_NO_NEW_PRIVS takes integer arguments only and touches no memory.
        let status = unsafe {
            prctl(
                PR_SET_NO_NEW_PRIVS,
                1 as c_long,
                0 as c_long,
                0 as c_long,
                0 as c_long,
            )
        };
        status == 0
    }

    pub(super) fn errno() -> c_int {
        std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
    }

    pub(super) fn require_or_die(what: &str) {
        if env_flag(c"NS_REQUIRE_SANDBOX") {
            refuse_to_run(&format!("{what}, but NS_REQUIRE_SANDBOX is set"));
        }
    }

    pub(super) fn refuse_to_run(why: &str) -> ! {
        let message =
            format!("southstar: {why} \u{2014} refusing to run untrusted content unconfined.\n");
        let message = std::ffi::CString::new(message).unwrap_or_default();
        // SAFETY: the format is a literal "%s" and its one argument is a NUL-terminated string that outlives the call.
        unsafe { super::g_printerr(c"%s".as_ptr(), message.as_ptr()) };
        // SAFETY: _exit ends the process at once, so nothing runs unconfined after the message.
        unsafe { _exit(70) }
    }

    fn create_ruleset(attr: Option<&RulesetAttr>, flags: u32) -> c_int {
        let (attr, size) = match attr {
            Some(attr) => (
                (attr as *const RulesetAttr).cast::<c_void>(),
                core::mem::size_of::<RulesetAttr>(),
            ),
            None => (ptr::null(), 0),
        };
        // SAFETY: attr is null with size 0 or points at a live RulesetAttr of exactly size bytes, which the kernel only reads during the call.
        unsafe {
            syscall(
                SYS_LANDLOCK_CREATE_RULESET,
                attr,
                size as c_long,
                c_long::from(flags),
            ) as c_int
        }
    }

    fn open_path(path: &[u8], flags: c_int) -> std::io::Result<std::fs::File> {
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(flags)
            .open(std::ffi::OsStr::from_bytes(path))
    }

    struct Ruleset(OwnedFd);

    impl Ruleset {
        fn allow(&self, access: u64, path: &[u8]) {
            if let Ok(file) = open_path(path, O_PATH) {
                self.add(access, &file);
            }
        }

        fn allow_own(&self, access: u64, path: &[u8]) {
            match open_path(path, O_PATH | O_DIRECTORY_NOFOLLOW) {
                Ok(file) => self.add(access, &file),
                Err(error) => warning(&format!(
                    "landlock: not granting access to {}: {error}; it must be a directory, not a symbolic link",
                    String::from_utf8_lossy(path)
                )),
            }
        }

        fn add(&self, access: u64, file: &std::fs::File) {
            let rule = PathBeneathAttr {
                allowed_access: access,
                parent_fd: file.as_raw_fd(),
            };
            // SAFETY: rule is a live PathBeneathAttr the kernel only reads during the call, and both descriptors stay open across it.
            unsafe {
                syscall(
                    SYS_LANDLOCK_ADD_RULE,
                    c_long::from(self.0.as_raw_fd()),
                    c_long::from(LANDLOCK_RULE_PATH_BENEATH),
                    (&raw const rule).cast::<c_void>(),
                    0 as c_long,
                )
            };
        }
    }

    fn allow_gpu_device_nodes(rules: &Ruleset, fs_read: u64) {
        rules.allow(fs_read | landlock::WRITE_FILE, b"/dev/dri");
        let Ok(entries) = std::fs::read_dir("/dev") else {
            return;
        };
        let fs_dev = landlock::READ_FILE | landlock::WRITE_FILE;
        for entry in entries.flatten() {
            if !entry.file_name().as_bytes().starts_with(b"nvidia") {
                continue;
            }
            let path = entry.path();
            let access = if path.is_dir() {
                fs_read | landlock::WRITE_FILE
            } else {
                fs_dev
            };
            rules.allow(access, path.as_os_str().as_bytes());
        }
    }

    fn require_single_thread() {
        let threads = std::fs::read_dir("/proc/self/task").map_or(1, Iterator::count);
        if threads > 1 {
            refuse_to_run(&format!(
                "the renderer is running {threads} threads before its sandbox, and Landlock would confine only one"
            ));
        }
    }

    pub(super) fn sandbox_init(self_exe: Option<&[u8]>) {
        if env_flag(c"NS_NO_SANDBOX") {
            return;
        }
        let renderer = is_renderer();
        if renderer {
            require_single_thread();
        }
        let abi = create_ruleset(None, LANDLOCK_CREATE_RULESET_VERSION);
        let access = Access::for_abi(abi);
        let (fs_read, fs_write, fs_exec) = (access.read, access.write, access.exec);
        let fs_rw = access.read_write();
        let attr = RulesetAttr {
            handled_access_fs: access.all(),
        };
        let fd = create_ruleset(Some(&attr), 0);
        if fd < 0 {
            let err = errno();
            if err != ENOSYS && err != EOPNOTSUPP {
                info(&format!(
                    "landlock: create_ruleset failed: {}",
                    strerror(err)
                ));
            }
            require_or_die("Landlock filesystem sandbox is unavailable");
            return;
        }
        // SAFETY: fd is the ruleset descriptor landlock_create_ruleset just returned, owned by nothing else.
        let rules = Ruleset(unsafe { OwnedFd::from_raw_fd(fd) });
        if !set_no_new_privs() {
            info(&format!(
                "landlock: PR_SET_NO_NEW_PRIVS failed: {}",
                strerror(errno())
            ));
        }

        rules.allow(landlock::READ_FILE, b"/dev/urandom");
        rules.allow(
            landlock::READ_FILE | landlock::WRITE_FILE | (fs_write & landlock::TRUNCATE),
            b"/dev/null",
        );
        for dir in crate::SYSTEM_EXEC_DIRS {
            rules.allow(fs_read | fs_exec, dir.as_bytes());
        }
        for dir in crate::SYSTEM_READ_DIRS {
            rules.allow(fs_read, dir.as_bytes());
        }
        let fs_dev = landlock::READ_FILE | landlock::WRITE_FILE;
        for index in 0..64 {
            let device = format!("/dev/video{index}");
            if file_test(device.as_bytes(), glib::FILE_TEST_EXISTS) {
                rules.allow(fs_dev, device.as_bytes());
            }
        }
        if gpu_devices_allowed() {
            allow_gpu_device_nodes(&rules, fs_read);
        }
        if !renderer && file_test(b"/dev/snd", glib::FILE_TEST_IS_DIR) {
            rules.allow(fs_read | landlock::WRITE_FILE, b"/dev/snd");
        }
        if let Some(xauth) = getenv(c"XAUTHORITY").filter(|xauth| !renderer && !xauth.is_empty()) {
            rules.allow(landlock::READ_FILE, &xauth);
        }
        for name in [c"CURL_CA_BUNDLE", c"SSL_CERT_FILE"] {
            if let Some(bundle) =
                getenv(name).filter(|path| file_test(path, glib::FILE_TEST_IS_REGULAR))
            {
                rules.allow(landlock::READ_FILE, &bundle);
            }
        }
        if let Some(dir) =
            getenv(c"SSL_CERT_DIR").filter(|path| file_test(path, glib::FILE_TEST_IS_DIR))
        {
            rules.allow(fs_read, &dir);
        }

        let home = glib_dir(glib::home_dir);
        let config = glib_dir(glib::user_config_dir);
        let data = glib_dir(glib::user_data_dir);
        let cache = glib_dir(glib::user_cache_dir);
        if renderer {
            let readable = [
                (&config, &crate::RENDERER_CONFIG_SUBDIRS[..]),
                (&data, &crate::RENDERER_DATA_SUBDIRS[..]),
                (&cache, &crate::RENDERER_CACHE_SUBDIRS[..]),
            ];
            for (base, subdirs) in readable {
                let Some(base) = base else {
                    continue;
                };
                for sub in subdirs {
                    rules.allow(fs_read, &build_filename(&[base, sub.as_bytes()]));
                }
            }
        } else {
            for dir in [&config, &data, &cache].into_iter().flatten() {
                rules.allow(fs_read, dir);
            }
        }
        if let Some(runtime) = glib_dir(glib::user_runtime_dir) {
            if renderer {
                rules.allow_own(fs_rw, &own_dir(&runtime, &[b"southstar"]));
            } else {
                rules.allow(fs_rw, &runtime);
            }
        }
        if let Some(config) = &config {
            if renderer {
                rules.allow_own(fs_read, &own_dir(config, &[b"southstar"]));
                rules.allow_own(fs_rw, &own_dir(config, &[b"southstar", b"cookies"]));
            } else {
                rules.allow_own(fs_rw, &own_dir(config, &[b"southstar"]));
            }
        }
        for base in [&data, &cache].into_iter().flatten() {
            rules.allow_own(fs_rw, &own_dir(base, &[b"southstar"]));
        }
        if !renderer && let Some(state) = glib_dir(glib::user_state_dir) {
            rules.allow_own(fs_rw, &own_dir(&state, &[b"southstar"]));
        }

        let downloads = match download_dir().filter(|dir| !dir.is_empty()) {
            Some(dir) => Some(dir),
            None => home
                .as_deref()
                .map(|home| build_filename(&[home, b"Downloads"])),
        };
        if let (false, Some(downloads), Some(home)) = (renderer, &downloads, &home)
            && downloads.starts_with(home)
            && downloads
                .get(home.len()..)
                .is_some_and(|rest| rest.first() == Some(&b'/') && rest.iter().any(|&c| c != b'/'))
        {
            super::mkdir_with_parents(downloads);
            if file_test(downloads, glib::FILE_TEST_IS_DIR) {
                rules.allow(fs_rw, downloads);
            }
        }

        let home_base = home.clone().unwrap_or_default();
        for sub in crate::HOME_READ_SUBDIRS {
            rules.allow(fs_read, &build_filename(&[&home_base, sub.as_bytes()]));
        }

        if let Some(self_exe) = self_exe {
            let exe_dir = dirname(self_exe);
            rules.allow(fs_read | fs_exec, &exe_dir);
            for rel in crate::DEV_DATA_DIRS {
                let path = build_filename(&[&exe_dir, rel.as_bytes()]);
                if file_test(&path, glib::FILE_TEST_IS_DIR) {
                    rules.allow(fs_read, &path);
                }
            }
            for rel in crate::PREFIX_LIB_DIRS {
                let path = build_filename(&[&exe_dir, rel.as_bytes()]);
                if file_test(&path, glib::FILE_TEST_IS_DIR) {
                    rules.allow(fs_read | fs_exec, &path);
                }
            }
            for rel in crate::DEV_ROOT_MARKERS {
                let marker = build_filename(&[&exe_dir, rel.as_bytes()]);
                if file_test(&marker, glib::FILE_TEST_IS_REGULAR) {
                    rules.allow(fs_read, &dirname(&marker));
                    break;
                }
            }
        }

        for dir in remembered(&WRITABLE_DIRS) {
            rules.allow(fs_rw, dir.as_bytes());
        }
        for dir in remembered(&EXEC_DIRS) {
            rules.allow(fs_read | fs_exec, dir.as_bytes());
        }

        let ruleset = c_long::from(rules.0.as_raw_fd());
        // SAFETY: landlock_restrict_self takes the open ruleset descriptor and integer flags and touches no memory.
        if unsafe { syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset, 0 as c_long) } != 0 {
            info(&format!(
                "landlock: restrict_self failed: {}",
                strerror(errno())
            ));
            require_or_die("Landlock enforcement (restrict_self) failed");
        }
    }

    unsafe extern "C" {
        fn setxattr(
            path: *const c_char,
            name: *const c_char,
            value: *const c_void,
            size: usize,
            flags: c_int,
        ) -> c_int;
    }

    pub(super) fn mark_download_origin(path: &std::ffi::CStr, url: Option<&[u8]>) {
        if let Some(url) = url.filter(|url| !url.is_empty()) {
            // SAFETY: path and the name are NUL-terminated strings and url is url.len() readable bytes, all live for the call, which copies them.
            unsafe {
                setxattr(
                    path.as_ptr(),
                    c"user.xdg.origin.url".as_ptr(),
                    url.as_ptr().cast(),
                    url.len(),
                    0,
                )
            };
        }
    }
}

#[cfg(all(target_os = "linux", feature = "seccomp"))]
mod seccomp {
    use super::linux::{errno, refuse_to_run, require_or_die, set_no_new_privs};
    use super::{info, is_renderer, strerror, warning};
    use core::ffi::{c_char, c_int, c_uint, c_void};
    use core::ptr::{self, NonNull};
    use std::ffi::CString;

    const SCMP_ACT_ALLOW: u32 = 0x7fff_0000;
    const SCMP_ACT_ERRNO_EPERM: u32 = 0x0005_0000 | 1;
    const SCMP_ACT_ERRNO_ENOSYS: u32 = 0x0005_0000 | 38;
    const SCMP_FLTATR_CTL_TSYNC: c_int = 4;
    const SCMP_CMP_MASKED_EQ: c_int = 7;
    const SCMP_CMP_NE: c_int = 1;
    const SCMP_CMP_EQ: c_int = 4;
    const NR_SCMP_ERROR: c_int = -1;
    const TIOCSTI: u64 = 0x5412;
    const TIOCLINUX: u64 = 0x541C;
    const PROT_WRITE_EXEC: u64 = 0x2 | 0x4;
    const AF_UNIX: u64 = 1;
    const WHOLE_ARG: u64 = 0xFFFF_FFFF;

    struct Deny {
        syscall: &'static str,
        arg: c_uint,
        mask: u64,
        value: u64,
    }

    const TTY_INJECTION: [Deny; 2] = [
        Deny {
            syscall: "ioctl",
            arg: 1,
            mask: WHOLE_ARG,
            value: TIOCSTI,
        },
        Deny {
            syscall: "ioctl",
            arg: 1,
            mask: WHOLE_ARG,
            value: TIOCLINUX,
        },
    ];

    const RENDERER_ONLY: [Deny; 5] = [
        Deny {
            syscall: "mmap",
            arg: 2,
            mask: PROT_WRITE_EXEC,
            value: PROT_WRITE_EXEC,
        },
        Deny {
            syscall: "mmap2",
            arg: 2,
            mask: PROT_WRITE_EXEC,
            value: PROT_WRITE_EXEC,
        },
        Deny {
            syscall: "mprotect",
            arg: 2,
            mask: PROT_WRITE_EXEC,
            value: PROT_WRITE_EXEC,
        },
        Deny {
            syscall: "pkey_mprotect",
            arg: 2,
            mask: PROT_WRITE_EXEC,
            value: PROT_WRITE_EXEC,
        },
        Deny {
            syscall: "socket",
            arg: 0,
            mask: WHOLE_ARG,
            value: AF_UNIX,
        },
    ];

    #[repr(C)]
    struct ArgCmp {
        arg: c_uint,
        op: c_int,
        datum_a: u64,
        datum_b: u64,
    }

    unsafe extern "C" {
        fn seccomp_init(def_action: u32) -> *mut c_void;
        fn seccomp_attr_set(ctx: *mut c_void, attr: c_int, value: u32) -> c_int;
        fn seccomp_rule_add_array(
            ctx: *mut c_void,
            action: u32,
            syscall: c_int,
            arg_cnt: c_uint,
            arg_array: *const ArgCmp,
        ) -> c_int;
        fn seccomp_syscall_resolve_name(name: *const c_char) -> c_int;
        fn seccomp_load(ctx: *mut c_void) -> c_int;
        fn seccomp_release(ctx: *mut c_void);
    }

    struct Filter(NonNull<c_void>);

    impl Filter {
        fn new(default_action: u32) -> Option<Filter> {
            // SAFETY: seccomp_init takes an action constant and returns a new filter context or null.
            NonNull::new(unsafe { seccomp_init(default_action) }).map(Filter)
        }

        fn synchronize_threads(&self) {
            // SAFETY: self.0 is a live filter context and the attribute value is a plain integer.
            unsafe { seccomp_attr_set(self.0.as_ptr(), SCMP_FLTATR_CTL_TSYNC, 1) };
        }

        fn add(&self, action: u32, syscall: c_int, compare: &[ArgCmp]) -> c_int {
            let count = compare.len() as c_uint;
            let compare = if compare.is_empty() {
                ptr::null()
            } else {
                compare.as_ptr()
            };
            // SAFETY: self.0 is a live filter context and compare is null with count 0 or points at count live ArgCmp values, copied during the call.
            unsafe { seccomp_rule_add_array(self.0.as_ptr(), action, syscall, count, compare) }
        }

        fn load(&self) -> c_int {
            // SAFETY: self.0 is a live filter context.
            unsafe { seccomp_load(self.0.as_ptr()) }
        }
    }

    impl Drop for Filter {
        fn drop(&mut self) {
            // SAFETY: self.0 is the context seccomp_init returned, released exactly once; a loaded filter stays in force.
            unsafe { seccomp_release(self.0.as_ptr()) };
        }
    }

    fn resolve(name: &str) -> c_int {
        let name = CString::new(name).unwrap_or_default();
        // SAFETY: name is a NUL-terminated string that outlives the call.
        unsafe { seccomp_syscall_resolve_name(name.as_ptr()) }
    }

    const NAMESPACE_FLAGS: [u64; 7] = [
        0x0002_0000,
        0x0200_0000,
        0x0400_0000,
        0x0800_0000,
        0x1000_0000,
        0x2000_0000,
        0x4000_0000,
    ];

    const RENDERER_REFUSED: [&str; 11] = [
        "tkill",
        "pidfd_open",
        "pidfd_send_signal",
        "shmget",
        "shmat",
        "shmctl",
        "shmdt",
        "semget",
        "semop",
        "semctl",
        "semtimedop",
    ];

    const OWN_PROCESS_ONLY: [&str; 4] = ["kill", "tgkill", "rt_sigqueueinfo", "rt_tgsigqueueinfo"];

    fn differs(arg: c_uint, value: u64) -> ArgCmp {
        ArgCmp {
            arg,
            op: SCMP_CMP_NE,
            datum_a: value,
            datum_b: 0,
        }
    }

    fn equals(arg: c_uint, value: u64) -> ArgCmp {
        ArgCmp {
            arg,
            op: SCMP_CMP_EQ,
            datum_a: value,
            datum_b: 0,
        }
    }

    fn allow(filter: &Filter, name: &str, nr: c_int) {
        if !(is_renderer() && name == "prlimit64") {
            filter.add(SCMP_ACT_ALLOW, nr, &[]);
            return;
        }
        for own in [0, u64::from(std::process::id())] {
            filter.add(SCMP_ACT_ALLOW, nr, &[equals(0, own)]);
        }
    }

    fn confine_renderer(filter: &Filter) -> c_int {
        let pid = u64::from(std::process::id());
        let mut rules: Vec<(&str, u32, Vec<ArgCmp>)> = Vec::new();
        rules.push(("clone3", SCMP_ACT_ERRNO_ENOSYS, Vec::new()));
        for flag in NAMESPACE_FLAGS {
            let has_flag = ArgCmp {
                arg: 0,
                op: SCMP_CMP_MASKED_EQ,
                datum_a: flag,
                datum_b: flag,
            };
            rules.push(("clone", SCMP_ACT_ERRNO_EPERM, vec![has_flag]));
        }
        for name in RENDERER_REFUSED {
            rules.push((name, SCMP_ACT_ERRNO_EPERM, Vec::new()));
        }
        for name in OWN_PROCESS_ONLY {
            rules.push((name, SCMP_ACT_ERRNO_EPERM, vec![differs(0, pid)]));
        }
        rules.push(("sched_setattr", SCMP_ACT_ERRNO_EPERM, vec![differs(0, 0)]));
        rules.push(("setpriority", SCMP_ACT_ERRNO_EPERM, vec![differs(1, 0)]));
        for (name, action, compare) in rules {
            let nr = resolve(name);
            if nr == NR_SCMP_ERROR {
                continue;
            }
            let rc = filter.add(action, nr, &compare);
            if rc != 0 {
                return rc;
            }
        }
        0
    }

    fn deny_matching<'a>(rules: impl IntoIterator<Item = &'a Deny>) -> c_int {
        const ENOMEM: c_int = 12;
        let Some(filter) = Filter::new(SCMP_ACT_ALLOW) else {
            return -ENOMEM;
        };
        filter.synchronize_threads();
        let mut rc = if is_renderer() {
            confine_renderer(&filter)
        } else {
            0
        };
        for rule in rules {
            if rc != 0 {
                break;
            }
            let nr = resolve(rule.syscall);
            if nr == NR_SCMP_ERROR {
                continue;
            }
            let compare = ArgCmp {
                arg: rule.arg,
                op: SCMP_CMP_MASKED_EQ,
                datum_a: rule.mask,
                datum_b: rule.value,
            };
            rc = filter.add(SCMP_ACT_ERRNO_EPERM, nr, &[compare]);
        }
        if rc != 0 {
            refuse_to_run(&format!(
                "libseccomp rejected a seccomp argument filter rule ({})",
                strerror(-rc)
            ));
        }
        filter.load()
    }

    pub(super) fn init() {
        if !set_no_new_privs() {
            info(&format!(
                "seccomp: PR_SET_NO_NEW_PRIVS failed: {}",
                strerror(errno())
            ));
            require_or_die("seccomp prerequisite (no_new_privs) failed");
            return;
        }
        let renderer_rules: &[Deny] = if is_renderer() { &RENDERER_ONLY } else { &[] };
        let deny_rc = deny_matching(TTY_INJECTION.iter().chain(renderer_rules));
        if deny_rc != 0 {
            warning(&format!(
                "seccomp: argument filter failed to load: {}",
                strerror(-deny_rc)
            ));
            require_or_die("seccomp argument filter failed to load");
        }
        let Some(filter) = Filter::new(SCMP_ACT_ERRNO_EPERM) else {
            info("seccomp: seccomp_init failed");
            require_or_die("seccomp syscall filter could not be created");
            return;
        };
        filter.synchronize_threads();
        for name in crate::SECCOMP_ALLOWED {
            if cfg!(target_arch = "x86") && is_renderer() && *name == "mmap" {
                continue;
            }
            let nr = resolve(name);
            if nr == NR_SCMP_ERROR {
                continue;
            }
            allow(&filter, name, nr);
        }
        let rc = filter.load();
        if rc != 0 {
            warning(&format!(
                "seccomp: load failed, process is NOT syscall-sandboxed: {}",
                strerror(-rc)
            ));
            require_or_die("seccomp syscall filter failed to load");
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{
        WRITABLE_DIRS, download_dir, env_flag, glib_dir, info, is_renderer, own_dir, remembered,
        warning,
    };
    use core::ffi::{CStr, c_char, c_int, c_void};
    use core::ptr;
    use southstar_glib as glib;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    unsafe extern "C" {
        fn sandbox_init(profile: *const c_char, flags: u64, errorbuf: *mut *mut c_char) -> c_int;
        fn sandbox_free_error(errorbuf: *mut c_char);
        fn setxattr(
            path: *const c_char,
            name: *const c_char,
            value: *const c_void,
            size: usize,
            position: u32,
            options: c_int,
        ) -> c_int;
    }

    fn subpath(profile: &mut Vec<u8>, dir: Option<&[u8]>) {
        let Some(dir) = dir.filter(|dir| !dir.is_empty()) else {
            return;
        };
        let resolved = std::fs::canonicalize(std::ffi::OsStr::from_bytes(dir)).ok();
        let used = resolved
            .as_ref()
            .map_or(dir, |path| path.as_os_str().as_bytes());
        crate::seatbelt_subpath(profile, used);
    }

    fn resolved(dir: &[u8]) -> Option<Vec<u8>> {
        let path = std::fs::canonicalize(std::ffi::OsStr::from_bytes(dir)).ok()?;
        Some(path.into_os_string().into_vec())
    }

    fn allow_runtime_dir(profile: &mut Vec<u8>) {
        let Some(runtime) = glib_dir(glib::user_runtime_dir).filter(|dir| dir.starts_with(b"/"))
        else {
            return;
        };
        let real = resolved(&runtime);
        let shared = [glib::user_cache_dir as fn() -> Vec<u8>, glib::home_dir]
            .into_iter()
            .filter_map(glib_dir)
            .any(|dir| dir == runtime || (real.is_some() && resolved(&dir) == real));
        if is_renderer() || shared {
            subpath(profile, Some(&own_dir(&runtime, &[b"southstar"])));
        } else {
            subpath(profile, Some(&runtime));
        }
    }

    fn allow_downloads(profile: &mut Vec<u8>) {
        let Some(downloads) = download_dir().filter(|dir| !dir.is_empty()) else {
            return;
        };
        let home = glib_dir(glib::home_dir).and_then(|home| resolved(&home));
        let inside = match (&home, resolved(&downloads)) {
            (Some(home), Some(real)) => crate::below_home(home, &real),
            (home, _) => home.is_some(),
        };
        if inside {
            subpath(profile, Some(&downloads));
        } else {
            info("sandbox: not granting a downloads directory outside the home directory");
        }
    }

    fn apply(profile: &[u8]) -> Result<(), String> {
        let mut text = profile.to_vec();
        text.push(0);
        let mut err = ptr::null_mut();
        // SAFETY: text is NUL-terminated and outlives the call, and err is a writable local for the error string.
        if unsafe { sandbox_init(text.as_ptr().cast(), 0, &mut err) } == 0 {
            return Ok(());
        }
        if err.is_null() {
            return Err("unknown error".to_owned());
        }
        // SAFETY: a non-null err is the NUL-terminated message sandbox_init allocated, freed only below.
        let reason = unsafe { CStr::from_ptr(err) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: err is the message sandbox_init allocated, freed exactly once after reason copied it.
        unsafe { sandbox_free_error(err) };
        Err(reason)
    }

    pub(super) fn sandbox_init_profile() {
        if env_flag(c"NS_NO_SANDBOX") {
            return;
        }
        let mut profile = crate::SEATBELT_HEAD.to_vec();
        allow_runtime_dir(&mut profile);
        for get in [
            glib::user_config_dir as fn() -> Vec<u8>,
            glib::user_data_dir,
            glib::user_cache_dir,
        ] {
            let base = glib_dir(get).unwrap_or_default();
            subpath(&mut profile, Some(&own_dir(&base, &[b"southstar"])));
        }
        if !is_renderer() {
            let state = glib_dir(glib::user_state_dir).unwrap_or_default();
            subpath(&mut profile, Some(&own_dir(&state, &[b"southstar"])));
            allow_downloads(&mut profile);
        }
        for dir in remembered(&WRITABLE_DIRS) {
            subpath(&mut profile, Some(dir.as_bytes()));
        }
        profile.extend_from_slice(b")\n");
        if is_renderer() {
            let confined = [&profile[..], crate::SEATBELT_RENDERER_TAIL].concat();
            match apply(&confined) {
                Ok(()) => {
                    info("sandbox: macOS Seatbelt write and process confinement active");
                    return;
                }
                Err(reason) => warning(&format!(
                    "sandbox: macOS Seatbelt refused the process rules: {reason}"
                )),
            }
        }
        match apply(&profile) {
            Ok(()) => info("sandbox: macOS Seatbelt filesystem write-confinement active"),
            Err(reason) => warning(&format!(
                "sandbox: macOS Seatbelt init failed, process is NOT filesystem-confined: {reason}"
            )),
        }
    }

    pub(super) fn mark_download_origin(path: &CStr) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let value = format!("0001;{:08x};Southstar;", now as u32);
        // SAFETY: path and the name are NUL-terminated strings and value is value.len() readable bytes, all live for the call, which copies them.
        unsafe {
            setxattr(
                path.as_ptr(),
                c"com.apple.quarantine".as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
                0,
            )
        };
    }
}

#[cfg(windows)]
mod windows {
    use core::ffi::{c_char, c_int, c_void};
    use core::ptr;

    type Handle = *mut c_void;

    struct Owned(Handle);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: Owned only wraps a valid handle this module opened or was given by CreateProcessWithTokenW, closed exactly once here.
            unsafe { CloseHandle(self.0) };
        }
    }

    #[repr(C)]
    struct SidAuthority {
        value: [u8; 6],
    }

    #[repr(C)]
    struct SidAndAttributes {
        sid: *mut c_void,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenUser {
        user: SidAndAttributes,
        sid: [u8; 68],
    }

    struct Sid(*mut c_void);

    impl Sid {
        fn new(authority: u8, sub_authorities: &[u32]) -> Option<Sid> {
            let authority = SidAuthority {
                value: [0, 0, 0, 0, 0, authority],
            };
            let sub = |index: usize| sub_authorities.get(index).copied().unwrap_or(0);
            let mut sid = ptr::null_mut();
            // SAFETY: authority is a live SID_IDENTIFIER_AUTHORITY, the count is at most the two sub-authorities passed, and sid is a writable local for the new SID.
            let allocated = unsafe {
                AllocateAndInitializeSid(
                    &authority,
                    sub_authorities.len().min(2) as u8,
                    sub(0),
                    sub(1),
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    &mut sid,
                )
            } != 0;
            allocated.then_some(Sid(sid))
        }
    }

    impl Drop for Sid {
        fn drop(&mut self) {
            // SAFETY: Sid only wraps a SID from AllocateAndInitializeSid, freed exactly once here.
            unsafe { FreeSid(self.0) };
        }
    }

    enum Spawn {
        WithToken,
        AsUser,
    }

    #[repr(C)]
    struct StartupInfo {
        cb: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        dims: [u32; 8],
        show_window: u16,
        cb_reserved2: u16,
        reserved2: *mut u8,
        std_input: Handle,
        std_output: Handle,
        std_error: Handle,
    }

    #[repr(C)]
    struct ProcessInformation {
        process: Handle,
        thread: Handle,
        process_id: u32,
        thread_id: u32,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn AllocateAndInitializeSid(
            authority: *const SidAuthority,
            count: u8,
            s0: u32,
            s1: u32,
            s2: u32,
            s3: u32,
            s4: u32,
            s5: u32,
            s6: u32,
            s7: u32,
            sid: *mut *mut c_void,
        ) -> c_int;
        fn CheckTokenMembership(token: Handle, sid: *mut c_void, is_member: *mut c_int) -> c_int;
        fn FreeSid(sid: *mut c_void) -> *mut c_void;
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> c_int;
        fn DuplicateTokenEx(
            token: Handle,
            access: u32,
            attributes: *mut c_void,
            level: c_int,
            kind: c_int,
            new_token: *mut Handle,
        ) -> c_int;
        fn GetTokenInformation(
            token: Handle,
            class: c_int,
            info: *mut c_void,
            length: u32,
            returned: *mut u32,
        ) -> c_int;
        fn SetTokenInformation(
            token: Handle,
            class: c_int,
            info: *const c_void,
            length: u32,
        ) -> c_int;
        fn CreateRestrictedToken(
            token: Handle,
            flags: u32,
            disable_count: u32,
            disable: *const SidAndAttributes,
            delete_count: u32,
            delete: *const c_void,
            restrict_count: u32,
            restrict: *const SidAndAttributes,
            new_token: *mut Handle,
        ) -> c_int;
        fn GetLengthSid(sid: *mut c_void) -> u32;
        fn InitializeAcl(acl: *mut c_void, length: u32, revision: u32) -> c_int;
        fn AddAccessAllowedAce(
            acl: *mut c_void,
            revision: u32,
            access: u32,
            sid: *mut c_void,
        ) -> c_int;
        fn CreateProcessAsUserW(
            token: Handle,
            application: *const u16,
            command_line: *mut u16,
            process_attributes: *mut c_void,
            thread_attributes: *mut c_void,
            inherit_handles: c_int,
            creation_flags: u32,
            environment: *mut c_void,
            current_directory: *const u16,
            startup: *const StartupInfo,
            information: *mut ProcessInformation,
        ) -> c_int;
        fn CreateProcessWithTokenW(
            token: Handle,
            logon_flags: u32,
            application: *const u16,
            command_line: *mut u16,
            creation_flags: u32,
            environment: *mut c_void,
            current_directory: *const u16,
            startup: *const StartupInfo,
            information: *mut ProcessInformation,
        ) -> c_int;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetShellWindow() -> Handle;
        fn GetWindowThreadProcessId(window: Handle, process_id: *mut u32) -> u32;
        fn MessageBoxA(
            window: Handle,
            text: *const c_char,
            caption: *const c_char,
            kind: u32,
        ) -> c_int;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: c_int, process_id: u32) -> Handle;
        safe fn GetCurrentProcess() -> Handle;
        fn CloseHandle(handle: Handle) -> c_int;
        fn GetCommandLineW() -> *mut u16;
        fn lstrlenW(text: *const u16) -> c_int;
        fn SetEnvironmentVariableW(name: *const u16, value: *const u16) -> c_int;
        fn SetProcessMitigationPolicy(policy: c_int, buffer: *mut c_void, length: usize) -> c_int;
    }

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algorithm: Handle, buffer: *mut u8, length: u32, flags: u32) -> i32;
    }

    const SECURITY_NT_AUTHORITY: u8 = 5;
    const BUILTIN_ADMINISTRATORS: [u32; 2] = [32, 544];
    const LOCAL_SYSTEM: u32 = 18;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub(super) fn csprng_fill(buf: &mut [u8]) -> bool {
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
        // SAFETY: buf is an exclusively borrowed buffer of buf.len() writable bytes and a null algorithm is allowed with the system-preferred flag.
        unsafe {
            BCryptGenRandom(
                ptr::null_mut(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            ) == 0
        }
    }

    pub(super) fn is_elevated() -> bool {
        let Some(admins) = Sid::new(SECURITY_NT_AUTHORITY, &BUILTIN_ADMINISTRATORS) else {
            return false;
        };
        let mut member = 0;
        // SAFETY: admins is a live SID, a null token means the calling thread's, and member is a writable local.
        let checked = unsafe { CheckTokenMembership(ptr::null_mut(), admins.0, &mut member) };
        checked != 0 && member != 0
    }

    fn set_environment(name: &str, value: &str) {
        let name = wide(name);
        let value = wide(value);
        // SAFETY: name and value are NUL-terminated UTF-16 strings that outlive the call.
        unsafe { SetEnvironmentVariableW(name.as_ptr(), value.as_ptr()) };
    }

    fn launch(token: Handle, spawn: Spawn) -> bool {
        use std::os::windows::ffi::OsStrExt;
        let exe: Option<Vec<u16>> = std::env::current_exe()
            .ok()
            .map(|exe| exe.as_os_str().encode_wide().chain([0]).collect());
        let app = exe.as_ref().map_or(ptr::null(), |exe| exe.as_ptr());
        // SAFETY: GetCommandLineW has no preconditions and returns the process's NUL-terminated command line.
        let source = unsafe { GetCommandLineW() };
        // SAFETY: source is the NUL-terminated command line, which lives as long as the process.
        let length = unsafe { lstrlenW(source) } as usize + 1;
        // SAFETY: source holds length units including its NUL, all initialized, and is not modified while copied.
        let mut command = unsafe { core::slice::from_raw_parts(source, length) }.to_vec();
        set_environment("NS_DEELEVATED", "1");
        let startup = StartupInfo {
            cb: core::mem::size_of::<StartupInfo>() as u32,
            reserved: ptr::null_mut(),
            desktop: ptr::null_mut(),
            title: ptr::null_mut(),
            dims: [0; 8],
            show_window: 0,
            cb_reserved2: 0,
            reserved2: ptr::null_mut(),
            std_input: ptr::null_mut(),
            std_output: ptr::null_mut(),
            std_error: ptr::null_mut(),
        };
        let mut info = ProcessInformation {
            process: ptr::null_mut(),
            thread: ptr::null_mut(),
            process_id: 0,
            thread_id: 0,
        };
        let launched = match spawn {
            // SAFETY: token is a live primary token, app is null or a NUL-terminated path, command a writable NUL-terminated copy of the command line, and startup and info are initialized locals the call does not keep.
            Spawn::WithToken => unsafe {
                CreateProcessWithTokenW(
                    token,
                    0,
                    app,
                    command.as_mut_ptr(),
                    0,
                    ptr::null_mut(),
                    ptr::null(),
                    &startup,
                    &mut info,
                )
            },
            // SAFETY: token is a live primary token restricted from this process's own, app is null or a NUL-terminated path, command a writable NUL-terminated copy of the command line, the attribute, environment and directory pointers may be null, and startup and info are initialized locals the call does not keep.
            Spawn::AsUser => unsafe {
                CreateProcessAsUserW(
                    token,
                    app,
                    command.as_mut_ptr(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    0,
                    ptr::null_mut(),
                    ptr::null(),
                    &startup,
                    &mut info,
                )
            },
        } != 0;
        if launched {
            drop(Owned(info.process));
            drop(Owned(info.thread));
        }
        launched
    }

    fn shell_user_token() -> Option<Owned> {
        const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
        const TOKEN_ASSIGN_PRIMARY: u32 = 0x0001;
        const TOKEN_DUPLICATE: u32 = 0x0002;
        const TOKEN_QUERY: u32 = 0x0008;
        const TOKEN_ADJUST_DEFAULT: u32 = 0x0080;
        const TOKEN_ADJUST_SESSIONID: u32 = 0x0100;
        const SECURITY_IMPERSONATION: c_int = 2;
        const TOKEN_PRIMARY: c_int = 1;
        const TOKEN_ELEVATION: c_int = 20;

        // SAFETY: GetShellWindow has no preconditions and touches no caller memory.
        let shell = unsafe { GetShellWindow() };
        if shell.is_null() {
            return None;
        }
        let mut shell_pid = 0;
        // SAFETY: shell is a window handle, which may go stale without harm, and shell_pid a writable local.
        unsafe { GetWindowThreadProcessId(shell, &mut shell_pid) };
        if shell_pid == 0 {
            return None;
        }
        // SAFETY: OpenProcess takes plain access flags and a process id and touches no caller memory.
        let shell_process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, 0, shell_pid) };
        if shell_process.is_null() {
            return None;
        }
        let shell_process = Owned(shell_process);
        let mut shell_token = ptr::null_mut();
        // SAFETY: shell_process is a live process handle opened with query access and shell_token a writable local.
        if unsafe { OpenProcessToken(shell_process.0, TOKEN_DUPLICATE, &mut shell_token) } == 0 {
            return None;
        }
        let shell_token = Owned(shell_token);
        let mut user_token = ptr::null_mut();
        let access = TOKEN_QUERY
            | TOKEN_ASSIGN_PRIMARY
            | TOKEN_DUPLICATE
            | TOKEN_ADJUST_DEFAULT
            | TOKEN_ADJUST_SESSIONID;
        // SAFETY: shell_token is a live token opened for duplication, a null attributes pointer is allowed, and user_token is a writable local.
        if unsafe {
            DuplicateTokenEx(
                shell_token.0,
                access,
                ptr::null_mut(),
                SECURITY_IMPERSONATION,
                TOKEN_PRIMARY,
                &mut user_token,
            )
        } == 0
        {
            return None;
        }
        let user_token = Owned(user_token);
        let mut elevation = 0u32;
        let mut got = 0;
        // SAFETY: user_token is a live token with query access, and elevation is a writable 4-byte TOKEN_ELEVATION as the length says.
        let shell_elevated = unsafe {
            GetTokenInformation(
                user_token.0,
                TOKEN_ELEVATION,
                (&raw mut elevation).cast(),
                4,
                &mut got,
            )
        } != 0
            && elevation != 0;
        (!shell_elevated).then_some(user_token)
    }

    fn set_token(token: &Owned, class: c_int, info: *const c_void, length: usize) -> bool {
        // SAFETY: token is a live token open for adjusting its defaults, and info points at length readable bytes laid out as class requires, which every caller passes from a live local.
        unsafe { SetTokenInformation(token.0, class, info, length as u32) != 0 }
    }

    fn own_objects_as_user(token: &Owned) -> bool {
        const TOKEN_USER: c_int = 1;
        const TOKEN_OWNER: c_int = 4;
        const TOKEN_DEFAULT_DACL: c_int = 6;
        const ACL_REVISION: u32 = 2;
        const GENERIC_ALL: u32 = 0x1000_0000;
        let mut user = TokenUser {
            user: SidAndAttributes {
                sid: ptr::null_mut(),
                attributes: 0,
            },
            sid: [0; 68],
        };
        let mut got = 0;
        // SAFETY: token is a live token with query access, and user is a writable buffer of the length passed, large enough for a TOKEN_USER and the longest SID.
        if unsafe {
            GetTokenInformation(
                token.0,
                TOKEN_USER,
                (&raw mut user).cast(),
                core::mem::size_of::<TokenUser>() as u32,
                &mut got,
            )
        } == 0
        {
            return false;
        }
        let Some(system) = Sid::new(SECURITY_NT_AUTHORITY, &[LOCAL_SYSTEM]) else {
            return false;
        };
        let mut acl_storage = [0u32; 64];
        let acl_bytes = core::mem::size_of_val(&acl_storage) as u32;
        let acl = acl_storage.as_mut_ptr().cast::<c_void>();
        // SAFETY: acl points at acl_bytes writable, DWORD-aligned bytes that outlive every use of the ACL below.
        if unsafe { InitializeAcl(acl, acl_bytes, ACL_REVISION) } == 0 {
            return false;
        }
        for sid in [user.user.sid, system.0] {
            // SAFETY: acl is the ACL initialized above with room for both entries, and sid is a live SID: the user's inside the TokenUser buffer or the allocated LocalSystem one.
            if unsafe { AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_ALL, sid) } == 0 {
                return false;
            }
        }
        let owner = user.user.sid;
        set_token(
            token,
            TOKEN_OWNER,
            (&raw const owner).cast(),
            core::mem::size_of_val(&owner),
        ) && set_token(
            token,
            TOKEN_DEFAULT_DACL,
            (&raw const acl).cast(),
            core::mem::size_of_val(&acl),
        )
    }

    fn lower_to_medium_integrity(token: &Owned) -> bool {
        const TOKEN_INTEGRITY_LEVEL: c_int = 25;
        const SECURITY_MANDATORY_LABEL_AUTHORITY: u8 = 16;
        const SECURITY_MANDATORY_MEDIUM_RID: u32 = 0x2000;
        const SE_GROUP_INTEGRITY: u32 = 0x20;
        let Some(medium) = Sid::new(
            SECURITY_MANDATORY_LABEL_AUTHORITY,
            &[SECURITY_MANDATORY_MEDIUM_RID],
        ) else {
            return false;
        };
        let label = SidAndAttributes {
            sid: medium.0,
            attributes: SE_GROUP_INTEGRITY,
        };
        // SAFETY: medium is a live SID allocated above.
        let sid_bytes = unsafe { GetLengthSid(medium.0) } as usize;
        set_token(
            token,
            TOKEN_INTEGRITY_LEVEL,
            (&raw const label).cast(),
            core::mem::size_of::<SidAndAttributes>() + sid_bytes,
        )
    }

    fn restricted_own_token() -> Option<Owned> {
        const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
        const DISABLE_MAX_PRIVILEGE: u32 = 0x1;
        let mut own_token = ptr::null_mut();
        // SAFETY: GetCurrentProcess is the always-valid pseudo handle of this process and own_token a writable local.
        if unsafe { OpenProcessToken(GetCurrentProcess(), MAXIMUM_ALLOWED, &mut own_token) } == 0 {
            return None;
        }
        let own_token = Owned(own_token);
        let admins = Sid::new(SECURITY_NT_AUTHORITY, &BUILTIN_ADMINISTRATORS)?;
        let deny_only = SidAndAttributes {
            sid: admins.0,
            attributes: 0,
        };
        let mut restricted = ptr::null_mut();
        // SAFETY: own_token is a live token open for duplication, deny_only is the one live entry the count names, the privilege and restricting-SID lists are empty, and restricted is a writable local.
        if unsafe {
            CreateRestrictedToken(
                own_token.0,
                DISABLE_MAX_PRIVILEGE,
                1,
                &deny_only,
                0,
                ptr::null(),
                0,
                ptr::null(),
                &mut restricted,
            )
        } == 0
        {
            return None;
        }
        let restricted = Owned(restricted);
        (own_objects_as_user(&restricted) && lower_to_medium_integrity(&restricted))
            .then_some(restricted)
    }

    pub(super) fn relaunch_deelevated() -> bool {
        shell_user_token().is_some_and(|token| launch(token.0, Spawn::WithToken))
            || restricted_own_token().is_some_and(|token| launch(token.0, Spawn::AsUser))
    }

    pub(super) fn ask_to_run_elevated(message: &str) -> bool {
        const MB_YESNO: u32 = 0x4;
        const MB_ICONWARNING: u32 = 0x30;
        const MB_DEFBUTTON2: u32 = 0x100;
        const MB_SETFOREGROUND: u32 = 0x10000;
        const MB_TOPMOST: u32 = 0x40000;
        const IDYES: c_int = 6;
        let text = std::ffi::CString::new(message).unwrap_or_default();
        // SAFETY: text and the caption are NUL-terminated strings that outlive the call, and a null owner window is allowed.
        unsafe {
            MessageBoxA(
                ptr::null_mut(),
                text.as_ptr(),
                c"Southstar - running as administrator".as_ptr(),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST,
            ) == IDYES
        }
    }

    pub(super) fn mitigations_init(allow_child_processes: bool) {
        const PROCESS_ASLR_POLICY: c_int = 1;
        const PROCESS_STRICT_HANDLE_CHECK_POLICY: c_int = 3;
        const PROCESS_EXTENSION_POINT_DISABLE_POLICY: c_int = 6;
        const PROCESS_IMAGE_LOAD_POLICY: c_int = 10;
        const PROCESS_CHILD_PROCESS_POLICY: c_int = 13;
        let apply = |policy: c_int, flags: u32| {
            let mut value = flags;
            let buffer = (&raw mut value).cast();
            // SAFETY: each policy here takes a 32-bit flags structure, and buffer points at a live u32 of exactly the length passed.
            unsafe { SetProcessMitigationPolicy(policy, buffer, core::mem::size_of::<u32>()) };
        };
        apply(PROCESS_ASLR_POLICY, 0x02);
        apply(PROCESS_STRICT_HANDLE_CHECK_POLICY, 0x03);
        apply(PROCESS_EXTENSION_POINT_DISABLE_POLICY, 0x01);
        apply(PROCESS_IMAGE_LOAD_POLICY, 0x07);
        if !allow_child_processes {
            apply(PROCESS_CHILD_PROCESS_POLICY, 0x01);
        }
    }

    pub(super) fn mark_download_origin(path: &[u8], url: Option<&[u8]>) {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
        let mut stream = path.to_vec();
        stream.extend_from_slice(b":Zone.Identifier");
        let Ok(stream) = std::str::from_utf8(&stream) else {
            return;
        };
        let Ok(mut file) = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .attributes(FILE_ATTRIBUTE_NORMAL)
            .open(stream)
        else {
            return;
        };
        let _ = file.write_all(&crate::zone_identifier(url));
    }
}

#[cfg(not(windows))]
fn urandom_fill(buf: &mut [u8]) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open("/dev/urandom") else {
        return false;
    };
    let mut got = 0;
    while got < buf.len() {
        match file.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    got == buf.len()
}

#[cfg(target_os = "linux")]
fn os_fill(buf: &mut [u8]) -> bool {
    use core::ffi::c_void;
    unsafe extern "C" {
        fn getrandom(buf: *mut c_void, len: usize, flags: u32) -> isize;
    }
    const EINTR: c_int = 4;
    let mut off = 0;
    while off < buf.len() {
        let rest = &mut buf[off..];
        // SAFETY: rest is an exclusively borrowed buffer of rest.len() writable bytes, and getrandom writes at most that many.
        let n = unsafe { getrandom(rest.as_mut_ptr().cast(), rest.len(), 0) };
        if n < 0 {
            if linux::errno() == EINTR {
                continue;
            }
            break;
        }
        off += n as usize;
    }
    off == buf.len()
}

#[cfg(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "dragonfly"
))]
fn os_fill(buf: &mut [u8]) -> bool {
    use core::ffi::{c_int, c_void};
    unsafe extern "C" {
        fn getentropy(buf: *mut c_void, len: usize) -> c_int;
    }
    for chunk in buf.chunks_mut(256) {
        // SAFETY: chunk is an exclusively borrowed buffer of at most 256 writable bytes, getentropy's limit, and it writes exactly chunk.len().
        if unsafe { getentropy(chunk.as_mut_ptr().cast(), chunk.len()) } != 0 {
            return false;
        }
    }
    true
}

#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "macos",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "dragonfly"
)))]
fn os_fill(_buf: &mut [u8]) -> bool {
    false
}

#[cfg(windows)]
fn fill(buf: &mut [u8]) -> bool {
    windows::csprng_fill(buf)
}

#[cfg(not(windows))]
fn fill(buf: &mut [u8]) -> bool {
    os_fill(buf) || urandom_fill(buf)
}

pub fn csprng_fill(buf: &mut [u8]) -> bool {
    buf.is_empty() || fill(buf)
}

pub fn refuse_root() -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        if !is_root() {
            return true;
        }
        if env_flag(c"NS_ALLOW_ROOT") {
            warning("southstar: running as root because NS_ALLOW_ROOT is set");
            return true;
        }
        use std::io::Write;
        let _ = std::io::stderr().write_all(crate::ROOT_MESSAGE.as_bytes());
        false
    }
    #[cfg(windows)]
    {
        if !windows::is_elevated() {
            return true;
        }
        if env_flag(c"NS_ALLOW_ROOT") {
            warning("southstar: running as Administrator because NS_ALLOW_ROOT is set");
            return true;
        }
        if getenv(c"NS_DEELEVATED").is_none() && windows::relaunch_deelevated() {
            warning(
                "southstar: dropped Administrator rights by relaunching as the current desktop user",
            );
            return false;
        }
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "southstar: {}", crate::ELEVATED_MESSAGE);
        if windows::ask_to_run_elevated(crate::ELEVATED_MESSAGE) {
            warning("southstar: running as Administrator at the user's request");
            return true;
        }
        false
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    true
}

pub fn sandbox_init(self_exe: Option<&CStr>) {
    #[cfg(target_os = "linux")]
    linux::sandbox_init(self_exe.map(CStr::to_bytes));
    #[cfg(target_os = "macos")]
    {
        let _ = self_exe;
        macos::sandbox_init_profile();
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = self_exe;
}

pub fn seccomp_init() {
    #[cfg(target_os = "linux")]
    {
        let disabled = env_flag(c"NS_NO_SANDBOX") || env_flag(c"NS_NO_SECCOMP");
        #[cfg(feature = "seccomp")]
        if !disabled {
            seccomp::init();
        }
        #[cfg(not(feature = "seccomp"))]
        let _ = disabled;
    }
}

pub fn win32_mitigations_init(allow_child_processes: bool) {
    #[cfg(windows)]
    {
        if env_flag(c"NS_NO_WIN32_MITIGATIONS") {
            return;
        }
        windows::mitigations_init(allow_child_processes);
    }
    #[cfg(not(windows))]
    let _ = allow_child_processes;
}

pub fn mark_download_origin(path: &CStr, url: Option<&[u8]>) {
    let path_bytes = path.to_bytes();
    if path_bytes.is_empty() {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (path_bytes, url);
        macos::mark_download_origin(path);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = path_bytes;
        linux::mark_download_origin(path, url);
    }
    #[cfg(windows)]
    windows::mark_download_origin(path_bytes, url);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    let _ = (path_bytes, url);
}

pub fn harden_allocator() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn mallopt(param: c_int, value: c_int) -> c_int;
        }
        const M_PERTURB: c_int = -6;
        // SAFETY: mallopt takes two integers and only changes the allocator's tuning.
        unsafe { mallopt(M_PERTURB, 0xAA) };
    }
}
