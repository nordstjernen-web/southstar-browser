//! Southstar — per-page frame state: the frame table (each frame's realm, window, URL and referrer), the realm cloners and the pristine platform snapshot, the initial about:blank realms and the frame load queues.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use southstar_js_engine::PageList;
use std::collections::HashMap;
use std::ffi::CString;
use std::rc::Rc;

use southstar_csp::Csp;
use southstar_dom::{Kind, MAX_DEPTH, Node, WeakNode};
use southstar_js_engine::Value;

use crate::cloner::Shared;
use crate::cross_window::CrossWindow;
use crate::ffi::Js;
use crate::ffi::ctx::Ctx;
use crate::pristine::Pristine;
use crate::realm::frame_of;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Frame(pub WeakNode);

pub(crate) struct Navigation {
    pub url: CString,
    pub form_body: Option<Vec<u8>>,
    pub initiator: Option<CString>,
}

#[derive(Default)]
pub(crate) enum FramePolicy {
    #[default]
    Inherit,
    Own(Option<Rc<Csp>>),
}

#[derive(Default)]
pub(crate) struct FrameEntry {
    pub realm: Option<Ctx>,
    pub window: Option<Value>,
    pub document: Option<Value>,
    pub url: Option<CString>,
    pub referrer: Option<CString>,
    pub navigation: Option<Navigation>,
    pub policy: FramePolicy,
}

impl FrameEntry {
    fn is_empty(&self) -> bool {
        self.realm.is_none()
            && self.window.is_none()
            && self.document.is_none()
            && self.url.is_none()
            && self.referrer.is_none()
            && self.navigation.is_none()
            && matches!(self.policy, FramePolicy::Inherit)
    }
}

#[derive(Default)]
pub(crate) struct Page {
    pub frames: HashMap<Frame, FrameEntry>,
    pub cloners: HashMap<Ctx, Shared>,
    pub cloners_made: bool,
    pub initial_blank: HashMap<Frame, Ctx>,
    pub navigating_for: Option<CString>,
    pub pending_loads: Vec<Frame>,
    pub deferred_loads: Vec<Frame>,
    pub iframe_globals: HashMap<Frame, Vec<CString>>,
    pub pristine: Option<Rc<Pristine>>,
    pub natives: Option<Rc<Pristine>>,
    pub navigators: HashMap<i32, Frame>,
    pub next_navigator: i32,
    pub cross_windows: Vec<CrossWindow>,
}

thread_local! {
    static PAGES: PageList<Js, Page> = const { PageList::new() };
}

pub(crate) fn with<R>(js: Js, f: impl FnOnce(&mut Page) -> R) -> R {
    PAGES.with(|pages| pages.with(js, f))
}

pub(crate) fn peek<R>(js: Js, f: impl FnOnce(&Page) -> R) -> Option<R> {
    PAGES.with(|pages| pages.peek(js, f))
}

pub(crate) fn peek_mut<R>(js: Js, f: impl FnOnce(&mut Page) -> R) -> Option<R> {
    PAGES.with(|pages| pages.peek_mut(js, f))
}

pub(crate) fn take(js: Js) -> Option<Page> {
    PAGES.with(|pages| pages.take(js))
}

pub(crate) fn frame_entry<R>(js: Js, frame: Frame, f: impl FnOnce(&FrameEntry) -> R) -> Option<R> {
    peek(js, |page| page.frames.get(&frame).map(f)).flatten()
}

pub(crate) fn update_frame<R>(js: Js, frame: Frame, f: impl FnOnce(&mut FrameEntry) -> R) -> R {
    with(js, |page| {
        let entry = page.frames.entry(frame).or_default();
        let result = f(entry);
        if entry.is_empty() {
            page.frames.remove(&frame);
        }
        result
    })
}

pub(crate) fn frame_of_realm(js: Js, realm: Ctx) -> Option<Frame> {
    peek(js, |page| {
        page.frames
            .iter()
            .find(|(_, entry)| entry.realm == Some(realm))
            .map(|(frame, _)| *frame)
    })
    .flatten()
}

pub(crate) fn realms(js: Js) -> Vec<(Frame, Ctx)> {
    peek(js, |page| {
        page.frames
            .iter()
            .filter_map(|(frame, entry)| entry.realm.map(|realm| (*frame, realm)))
            .collect()
    })
    .unwrap_or_default()
}

fn embedding_frame(frame: Node<'_>) -> Option<Node<'_>> {
    southstar_dom::ancestors(frame)
        .find(|holder| holder.kind() == Kind::Document)
        .and_then(|doc| doc.parent())
}

pub(crate) fn own_policy(js: Js, frame: Node<'_>) -> Option<Option<Rc<Csp>>> {
    let mut frame = Some(frame);
    for _ in 0..MAX_DEPTH {
        let node = frame?;
        let own = frame_entry(js, frame_of(node), |entry| match &entry.policy {
            FramePolicy::Own(csp) => Some(csp.clone()),
            FramePolicy::Inherit => None,
        })
        .flatten();
        if own.is_some() {
            return own;
        }
        frame = embedding_frame(node);
    }
    None
}
