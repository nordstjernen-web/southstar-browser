//! Southstar — tree roots and containment, the active modal and inertness, and details opened for a fragment.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use core::cell::Cell;
use core::ptr;

use crate::node::FLAG_FRAGMENT;
use crate::{Kind, MAX_DEPTH, Node, NsNode, WeakNode, ancestors_and_self, children};

thread_local! {
    static ACTIVE_MODAL: Cell<Option<WeakNode>> = const { Cell::new(None) };
}

pub fn root(node: Node<'_>) -> Node<'_> {
    let mut root = node;
    let mut depth = 0;
    while let Some(parent) = root.parent() {
        if depth >= MAX_DEPTH {
            break;
        }
        depth += 1;
        root = parent;
    }
    root
}

pub fn document_root(node: Node<'_>) -> Node<'_> {
    ancestors_and_self(node)
        .find(|n| n.kind() == Kind::Document || n.parent().is_none())
        .unwrap_or(node)
}

pub fn is_connected(node: Node<'_>) -> bool {
    let root = root(node);
    root.kind() == Kind::Document && root.flags() & FLAG_FRAGMENT == 0
}

pub fn contains(ancestor: *const NsNode, node: Node) -> bool {
    ancestors_and_self(node).any(|n| ptr::eq(n.as_ptr(), ancestor))
}

pub fn set_active_modal(modal: Option<Node>) {
    ACTIVE_MODAL.set(modal.map(Node::downgrade));
}

pub fn active_modal() -> Option<Node<'static>> {
    ACTIVE_MODAL.get().and_then(WeakNode::get)
}

pub fn effectively_inert(el: Node) -> bool {
    if !el.is_element() {
        return false;
    }
    if ancestors_and_self(el).any(|n| n.is_element() && n.attr(c"inert").is_some()) {
        return true;
    }
    active_modal().is_some_and(|modal| modal != el && !contains(modal.as_ptr(), el))
}

pub fn hidden_until_found(el: Node) -> bool {
    el.is_element()
        && el
            .attr(c"hidden")
            .is_some_and(|h| h.to_bytes().eq_ignore_ascii_case(b"until-found"))
}

pub fn details_fragment_needs_open(details: Node, target: Node) -> bool {
    if details.element_name() != Some(b"details")
        || target == details
        || details.attr(c"open").is_some()
    {
        return false;
    }
    let mut child = Some(target);
    let mut steps = 0;
    while let Some(c) = child {
        if c.parent() == Some(details) || steps >= MAX_DEPTH {
            break;
        }
        steps += 1;
        child = c.parent();
    }
    let Some(child) = child.filter(|c| c.parent() == Some(details)) else {
        return false;
    };
    children(details)
        .find(|c| c.is_tag(crate::Tag::Summary))
        .is_none_or(|summary| summary != child)
}
