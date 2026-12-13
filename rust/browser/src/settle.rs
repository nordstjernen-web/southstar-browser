//! Southstar — advancing a page: the settle loop after load, the per-frame tick, whether anything is still animating and whether the page is busy.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use core::ffi::c_int;

use crate::ffi::{self, NsBrowser};
use crate::{images, page, scroll};

const SETTLE_QUIET_TICKS: c_int = 3;
const HOVER_RELAYOUT_MIN_US: i64 = 60000;
const MAIN_LOOP_BATCH: c_int = 64;
const TICK_GUARD: c_int = 4096;

pub struct SettleState {
    quiet_ticks: c_int,
    deadline_us: i64,
}

impl SettleState {
    pub fn new(deadline_us: i64) -> SettleState {
        SettleState {
            quiet_ticks: 0,
            deadline_us,
        }
    }
}

fn settle_quiet(b: &NsBrowser) -> bool {
    if b.dirty.get() {
        return false;
    }
    if b.anim().is_some_and(|anim| anim.has_active()) {
        return false;
    }
    if b.js().is_some_and(ffi::Js::has_pending_work) {
        return false;
    }
    if b.js().is_some_and(ffi::Js::has_pending_animation_frame) {
        return false;
    }
    if b.images().is_some_and(ffi::Images::has_pending) {
        return false;
    }
    if b.videos().is_some_and(ffi::Videos::has_pending) {
        return false;
    }
    !ffi::main_context_pending()
}

pub(crate) fn note_videos(b: &NsBrowser) {
    if let (Some(videos), Some(layout)) = (b.videos(), b.layout()) {
        videos.discover(layout, b.doc());
        if let Some(layout) = b.layout() {
            videos.note_layout(
                layout,
                b.cur_scroll_x.get(),
                b.cur_scroll_y.get(),
                b.cur_scale.get(),
            );
        }
    }
}

fn free_replaced_strings(b: &NsBrowser) {
    if b.js().is_none_or(|js| !js.running_script()) {
        southstar_dom::free_retired();
    }
}

fn tick_smil(b: &NsBrowser, now: i64) -> bool {
    let Some(timeline) = b.smil() else {
        return false;
    };
    let changed = timeline.tick(now);
    ffi::Js::dispatch_smil_events(b.js(), &timeline);
    changed
}

pub fn settle_tick(b: &NsBrowser, state: &mut SettleState) -> bool {
    free_replaced_strings(b);
    let now = southstar_glib::monotonic_us();
    if now >= state.deadline_us {
        return true;
    }
    if busy(b) {
        state.quiet_ticks = 0;
        return false;
    }
    if let Some(images) = b.images() {
        images.tick(now);
    }
    if let (Some(videos), Some(_)) = (b.videos(), b.layout()) {
        note_videos(b);
        videos.tick(now);
    }
    if let Some(anim) = b.anim()
        && anim.tick(now)
    {
        b.cascade_dirty.set(true);
        if anim.needs_layout() {
            b.dirty.set(true);
        }
    }
    tick_smil(b, now);
    if let (Some(anim), Some(js)) = (b.anim(), b.js()) {
        js.dispatch_anim_events(anim);
    }
    if let Some(js) = b.js() {
        js.run_animation_frame();
    }
    if b.js().is_some_and(ffi::Js::consume_mutated) {
        b.dirty.set(true);
    }
    if b.dirty.get() && page::mutation_relayout_due(b) && page::relayout_from_mutation(b) {
        b.dirty.set(false);
    }
    if settle_quiet(b) {
        state.quiet_ticks += 1;
        if state.quiet_ticks >= SETTLE_QUIET_TICKS {
            return true;
        }
    } else {
        state.quiet_ticks = 0;
    }
    false
}

pub fn drained_quiet(b: &NsBrowser) -> bool {
    if busy(b) {
        return false;
    }
    tick_smil(b, southstar_glib::monotonic_us());
    if b.js().is_some_and(ffi::Js::consume_mutated) {
        b.dirty.set(true);
    }
    if b.js().is_some_and(ffi::Js::needs_tick) {
        return false;
    }
    if b.smil().is_some_and(|timeline| timeline.has_active()) {
        return false;
    }
    if b.videos().is_some_and(|videos| !videos.is_empty()) {
        return false;
    }
    settle_quiet(b)
}

pub fn settle(b: &NsBrowser, settle_ms: c_int) {
    if settle_ms <= 0 {
        return;
    }
    if b.videos().is_some() && b.layout().is_some() {
        note_videos(b);
    }
    if settle_quiet(b) {
        return;
    }
    ffi::run_settle_loop(b, settle_ms);
}

