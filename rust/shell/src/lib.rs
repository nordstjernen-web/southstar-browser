//! Southstar — the GTK shell's ported code, linked with every other Rust module into the shell executable.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

mod appmain;
mod bookmarks;
mod chrome;
mod downloads;
mod ffi;
mod icons;
mod instance;
mod pagelayers;
mod procview;
mod remote;
mod taskmgr;
mod titlerow;
mod uiscale;
mod window;

pub use ffi::appmain::run;
pub use southstar_ffi;
