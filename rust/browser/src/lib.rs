//! Southstar — the embedding API of rust/capi/include/libsouthstar.h: opening, laying out, painting, driving and querying a page.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

pub mod api;
mod build;
mod callbacks;
mod edit;
mod ffi;
mod hit;
mod images;
mod input;
mod open;
mod page;
mod query;
mod render;
mod scroll;
mod settle;

pub use ffi::{install_safety_hooks, set_color_scheme};
pub use input::KEY_MOD_TEXT_SEPARATE;