fn hover_relayout_gap(b: &NsBrowser) -> i64 {
    (b.relayout_cost_us.get() * 2).max(HOVER_RELAYOUT_MIN_US)
}

fn pump_main_loop(deadline: i64) -> bool {
    let mut did_iter = false;
    let mut it = 0;
    while ffi::main_context_pending() {
        if it >= MAIN_LOOP_BATCH {
            break;
        }
        it += 1;
        if southstar_glib::monotonic_us() >= deadline {
            break;
        }
        ffi::main_context_iteration();
        did_iter = true;
    }
    did_iter
}

pub fn tick(b: &NsBrowser, budget_ms: c_int) -> bool {
    let budget_ms = budget_ms.max(0);
    free_replaced_strings(b);
    if b.refresh_due_us.get() != 0
        && !b.pending_nav.is_set()
        && southstar_glib::monotonic_us() >= b.refresh_due_us.get()
    {
        b.refresh_due_us.set(0);
        b.pending_nav.put(b.refresh_url.take());
    }
    let deadline = southstar_glib::monotonic_us() + i64::from(budget_ms) * 1000;
    let mut changed = false;
    if let Some(js) = b.js() {
        let (x, y) = (b.cur_scroll_x.get(), b.cur_scroll_y.get());
        if !b.pending_scroll.get()
            && ((x - b.js_scroll_x.get()).abs() > 0.5 || (y - b.js_scroll_y.get()).abs() > 0.5)
        {
            b.js_scroll_x.set(x);
            b.js_scroll_y.set(y);
            js.note_viewport_scroll(x, y);
        }
    }
    if b.hover_restyle_pending.get() {
        let now = southstar_glib::monotonic_us();
        if now - b.hover_relayout_us.get() >= hover_relayout_gap(b) {
            b.hover_restyle_pending.set(false);
            b.hover_relayout_us.set(now);
            page::relayout(b);
            b.dirty.set(false);
            changed = true;
        }
    }
    let mut guard = 0;
    loop {
        let now = southstar_glib::monotonic_us();
        if b.images().is_some_and(|images| images.tick(now)) {
            changed = true;
        }
        if let (Some(videos), Some(_)) = (b.videos(), b.layout()) {
            note_videos(b);
            if videos.tick(now) {
                changed = true;
            }
        }
        if let Some(anim) = b.anim()
            && anim.tick(now)
        {
            changed = true;
            b.cascade_dirty.set(true);
            if anim.needs_layout() {
                b.dirty.set(true);
            }
        }
        if tick_smil(b, now) {
            changed = true;
        }
        if let (Some(anim), Some(js)) = (b.anim(), b.js()) {
            js.dispatch_anim_events(anim);
        }
        if b.js().is_some_and(ffi::Js::run_animation_frame) {
            changed = true;
        }
        if !pump_main_loop(deadline) {
            break;
        }
        guard += 1;
        if guard >= TICK_GUARD || southstar_glib::monotonic_us() >= deadline {
            break;
        }
    }
    if b.js().is_some_and(ffi::Js::consume_mutated) {
        b.dirty.set(true);
    }
    if b.dirty.get() && page::mutation_relayout_due(b) && page::relayout_from_mutation(b) {
        changed = true;
        b.dirty.set(false);
        if b.videos().is_some() && b.layout().is_some() {
            note_videos(b);
        }
    }
    scroll::follow_scroll_anchor(b);
    if b.pending_scroll.get() {
        changed = true;
    }
    if b.repaint_requested.take() {
        changed = true;
    }
    if !changed && b.videos().is_some_and(ffi::Videos::waiting_growth) {
        changed = true;
    }
    changed
}

pub fn busy(b: &NsBrowser) -> bool {
    ffi::engine_in_blocking_fetch() || b.js().is_some_and(ffi::Js::in_pump)
}

pub fn animating(b: &NsBrowser) -> bool {
    b.dirty.get()
        || b.repaint_requested.get()
        || b.hover_restyle_pending.get()
        || b.refresh_due_us.get() != 0
        || b.refresh_url.is_set()
        || images::images_outstanding(b) > 0
        || b.js().is_some_and(ffi::Js::has_pending_animation_frame)
        || b.js().is_some_and(ffi::Js::needs_tick)
        || b.anim().is_some_and(|anim| anim.has_active())
        || b.smil().is_some_and(|timeline| timeline.has_active())
        || b.images().is_some_and(ffi::Images::animating)
        || b.videos().is_some_and(ffi::Videos::animating)
}
