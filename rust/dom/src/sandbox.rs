//! Southstar — iframe sandbox flags: the sandbox attribute's tokens and the flags in force for a node, intersected over every sandboxed frame above it.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use core::ffi::CStr;
use std::borrow::Cow;
use std::ffi::CString;

use crate::{Node, ancestors, ancestors_and_self};

pub const ACTIVE: u32 = 1 << 0;
pub const ALLOW_SCRIPTS: u32 = 1 << 1;
pub const ALLOW_FORMS: u32 = 1 << 2;
pub const ALLOW_SAME_ORIGIN: u32 = 1 << 3;
const ALLOW_POPUPS: u32 = 1 << 4;
pub const ALLOW_TOP_NAVIGATION: u32 = 1 << 6;
const ALLOW_TOP_NAVIGATION_BY_USER: u32 = 1 << 7;
const ALLOW_DOWNLOADS: u32 = 1 << 8;

const TOKENS: &[(&[u8], u32)] = &[
    (b"allow-scripts", ALLOW_SCRIPTS),
    (b"allow-forms", ALLOW_FORMS),
    (b"allow-same-origin", ALLOW_SAME_ORIGIN),
    (b"allow-popups", ALLOW_POPUPS),
    (b"allow-modals", 1 << 5),
    (b"allow-top-navigation", ALLOW_TOP_NAVIGATION),
    (
        b"allow-top-navigation-by-user-activation",
        ALLOW_TOP_NAVIGATION_BY_USER,
    ),
    (b"allow-downloads", ALLOW_DOWNLOADS),
    (b"allow-popups-to-escape-sandbox", 1 << 9),
    (b"allow-pointer-lock", 1 << 10),
    (b"allow-presentation", 1 << 11),
    (b"allow-orientation-lock", 1 << 12),
    (b"allow-storage-access-by-user-activation", 1 << 14),
];

fn parse_tokens(value: &[u8]) -> u32 {
    value
        .split(|byte| byte.is_ascii_whitespace() || *byte == 0x0b)
        .filter(|token| !token.is_empty())
        .filter_map(|token| {
            TOKENS
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(token))
                .map(|(_, flag)| *flag)
        })
        .fold(ACTIVE, |flags, flag| flags | flag)
}

pub fn effective(node: Node<'_>) -> u32 {
    let mut flags: Option<u32> = None;
    for frame in ancestors_and_self(node) {
        if frame.element_name() != Some(b"iframe") {
            continue;
        }
        let Some(value) = frame.attr(c"sandbox") else {
            continue;
        };
        let parsed = parse_tokens(value.to_bytes());
        flags = Some(flags.map_or(parsed, |flags| flags & parsed));
    }
    flags.map_or(0, |flags| flags | ACTIVE)
}

pub fn origin_is_opaque(node: Node<'_>) -> bool {
    let flags = effective(node);
    flags & ACTIVE != 0 && flags & ALLOW_SAME_ORIGIN == 0
}

pub fn blocks_scripts(node: Node<'_>) -> bool {
    let flags = effective(node);
    flags & ACTIVE != 0 && flags & ALLOW_SCRIPTS == 0
}

pub fn blocks_downloads(node: Node<'_>) -> bool {
    let flags = effective(node);
    flags & ACTIVE != 0 && flags & ALLOW_DOWNLOADS == 0
}

pub fn blocks_forms(node: Node<'_>) -> bool {
    let flags = effective(node);
    flags & ACTIVE != 0 && flags & ALLOW_FORMS == 0
}

pub fn blocks_popups(node: Node<'_>) -> bool {
    let flags = effective(node);
    flags & ACTIVE != 0 && flags & ALLOW_POPUPS == 0
}

pub fn blocks_page_navigation(node: Node<'_>, activated: bool) -> bool {
    let flags = effective(node);
    flags & ACTIVE != 0
        && flags & ALLOW_TOP_NAVIGATION == 0
        && !(activated && flags & ALLOW_TOP_NAVIGATION_BY_USER != 0)
}

fn opaque_requester(node: Node<'_>) -> CString {
    let document = crate::tree::document_root(node).as_ptr().addr();
    southstar_url::bytes::opaque_document(document)
}

pub fn download_name<'a>(link: Node<'a>, page: &CStr, url: &[u8]) -> Option<&'a CStr> {
    let name = link.attr(c"download")?;
    let local = [&b"data:"[..], b"blob:"].iter().any(|scheme| {
        url.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    });
    let own = || match requester(link) {
        Some(document) => southstar_url::bytes::same_origin(document.to_bytes(), url),
        None => southstar_url::bytes::same_origin(page.to_bytes(), url),
    };
    (local || own()).then_some(name)
}

pub fn requester(node: Node<'_>) -> Option<Cow<'_, CStr>> {
    if origin_is_opaque(node) {
        return Some(Cow::Owned(opaque_requester(node)));
    }
    let url = ancestors(node)
        .filter(|frame| {
            matches!(
                frame.element_name(),
                Some(b"iframe" | b"frame" | b"object" | b"embed")
            )
        })
        .find_map(|frame| {
            frame
                .attr(c"data-nd-frame-url")
                .filter(|url| !url.is_empty() && !url.to_bytes().starts_with(b"about:"))
        })?;
    Some(if url.to_bytes().starts_with(b"data:") {
        Cow::Owned(opaque_requester(node))
    } else {
        Cow::Borrowed(url)
    })
}
