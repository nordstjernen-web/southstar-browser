//! Southstar — the document a window object stands for, and window.find() over the page's text.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use southstar_dom::{Kind, Node};
use southstar_js_engine::{Scope, Value};
use southstar_unicode::until_nul;

use crate::ffi::{self, Js};

fn as_document(node: Option<Node<'static>>) -> Option<Node<'static>> {
    node.filter(|n| n.kind() == Kind::Document)
}

fn own_document(js: Js, window: &Value) -> Option<Node<'static>> {
    if js.is_null() || !window.is_object() {
        return None;
    }
    let forwarded = crate::message::forward_of(js, window);
    let window = if forwarded.is_object() {
        &forwarded
    } else {
        window
    };
    if let Some(frame) = ffi::frame_node(js, window) {
        return as_document(ffi::frame_document(Some(frame.node())));
    }
    if crate::message::is_main_window(js, window) {
        return crate::window_events::top_document(ffi::current_document(js));
    }
    None
}

pub(crate) fn document_for(scope: &mut Scope<'_>, window: &Value) -> Option<Node<'static>> {
    let js = ffi::js_of(scope);
    if let Some(doc) = own_document(js, window) {
        return Some(doc);
    }
    if window.is_object() {
        let doc = scope
            .get(window, "document")
            .unwrap_or_else(|_| Value::undefined());
        if let Some(doc) = as_document(ffi::unwrap(&doc)) {
            return Some(doc);
        }
    }
    southstar_js_runtime::api::realm_document(scope)
}

fn frame_document(
    scope: &mut Scope<'_>,
    window: &Value,
    stale: Node<'static>,
) -> Option<Node<'static>> {
    let frame_element = scope
        .get(window, "frameElement")
        .unwrap_or_else(|_| Value::undefined());
    Some(ffi::frame_document(ffi::unwrap(&frame_element)).unwrap_or(stale))
}

pub(crate) fn current_document_for(scope: &mut Scope<'_>, window: &Value) -> Option<Node<'static>> {
    let js = ffi::js_of(scope);
    let forwarded = crate::message::forward_of(js, window);
    let window = if forwarded.is_object() {
        &forwarded
    } else {
        window
    };
    let doc = document_for(scope, window)?;
    if doc.parent().is_none()
        && !js.is_null()
        && Some(doc) != ffi::ce_main_document(js)
        && !scope.global().same_object(window)
    {
        return frame_document(scope, window, doc);
    }
    Some(doc)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

pub(crate) fn find(scope: &mut Scope<'_>, _this: &Value, args: &[Value]) -> Result<Value, Value> {
    let Some(needle) = args.first() else {
        return Ok(Value::boolean(false));
    };
    let Ok(needle) = scope.to_bytes(needle) else {
        return Ok(Value::boolean(false));
    };
    let needle = until_nul(&needle);
    if needle.is_empty() {
        return Ok(Value::boolean(false));
    }
    let case_sensitive = args.get(1).is_some_and(|flag| scope.to_bool(flag));
    let js = ffi::js_of(scope);
    let doc = if js.is_null() {
        None
    } else {
        ffi::current_document(js)
    };
    let found = doc.is_some_and(|doc| {
        let text = doc.collect_text();
        let haystack = until_nul(&text);
        if case_sensitive {
            contains(haystack, needle)
        } else {
            contains(&ffi::casefold(haystack), &ffi::casefold(needle))
        }
    });
    Ok(Value::boolean(found))
}
