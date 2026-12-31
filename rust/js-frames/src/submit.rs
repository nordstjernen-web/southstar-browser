//! Southstar — navigations aimed at a frame: the frame a form or link target names, the sandbox rule on navigating it, and the request queued for it to load.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use std::borrow::Cow;
use std::ffi::{CStr, CString};

use southstar_dom::{Kind, Node, ancestors, ancestors_and_self, children, sandbox};

use crate::ffi::ctx::Ctx;
use crate::ffi::{self, Js, form, load};
use crate::page::{self, Navigation};
use crate::realm::frame_of;
use crate::schedule;

const MAX_DEPTH: usize = 512;

fn non_empty(text: Option<&CStr>) -> Option<&CStr> {
    text.filter(|text| !text.is_empty())
}

fn is_submit_button(node: Node<'_>) -> bool {
    let kind = node.attr(c"type").map(CStr::to_bytes);
    let kind_is = |name: &[u8]| kind.is_some_and(|kind| kind.eq_ignore_ascii_case(name));
    (node.is_tag(southstar_dom::Tag::Button) && (kind.is_none() || kind_is(b"submit")))
        || (node.is_tag(southstar_dom::Tag::Input) && (kind_is(b"submit") || kind_is(b"image")))
}

fn document_of(node: Node<'_>) -> Option<Node<'_>> {
    ancestors_and_self(node).find(|node| node.kind() == Kind::Document)
}

fn top_document(node: Node<'_>) -> Option<Node<'_>> {
    ancestors_and_self(node)
        .last()
        .filter(|root| root.kind() == Kind::Document)
}

fn frame_holding(doc: Node<'_>) -> Option<Node<'_>> {
    doc.parent().filter(|owner| {
        (*owner).is_tag(southstar_dom::Tag::Iframe) || (*owner).is_tag(southstar_dom::Tag::Frame)
    })
}

fn first_in_document<'a>(
    node: Node<'a>,
    depth: usize,
    found: &impl Fn(Node<'a>) -> bool,
) -> Option<Node<'a>> {
    if depth >= MAX_DEPTH {
        return None;
    }
    for child in children(node) {
        if child.kind() == Kind::Document {
            continue;
        }
        if found(child) {
            return Some(child);
        }
        if let Some(hit) = first_in_document(child, depth + 1, found) {
            return Some(hit);
        }
    }
    None
}

fn frame_named<'a>(node: Node<'a>, name: &[u8], depth: usize) -> Option<Node<'a>> {
    if depth >= MAX_DEPTH {
        return None;
    }
    for child in children(node) {
        if (child.is_tag(southstar_dom::Tag::Iframe) || child.is_tag(southstar_dom::Tag::Frame))
            && child.attr(c"name").map(CStr::to_bytes) == Some(name)
        {
            return Some(child);
        }
        if let Some(hit) = frame_named(child, name, depth + 1) {
            return Some(hit);
        }
    }
    None
}

fn target_name<'a>(form: Node<'a>, button: Option<Node<'a>>, doc: Node<'a>) -> &'a [u8] {
    let target = button
        .and_then(|button| non_empty(button.attr(c"formtarget")))
        .or_else(|| form.attr(c"target"))
        .or_else(|| {
            first_in_document(doc, 0, &|node| {
                node.is_tag(southstar_dom::Tag::Base) && node.attr(c"target").is_some()
            })
            .and_then(|base| base.attr(c"target"))
        });
    target.map_or(&[][..], |target| target.to_bytes().trim_ascii())
}

enum Destination<'a> {
    Own,
    Frame(Node<'a>),
    Page,
    Popup,
}

fn destination<'a>(page: Node<'a>, doc: Node<'a>, target: &[u8]) -> Destination<'a> {
    let is = |keyword: &[u8]| target.eq_ignore_ascii_case(keyword);
    if target.is_empty() || is(b"_self") {
        return Destination::Own;
    }
    if is(b"_top") {
        return Destination::Page;
    }
    if is(b"_parent") {
        return match frame_holding(doc) {
            Some(own) => document_of(own)
                .and_then(frame_holding)
                .map_or(Destination::Page, Destination::Frame),
            None => Destination::Own,
        };
    }
    if target.starts_with(b"_") {
        return Destination::Popup;
    }
    frame_named(page, target, 0).map_or(Destination::Popup, Destination::Frame)
}

