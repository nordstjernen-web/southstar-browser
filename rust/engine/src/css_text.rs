//! Southstar — decoding of external style sheets by byte order mark, header charset, `@charset` and the environment encoding.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use southstar_html_util::{decode_with_encoding, encoding_for_label_utf16};

const CHARSET_PREFIX: &[u8] = b"@charset \"";
const CHARSET_SCAN_MAX: usize = 1024;

pub struct SheetText {
    pub encoding: &'static str,
    pub text: Vec<u8>,
}

fn bom_length(raw: &[u8]) -> usize {
    if raw.starts_with(b"\xef\xbb\xbf") {
        3
    } else if raw.starts_with(b"\xfe\xff") || raw.starts_with(b"\xff\xfe") {
        2
    } else {
        0
    }
}

fn bom_encoding(raw: &[u8], bom_len: usize) -> Option<&'static str> {
    match bom_len {
        3 => Some("UTF-8"),
        2 if raw[0] == 0xfe => Some("UTF-16BE"),
        2 => Some("UTF-16LE"),
        _ => None,
    }
}

fn charset_rule_encoding(raw: &[u8]) -> Option<&'static str> {
    let head = &raw[..raw.len().min(CHARSET_SCAN_MAX)];
    let rest = head.strip_prefix(CHARSET_PREFIX)?;
    let end = rest.iter().position(|&b| b == b'"' || b == b';')?;
    if rest.get(end) != Some(&b'"') || rest.get(end + 1) != Some(&b';') {
        return None;
    }
    let name = encoding_for_label_utf16(&rest[..end])?;
    Some(if name.starts_with("UTF-16") {
        "UTF-8"
    } else {
        name
    })
}

fn nul_to_replacement(text: Vec<u8>) -> Vec<u8> {
    if !text.contains(&0) {
        return text;
    }
    let mut out = Vec::with_capacity(text.len() + 8);
    for &b in &text {
        if b == 0 {
            out.extend_from_slice("\u{fffd}".as_bytes());
        } else {
            out.push(b);
        }
    }
    out
}

pub fn decode_sheet(
    raw: &[u8],
    header: Option<&'static str>,
    environment: Option<&'static str>,
) -> SheetText {
    let bom_len = bom_length(raw);
    let encoding = bom_encoding(raw, bom_len)
        .or(header)
        .or_else(|| charset_rule_encoding(raw))
        .or(environment)
        .unwrap_or("UTF-8");
    let text = decode_with_encoding(&raw[bom_len..], encoding);
    SheetText {
        encoding,
        text: nul_to_replacement(text),
    }
}
