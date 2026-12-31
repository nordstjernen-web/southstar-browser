//! Southstar — the Performance API's entry points for other crates and the page record's hooks, and the page state they read.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use core::ffi::{CStr, c_long, c_void};
pub(crate) use southstar_js_runtime::api::real_time_us;
use std::ffi::CString;

use southstar_dom::Node;
use southstar_js_engine::{ContextHandle, Scope, Value};
use southstar_js_runtime::api;
use southstar_js_runtime::api::Page;

use crate::entry::{self, Fetch, Response};
use crate::navigation;
use crate::timeline::{self, Observer};

pub(crate) use southstar_js_runtime::api::NavigationTiming;
use southstar_js_runtime::api::ResourceInfo;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Js(Option<Page>);

impl Js {
    fn of(js: Option<Page>) -> Js {
        Js(js)
    }

    pub fn is_null(self) -> bool {
        self.0.is_none()
    }

    fn page(self) -> Option<Page> {
        self.0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RawObject(usize);

#[allow(clippy::unnecessary_cast)]
fn long(value: c_long) -> i64 {
    value as i64
}

fn bytes(text: Option<&CStr>) -> Option<&[u8]> {
    text.map(CStr::to_bytes)
}

pub(crate) fn page_time_origin_us(js: Js) -> i64 {
    api::time_origin_us(js.page())
}

pub(crate) fn page_time_origin_real_ms(js: Js) -> f64 {
    api::time_origin_real_ms(js.page())
}

pub(crate) fn main_realm(js: Js) -> usize {
    api::main_realm(js.page()).as_ptr() as usize
}

pub(crate) fn main_context(js: Js) -> Option<ContextHandle> {
    api::main_context(js.page()).non_null()
}

pub(crate) fn navigation_timing(js: Js) -> Option<NavigationTiming> {
    api::navigation_timing(js.page())
}

pub(crate) fn current_url(js: Js) -> Vec<u8> {
    api::current_url(js.page()).into_bytes()
}

pub(crate) fn log_line(js: Js, line: &[u8]) {
    if let Ok(line) = CString::new(line) {
        api::log_line(js.page(), &line);
    }
}

pub(crate) fn js_of(scope: &Scope<'_>) -> Js {
    Js(Page::current(scope))
}

pub(crate) fn realm_of(scope: &Scope<'_>) -> usize {
    scope.handle().as_ptr() as usize
}

pub(crate) fn raw_object(value: &Value) -> RawObject {
    RawObject(value.object_identity() as usize)
}

pub(crate) fn wrapper_value(scope: &mut Scope<'_>, observer: &Observer) -> Option<Value> {
    let raw = observer.wrapper.get()?;
    Some(scope.object_from_identity(raw.0 as *mut c_void))
}

pub(crate) fn pin_wrapper(js: Js, observer: &Observer) -> Option<Value> {
    main_context(js)?
        .with(|scope| wrapper_value(scope, observer))
        .flatten()
}

pub(crate) fn with_callback_realm<R>(
    scope: &mut Scope<'_>,
    callback: &Value,
    f: impl FnOnce(&mut Scope<'_>) -> R,
) -> Option<R> {
    scope.function_handle(callback).ok()?.with(f)
}

pub(crate) fn call_observer(
    scope: &mut Scope<'_>,
    callback: &Value,
    this: &Value,
    args: &[Value],
) -> Result<Value, Value> {
    let js = js_of(scope);
    api::call_observer(js.page(), scope.handle(), callback, this, args, None, false)
}

pub(crate) fn enqueue_drain(js: Js) {
    let Some(ctx) = main_context(js) else {
        return;
    };
    ctx.with(|scope| {
        let _ = scope.enqueue_job(crate::drain);
    });
}

pub fn page_now_ms(js: Option<Page>) -> f64 {
    crate::now_ms(Js::of(js))
}

pub fn time_origin_us(js: Option<Page>, realm: ContextHandle) -> i64 {
    timeline::time_origin_us(Js::of(js), realm.as_ptr() as usize)
}

pub fn scope_now_ms(scope: &mut Scope<'_>) -> f64 {
    crate::realm_now_ms(js_of(scope), realm_of(scope))
}

pub fn context_now_ms(ctx: ContextHandle) -> f64 {
    ctx.with(|scope| crate::realm_now_ms(js_of(scope), realm_of(scope)))
        .unwrap_or_else(|| crate::realm_now_ms(Js(None), 0))
}

pub fn start_frame_clock(js: Option<Page>, frame: Node<'_>) {
    timeline::start_frame_clock(Js::of(js), frame.as_ptr() as usize);
}

pub fn adopt_frame_clock(js: Option<Page>, frame: Option<Node<'_>>, ctx: ContextHandle) {
    let frame = Node::ptr_or_null(frame) as usize;
    timeline::adopt_frame_clock(Js::of(js), frame, ctx.as_ptr() as usize);
}

pub fn clear_frame_clocks(js: Option<Page>, destroy: bool) {
    timeline::clear_frame_clocks(Js::of(js), destroy);
}

pub fn reset_observers(js: Option<Page>) {
    timeline::reset_observers(Js::of(js));
}

fn init(js: Page) {
    timeline::init(Js::of(Some(js)));
}

fn teardown(js: Page) {
    timeline::teardown(Js::of(Some(js)));
}

pub fn add_resource_timed(
    js: Option<Page>,
    info: Option<&ResourceInfo>,
    url: &CStr,
    initiator: Option<&CStr>,
    (start_us, end_us): (i64, i64),
    resp: Option<&southstar_net::Response>,
) {
    let js = Js::of(js);
    if js.is_null() {
        return;
    }
    let info = match info {
        Some(info) => entry::ResourceInfo {
            timeline: info.timeline as usize,
            document_url: bytes(info.document_url.as_deref()),
            render_blocking: info.render_blocking != 0,
            cors_mode: info.cors_mode != 0,
            next_hop_protocol: bytes(info.next_hop_protocol.as_deref()),
            timing_allow_origin: bytes(info.timing_allow_origin.as_deref()),
            status: long(info.status),
            body_size: info.body_size,
        },
        None => entry::ResourceInfo {
            timeline: 0,
            document_url: None,
            render_blocking: false,
            cors_mode: false,
            next_hop_protocol: None,
            timing_allow_origin: None,
            status: 0,
            body_size: 0,
        },
    };
    let response = resp.map(|r| {
        let timing = r.timing();
        Response {
            status: long(r.status()),
            cors_allow_origin: r.cors_allow_origin().map(CStr::to_bytes),
            raw_headers: r.raw_headers().map(CStr::to_bytes),
            body_len: r.body().map(|body| body.len() as i64),
            next_hop_protocol: r.next_hop_protocol().map(CStr::to_bytes),
            request_start_us: timing.request_start_us,
            domain_lookup_ms: timing.domain_lookup_ms,
            connect_ms: timing.connect_ms,
            tls_ms: timing.tls_ms,
            pretransfer_ms: timing.pretransfer_ms,
            response_start_ms: timing.response_start_ms,
        }
    });
    let fetch = Fetch {
        url: url.to_bytes(),
        initiator: initiator.map(CStr::to_bytes),
        start_us,
        end_us,
    };
    crate::add_resource_entry(js, &info, &fetch, response.as_ref());
}

pub fn has_resource_timing(
    js: Option<Page>,
    timeline: *const c_void,
    url: &CStr,
    initiator: Option<&CStr>,
) -> bool {
    let js = Js::of(js);
    !js.is_null()
        && crate::has_resource(
            js,
            timeline as usize,
            url.to_bytes(),
            initiator.map(CStr::to_bytes),
        )
}

pub fn move_frame_timeline(js: Option<Page>, frame: Node<'_>, realm: ContextHandle) {
    let js = Js::of(js);
    if !js.is_null() {
        crate::move_timeline(js, frame.as_ptr() as usize, realm.as_ptr() as usize);
    }
}

fn coarsen_navigation_timing(timing: &mut NavigationTiming) {
    navigation::coarsen(timing);
}

pub fn mark_navigation(js: Option<Page>, legacy_key: &str) {
    let js = Js::of(js);
    let Some(mut timing) = api::navigation_timing(js.page()) else {
        return;
    };
    let Some(field) = navigation::milestone(&mut timing, legacy_key) else {
        return;
    };
    *field = crate::now_ms(js);
    let milestone_ms = *field;
    api::set_navigation_timing(js.page(), timing);
    let absolute_ms = (page_time_origin_real_ms(js) + milestone_ms).floor() as i64;
    if let Some(ctx) = main_context(js) {
        ctx.with(|scope| navigation::record_legacy_milestone(scope, legacy_key, absolute_ms));
    }
}

fn make_performance_object(scope: &mut Scope<'_>, js: Page, include_memory: bool) -> Value {
    crate::object::make_performance_object(scope, Js::of(Some(js)), include_memory)
}

pub fn install_runtime_hooks() {
    api::set_perf_hooks(api::PerfHooks {
        init,
        teardown,
        clear_frame_clocks: |js, destroy| clear_frame_clocks(Some(js), destroy),
        coarsen_navigation_timing,
        make_performance_object,
        supported_entry_types: crate::supported_entry_types,
        extend_event_target: crate::object::extend_event_target,
        install_entry_list: crate::install_entry_list,
        observer_ctor: crate::observer_ctor,
        observer_observe: crate::observe,
        observer_disconnect: crate::disconnect,
        observer_take_records: crate::take_records,
        add_resource_timed: |js, info, url, initiator, span, resp| {
            add_resource_timed(Some(js), info, url, initiator, span, resp);
        },
    });
}