fn sandbox_allows(js: Js, source: Node<'_>, doc: Node<'_>, to: &Destination<'_>) -> bool {
    match to {
        Destination::Own => true,
        Destination::Frame(frame) => {
            sandbox::effective(source) & sandbox::ACTIVE == 0
                || frame_holding(doc) == Some(*frame)
                || ancestors(*frame).any(|a| a == doc)
        }
        Destination::Page => may_leave(js, source),
        Destination::Popup => !sandbox::blocks_popups(source) && may_leave(js, source),
    }
}

fn may_leave(js: Js, source: Node<'_>) -> bool {
    !sandbox::blocks_page_navigation(source, ffi::has_transient_activation(js))
}

pub enum LinkTarget {
    Unhandled,
    Navigated,
    Top,
}

pub(crate) fn follow_link_target(js: Js, anchor: Node<'_>, url: &CStr) -> LinkTarget {
    if js.is_null() || ffi::halted(js) || !load::node_in_page(js, anchor) {
        return LinkTarget::Unhandled;
    }
    let (Some(doc), Some(page)) = (document_of(anchor), top_document(anchor)) else {
        return LinkTarget::Unhandled;
    };
    let to = destination(page, doc, target_name(anchor, None, doc));
    if !sandbox_allows(js, anchor, doc, &to) {
        return LinkTarget::Navigated;
    }
    match to {
        Destination::Frame(frame) => {
            navigate_frame(js, frame, link_navigation(js, anchor, url));
            LinkTarget::Navigated
        }
        Destination::Page | Destination::Popup if frame_holding(doc).is_some() => LinkTarget::Top,
        _ => LinkTarget::Unhandled,
    }
}

pub(crate) fn follow_link_in_own_frame(js: Js, anchor: Node<'_>, url: Option<&CStr>) -> bool {
    let Some((doc, own)) = document_of(anchor).and_then(|doc| Some((doc, frame_holding(doc)?)))
    else {
        return false;
    };
    let Some(url) = url.filter(|_| !js.is_null() && !ffi::halted(js)) else {
        return true;
    };
    let bytes = url.to_bytes();
    let loadable = load::is_http_or_https(Some(url))
        || bytes
            .get(..5)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case(b"data:"));
    let shown = document_url(js, doc);
    let fragment_only = bytes.contains(&b'#')
        && shown.is_some_and(|shown| without_fragment(&shown) == without_fragment(url));
    if loadable && !fragment_only {
        navigate_frame(js, own, link_navigation(js, anchor, url));
    }
    true
}

fn without_fragment(url: &CStr) -> &[u8] {
    let bytes = url.to_bytes();
    let end = bytes.iter().position(|&byte| byte == b'#');
    &bytes[..end.unwrap_or(bytes.len())]
}

pub(crate) fn may_navigate_frame(js: Js, from: Node<'_>, target: Option<Node<'_>>) -> bool {
    match target {
        Some(target) => {
            sandbox::effective(from) & sandbox::ACTIVE == 0
                || ancestors_and_self(target).any(|a| a == from)
        }
        None => !sandbox::blocks_page_navigation(from, ffi::has_transient_activation(js)),
    }
}

pub(crate) fn may_navigate_page(js: Js, realm: Option<Ctx>) -> bool {
    let activated = ffi::has_transient_activation(js);
    let blocked = |frame: Node<'_>| sandbox::blocks_page_navigation(frame, activated);
    match realm {
        Some(realm) => page::frame_of_realm(js, realm)
            .and_then(ffi::frame_node)
            .is_none_or(|frame| !blocked(frame)),
        None => !page::realms(js)
            .into_iter()
            .filter_map(|(frame, _)| ffi::frame_node(frame))
            .any(blocked),
    }
}

