//! Southstar — networking: the request queue with its throttle, sharing and preloads, fetching with its redirects, cache and request headers, the transport over southstar-http, URL helpers, cookies, HSTS, storage paths, the network log, form encoding, body and header sinks, error pages, about: pages, data: URLs, file: and FTP listings and view-source: documents.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

mod about;
mod blocking;
mod budget;
mod build_info;
mod coalesce;
mod cookies;
pub mod credentials;
mod data_url;
mod error_page;
mod ffi;
mod file;
mod forms;
mod ftp;
mod hsts;
mod listing;
mod netlog;
mod request;
mod response;
pub mod route;
mod safety;
mod storage;
mod transport;
mod url;
mod view_source;

pub use about::{is_chrome_page, is_privileged_page};
pub use blocking::{BlockingFetch, in_blocking_fetch};
pub use cookies::{
    for_js as cookies_for_js, jar_version as cookie_jar_version,
    store_from_js as cookie_store_from_js,
};
pub use error_page::build as build_error_page;
pub use ffi::fetch::Failure;
pub use ffi::fetch::{FetchDest, accept_header_lines, request_key};
pub use ffi::forms::{multipart_boundary, urlencoded_append_pair};
pub use ffi::host::set_self_exe;
pub use ffi::netlog::set_log_fetches;
pub use ffi::proxy::{http_proxy, https_proxy, no_proxy, proxy_override, set_proxy_override};
pub use ffi::queue::{
    BlobResolver, Cancellable, Chunk, ChunkTap, FetchRequest, Outcome, download_blocking,
    fetch_blocking, idle, preconnect_async, preload_clear, preload_expect, request_blocking,
    request_with, request_with_chunks, set_blob_resolver, shutdown,
};
pub use ffi::storage::hsts_should_upgrade;
pub use ffi::transport::{ca_bundle_path, init};
pub use ffi::url::{
    http_date, https_first_upgrade, is_mobile_mode, navigator_platform, strip_tracking_params,
    ua_hint_platform, user_agent_for_mode,
};
pub use ffi::{decode_data_url, set_allow_file_urls};
pub use forms::set_submission_charset;
pub use netlog::{
    Snapshot as PerfSnapshot, clear as log_clear, dump as log_dump, snapshot as perf_snapshot,
};
pub use request::{CORS_MODE_LINE, document_line};
pub use response::{Response, Timing as ResponseTiming};
pub use safety::{SafetyHooks, set_safety_hooks};
pub use url::{
    has_client_hints, is_nosniff as header_is_nosniff, origin_from, parse_refresh,
    raw_header_values, referer_for, same_origin,
};

pub fn is_builtin_resource(url: &[u8]) -> bool {
    url.starts_with(southstar_pdf_viewer::SCHEME)
}
