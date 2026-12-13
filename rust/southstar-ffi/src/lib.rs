//! Southstar — the engine as the executables and libsouthstar link it; its cargo features switch on the optional parts of the crates below it.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

#![forbid(unsafe_code)]

pub use southstar_browser;
pub use southstar_canvas;
pub use southstar_css;
pub use southstar_font;
pub use southstar_glctx;
pub use southstar_headless;
pub use southstar_image;
pub use southstar_image_decoders;
pub use southstar_js_page;
pub use southstar_js_runtime;
pub use southstar_mic;
pub use southstar_net;
pub use southstar_pdf_viewer;
pub use southstar_renderer_host;
pub use southstar_sandbox;
pub use southstar_spellcheck;
pub use southstar_text;
pub use southstar_video;