pub(crate) fn may_open_popup(js: Js, realm: Option<Ctx>) -> bool {
    let blocked = |frame: Node<'_>| sandbox::blocks_popups(frame);
    match realm {
        Some(realm) => page::frame_of_realm(js, realm)
            .and_then(ffi::frame_node)
            .is_none_or(|frame| !blocked(frame)),
        None => !page::realms(js)
            .into_iter()
            .filter_map(|(frame, _)| ffi::frame_node(frame))
            .any(blocked),
    }
}

fn requesting_document(js: Js, node: Node<'_>) -> Option<CString> {
    sandbox::requester(node)
        .map(Cow::into_owned)
        .or_else(|| Some(load::top_url(js)))
}

fn link_navigation(js: Js, anchor: Node<'_>, url: &CStr) -> Navigation {
    Navigation {
        url: url.to_owned(),
        form_body: None,
        initiator: requesting_document(js, anchor),
    }
}

pub(crate) fn navigate_frame(js: Js, frame: Node<'_>, navigation: Navigation) {
    page::update_frame(js, frame_of(frame), |entry| {
        entry.navigation = Some(navigation);
    });
    schedule::schedule(js, frame, true);
}

fn document_url(js: Js, doc: Node<'_>) -> Option<CString> {
    match frame_holding(doc) {
        Some(owner) => page::frame_entry(js, frame_of(owner), |entry| entry.url.clone()).flatten(),
        None => load::page_url(js),
    }
}

fn without_query_or_fragment(url: &CStr) -> &[u8] {
    let bytes = url.to_bytes();
    let end = bytes
        .iter()
        .position(|&byte| byte == b'?' || byte == b'#')
        .unwrap_or(bytes.len());
    &bytes[..end]
}

fn navigation_for(
    js: Js,
    form_node: Node<'_>,
    submitter: Option<Node<'_>>,
    doc: Node<'_>,
) -> Option<Navigation> {
    let button = submitter.filter(|submitter| is_submit_button(*submitter));
    let attr = |name: &CStr, form_name: &CStr| {
        button
            .and_then(|button| non_empty(button.attr(name)))
            .or_else(|| form_node.attr(form_name))
    };
    let is_post = attr(c"formmethod", c"method")
        .is_some_and(|method| method.to_bytes().eq_ignore_ascii_case(b"post"));
    let action = match non_empty(attr(c"formaction", c"action")) {
        Some(action) => {
            let base = load::node_doc_base(js, form_node)?;
            ffi::resolve_url(&base, action)?
        }
        None => document_url(js, doc)?,
    };
    if !load::is_http_or_https(Some(&action))
        || !form::csp_form_action_allowed(js, form_node, &action)
    {
        return None;
    }
    let charset = non_empty(form_node.attr(c"accept-charset"));
    let data = form::urlencoded(form_node, doc, submitter, charset);
    if is_post {
        return Some(Navigation {
            url: action,
            form_body: Some(data),
            initiator: requesting_document(js, form_node),
        });
    }
    let mut url = without_query_or_fragment(&action).to_vec();
    url.push(b'?');
    url.extend_from_slice(&data);
    Some(Navigation {
        url: CString::new(url).ok()?,
        form_body: None,
        initiator: requesting_document(js, form_node),
    })
}

pub(crate) fn submit_into_frame(js: Js, form_node: Node<'_>, submitter: Option<Node<'_>>) -> bool {
    if js.is_null() || ffi::halted(js) || !load::node_in_page(js, form_node) {
        return false;
    }
    let submitter = submitter.filter(|submitter| *submitter != form_node);
    let (Some(doc), Some(page)) = (document_of(form_node), top_document(form_node)) else {
        return false;
    };
    let button = submitter.filter(|submitter| is_submit_button(*submitter));
    let target = target_name(form_node, button, doc);
    let to = destination(page, doc, target);
    if sandbox::blocks_forms(form_node) || !sandbox_allows(js, form_node, doc, &to) {
        return true;
    }
    let frame = match to {
        Destination::Own => frame_holding(doc),
        Destination::Frame(frame) => Some(frame),
        Destination::Page | Destination::Popup => None,
    };
    let Some(frame) = frame else {
        return false;
    };
    if let Some(navigation) = navigation_for(js, form_node, submitter, doc) {
        navigate_frame(js, frame, navigation);
    }
    true
}
