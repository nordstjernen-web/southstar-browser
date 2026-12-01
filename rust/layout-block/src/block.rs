//! Southstar — laying out a block container: its used width, auto margins and content box, then flex, grid or block flow of its children and its used height.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use core::sync::atomic::{AtomicI32, Ordering};

use southstar_layout::BoxRef;
use southstar_layout_float::{box_establishes_bfc, style_is_grid_container};
use southstar_layout_geom::{
    box_iframe_ratio_fills_width, box_takes_iframe_default_width, edges_into_box,
    flex_direction_of, flex_row_item_basis, height_keyword_stretches, is_atomic_inline_container,
    keyword_or, length_resolve, style_is_absolute_or_fixed, style_is_flex_container,
};
use southstar_style::{
    CALC_SIZE_ANY, CALC_SIZE_AUTO, CALC_SIZE_FIT_CONTENT, CALC_SIZE_MAX_CONTENT,
    CALC_SIZE_MIN_CONTENT, CALC_SIZE_PERCENT, CALC_SIZE_STRETCH, CalcSize, Kind, PropId, StyleRef,
    ValueRef, display_of,
};

use crate::align::length_is_auto;
use crate::ffi::{
    ContentBox, inline_runs_join_splits, intrinsic_keyword_width, layout_flex_column,
    layout_flex_row, layout_grid, measure_natural_width, min_width_of, reorder_children_by_order,
    style_of, text_input_intrinsic_width,
};
use crate::fieldset::{layout_rendered_legend, rendered_legend, set_content_block_size};
use crate::flow::{FlowStart, block_height_is_auto, layout_flow};
use crate::height::{HeightInput, finish_height};
use southstar_layout_geom::flex::{grow_of, wraps};

const GRID_NESTING_MAX: i32 = 64;
static GRID_NESTING: AtomicI32 = AtomicI32::new(0);

fn keyword_bytes(v: Option<ValueRef<'_>>) -> Option<&[u8]> {
    v.filter(|v| v.kind() == Kind::Keyword)
        .and_then(ValueRef::keyword_text)
        .map(|k| k.to_bytes())
}

fn prop<'a>(s: Option<StyleRef<'a>>, p: PropId) -> Option<ValueRef<'a>> {
    s.and_then(|s| s.get(p))
}

fn non_negative(v: f64) -> f64 {
    if v < 0.0 { 0.0 } else { v }
}

fn mi_style<'a>(inherited: Option<StyleRef<'a>>, b: BoxRef<'a>) -> Option<StyleRef<'a>> {
    inherited.or_else(|| style_of(b))
}

struct UsedWidth {
    cw: f64,
    explicit: bool,
    border_box: bool,
}

fn flex_col_item_stretches(b: BoxRef<'_>, parent: BoxRef<'_>) -> bool {
    let style = style_of(b);
    let mut eff = style.and_then(|s| s.keyword_of(PropId::AlignSelf));
    if eff.is_none_or(|e| e.to_bytes() == b"auto") {
        eff = Some(keyword_or(style_of(parent), PropId::AlignItems, c"stretch"));
    }
    let eff = eff.map_or(&b""[..], |e| e.to_bytes());
    if eff != b"stretch" && eff != b"normal" {
        return false;
    }
    !(length_is_auto(prop(style, PropId::MarginLeft))
        || length_is_auto(prop(style, PropId::MarginRight)))
}

fn calc_size_width(
    b: BoxRef<'_>,
    cs: CalcSize,
    mi: Option<StyleRef<'_>>,
    avail: f64,
    base: f64,
) -> f64 {
    let avail = non_negative(avail);
    let shrinks = is_atomic_inline_container(display_of(style_of(b)));
    let fit = || {
        let mn = min_width_of(b, mi);
        measure_natural_width(b, mi).min(avail).max(mn)
    };
    let basis = match cs.basis {
        CALC_SIZE_MIN_CONTENT => min_width_of(b, mi),
        CALC_SIZE_MAX_CONTENT => measure_natural_width(b, mi),
        CALC_SIZE_FIT_CONTENT => fit(),
        CALC_SIZE_AUTO if shrinks => fit(),
        CALC_SIZE_AUTO | CALC_SIZE_STRETCH => avail,
        _ => 0.0,
    };
    non_negative(cs.resolve(basis, base))
}

fn used_width(b: BoxRef<'_>, pcw: f64, inherited: Option<StyleRef<'_>>) -> UsedWidth {
    let style = style_of(b);
    let wv = prop(style, PropId::Width);
    let mxw = prop(style, PropId::MaxWidth);
    let mnw = prop(style, PropId::MinWidth);
    let (m, p, bd) = (b.margin(), b.padding(), b.border());
    let horiz_extras = p.left + p.right + bd.left + bd.right;
    let horiz_total = horiz_extras + m.left + m.right;
    let mut explicit_width = false;
    let mut intrinsic_width = false;
    let mut flex_grow_filled = false;
    let parent = b.parent();
    let parent_flex_dir = parent.map_or(&b"row"[..], |p| flex_direction_of(style_of(p)).to_bytes());
    let parent_is_flex = parent.is_some_and(|p| style_is_flex_container(style_of(p)));
    let flex_row_item = parent_is_flex && matches!(parent_flex_dir, b"row" | b"row-reverse");
    let mut flex_col_item_stretch =
        parent_is_flex && matches!(parent_flex_dir, b"column" | b"column-reverse");
    if flex_col_item_stretch && let Some(parent) = parent {
        flex_col_item_stretch = flex_col_item_stretches(b, parent);
    }
    let mut pct_width_base = pcw;
    if flex_row_item && let Some(parent) = parent.filter(|p| p.content_width() > 0.0) {
        pct_width_base = parent.content_width();
    }
    let wkw = keyword_bytes(wv);
    let mut cw;
    if let Some(size) = b.take_flex_main() {
        cw = non_negative(size);
        explicit_width = true;
        flex_grow_filled = true;
    } else if flex_row_item && grow_of(b) > 0.0 {
        cw = non_negative(pcw - horiz_total);
        explicit_width = true;
        flex_grow_filled = true;
    } else if let Some(cs) = wv.and_then(|v| v.calc_size()) {
        cw = calc_size_width(
            b,
            cs,
            mi_style(inherited, b),
            pcw - horiz_total,
            pct_width_base,
        );
        explicit_width = true;
        intrinsic_width = !matches!(cs.basis, CALC_SIZE_ANY | CALC_SIZE_PERCENT);
    } else if wv.is_some_and(|v| matches!(v.kind(), Kind::Length | Kind::Calc)) {
        cw = length_resolve(wv, pct_width_base, 0.0);
        explicit_width = true;
    } else if matches!(
        wkw,
        Some(b"stretch" | b"-webkit-fill-available" | b"-moz-available")
    ) {
        cw = non_negative(pcw - horiz_total);
        explicit_width = true;
        intrinsic_width = true;
    } else if let Some(kw @ (b"max-content" | b"min-content" | b"fit-content")) = wkw {
        let mi = mi_style(inherited, b);
        let avail = non_negative(pcw - horiz_total);
        cw = match kw {
            b"min-content" => min_width_of(b, mi),
            b"max-content" => measure_natural_width(b, mi),
            _ => {
                let mn = min_width_of(b, mi);
                let mx = measure_natural_width(b, mi);
                let w = if mx < avail { mx } else { avail };
                if w < mn { mn } else { w }
            }
        };
        cw = non_negative(cw);
        explicit_width = true;
        intrinsic_width = true;
    } else if !flex_col_item_stretch && box_takes_iframe_default_width(b) {
        cw = 300.0;
        explicit_width = true;
        intrinsic_width = true;
    } else if box_iframe_ratio_fills_width(b) {
        cw = non_negative(pcw - horiz_total);
    } else if !flex_col_item_stretch && is_atomic_inline_container(display_of(style)) {
        let avail = non_negative(pcw - horiz_total);
        if height_keyword_stretches(wv) {
            cw = avail;
            explicit_width = true;
            intrinsic_width = true;
        } else {
            let mi = mi_style(inherited, b);
            let mut natural = measure_natural_width(b, mi);
            let input_width = text_input_intrinsic_width(b);
            if natural < input_width {
                natural = input_width;
            }
            cw = if natural < avail {
                natural
            } else {
                avail.max(min_width_of(b, mi).min(natural))
            };
        }
        cw = non_negative(cw);
    } else {
        cw = non_negative(pcw - horiz_total);
    }
    let border_box = keyword_bytes(prop(style, PropId::BoxSizing)) == Some(b"border-box");
    if border_box && explicit_width && !intrinsic_width && !flex_grow_filled {
        cw = non_negative(cw - horiz_extras);
    }
    let keyword_avail = pcw - horiz_total;
    let mut max_cw = match mxw.and_then(|v| v.calc_size()) {
        Some(cs) => calc_size_width(b, cs, mi_style(inherited, b), keyword_avail, pct_width_base),
        None => length_resolve(mxw, pct_width_base, -1.0),
    };
    if max_cw < 0.0
        && let Some(v) = mxw.filter(|v| v.kind() == Kind::Keyword)
    {
        max_cw =
            intrinsic_keyword_width(b, v.keyword_text(), mi_style(inherited, b), keyword_avail);
        if max_cw >= 0.0 && border_box {
            max_cw += horiz_extras;
        }
    }
    if max_cw >= 0.0 {
        if border_box {
            max_cw -= horiz_extras;
        }
        if max_cw >= 0.0 && cw > max_cw {
            cw = max_cw;
            explicit_width = true;
        }
    }
    let mut min_cw = match mnw.and_then(|v| v.calc_size()) {
        Some(cs) => calc_size_width(b, cs, mi_style(inherited, b), keyword_avail, pct_width_base),
        None => length_resolve(mnw, pct_width_base, -1.0),
    };
    if min_cw < 0.0
        && let Some(v) = mnw.filter(|v| v.kind() == Kind::Keyword)
    {
        min_cw =
            intrinsic_keyword_width(b, v.keyword_text(), mi_style(inherited, b), keyword_avail);
        if min_cw >= 0.0 && border_box {
            min_cw += horiz_extras;
        }
    }
    if min_cw >= 0.0 {
        if border_box {
            min_cw -= horiz_extras;
        }
        if min_cw >= 0.0 && cw < min_cw {
            cw = min_cw;
            explicit_width = true;
        }
    }
    UsedWidth {
        cw,
        explicit: explicit_width,
        border_box,
    }
}

fn resolve_auto_margins(b: BoxRef<'_>, pcw: f64, cw: f64) {
    let style = style_of(b);
    let ml_auto = length_is_auto(prop(style, PropId::MarginLeft));
    let mr_auto = length_is_auto(prop(style, PropId::MarginRight));
    let (mut m, p, bd) = (b.margin(), b.padding(), b.border());
    let horiz_extras = p.left + p.right + bd.left + bd.right;
    let available = non_negative(pcw - cw - horiz_extras);
    if ml_auto && mr_auto {
        m.left = available / 2.0;
        m.right = available / 2.0;
    } else if ml_auto {
        m.left = non_negative(available - m.right);
    } else if mr_auto {
        m.right = non_negative(available - m.left);
    } else {
        return;
    }
    b.set_margin(m);
}

fn layout_flex_or_grid(b: BoxRef<'_>, content: &ContentBox, pcw: f64, cursor_y: &mut f64) -> bool {
    if style_is_flex_container(style_of(b)) {
        let dir = flex_direction_of(style_of(b)).to_bytes();
        match dir {
            b"row" | b"row-reverse" => {
                let wrap = wraps(style_of(b));
                layout_flex_row(b, content, dir == b"row-reverse", wrap, pcw, cursor_y);
                return true;
            }
            b"column" | b"column-reverse" => {
                layout_flex_column(b, content, dir == b"column-reverse", pcw, cursor_y);
                return true;
            }
            _ => {}
        }
    }
    if style_is_grid_container(style_of(b))
        && GRID_NESTING.load(Ordering::Relaxed) < GRID_NESTING_MAX
    {
        GRID_NESTING.fetch_add(1, Ordering::Relaxed);
        layout_grid(b, content, cursor_y);
        GRID_NESTING.fetch_sub(1, Ordering::Relaxed);
        return true;
    }
    false
}

fn orthogonal_inline_size(b: BoxRef<'_>, border_box: bool) -> f64 {
    let (p, bd) = (b.padding(), b.border());
    let extras = p.top + p.bottom + bd.top + bd.bottom;
    let height = style_of(b)
        .and_then(|s| s.get(PropId::Height))
        .and_then(ValueRef::length)
        .filter(|(_, unit)| *unit == southstar_style::UNIT_PX)
        .map(|(v, _)| if border_box { v - extras } else { v });
    if let Some(height) = height {
        return height.max(1.0);
    }
    let available = (southstar_css::viewport().1 - extras).max(1.0);
    southstar_layout_geom::enter_orthogonal_flow();
    let max_content = southstar_layout::children(b)
        .map(|c| crate::ffi::measure_natural_width(c, style_of(b)))
        .fold(0.0, f64::max);
    southstar_layout_geom::leave_orthogonal_flow();
    if max_content > 0.0 {
        max_content.ceil().min(available)
    } else {
        available
    }
}

fn layout_orthogonal(
    b: BoxRef<'_>,
    rotation: u8,
    origin: (f64, f64),
    width: UsedWidth,
    child_inherited: Option<StyleRef<'_>>,
) {
    let inline_size = orthogonal_inline_size(b, width.border_box);
    let content = ContentBox {
        cw: inline_size,
        inner_x: origin.0,
        inner_y: origin.1,
        child_inherited,
    };
    let start = FlowStart {
        collapse_top_with_parent: false,
        collapse_bottom_with_parent: false,
    };
    let mut cursor_y = origin.1;
    southstar_layout_geom::enter_orthogonal_flow();
    layout_flow(b, &content, start, &mut cursor_y);
    southstar_layout_geom::leave_orthogonal_flow();
    let extent = (cursor_y - origin.1).max(0.0);
    if !width.explicit {
        b.set_content_width(extent);
    }
    b.set_content_height(inline_size);
    b.set_orthogonal(rotation);
}

pub fn layout_block(b: BoxRef<'_>, pcw: f64, inherited: Option<StyleRef<'_>>) {
    inline_runs_join_splits(b);
    edges_into_box(b, flex_row_item_basis(b, pcw));
    b.set_margin_top_through(0.0);
    let (p, bd) = (b.padding(), b.border());
    let vert_extras = p.top + p.bottom + bd.top + bd.bottom;
    let width = used_width(b, pcw, inherited);
    let cw = width.cw;
    b.set_content_width(cw);
    if width.explicit && !style_is_absolute_or_fixed(style_of(b)) {
        resolve_auto_margins(b, pcw, cw);
    }

    let (m, p, bd) = (b.margin(), b.padding(), b.border());
    let inner_x = b.x() + m.left + bd.left + p.left;
    let mut inner_y = b.y() + m.top + bd.top + p.top;
    let child_inherited = if b.style().is_null() {
        inherited
    } else {
        southstar_style::box_style(b)
    };
    let legend = rendered_legend(b);
    let mut legend_extra = 0.0;
    if let Some(legend) = legend {
        legend_extra = layout_rendered_legend(b, legend, cw, inner_x, child_inherited);
        inner_y += legend_extra;
        b.detach_child(legend);
        let sizing_extras = if width.border_box { vert_extras } else { 0.0 };
        set_content_block_size(b, pcw, sizing_extras, legend_extra);
    }
    let mut cursor_y = inner_y;
    let start = FlowStart {
        collapse_top_with_parent: b.padding().top == 0.0
            && b.border().top == 0.0
            && !box_establishes_bfc(b),
        collapse_bottom_with_parent: b.padding().bottom == 0.0
            && b.border().bottom == 0.0
            && b.parent().is_some()
            && !box_establishes_bfc(b)
            && block_height_is_auto(b, pcw),
    };

    if style_is_flex_container(style_of(b)) || style_is_grid_container(style_of(b)) {
        reorder_children_by_order(b);
    }

    let rotation = southstar_layout_geom::orthogonal_rotation(b);
    b.set_orthogonal(0);
    if rotation != 0
        && b.kind() == southstar_layout::BoxKind::Block
        && legend.is_none()
        && !style_is_flex_container(style_of(b))
    {
        layout_orthogonal(b, rotation, (inner_x, inner_y), width, child_inherited);
        return;
    }
    let content = ContentBox {
        cw,
        inner_x,
        inner_y,
        child_inherited,
    };
    if !layout_flex_or_grid(b, &content, pcw, &mut cursor_y) {
        inner_y = layout_flow(b, &content, start, &mut cursor_y);
    }

    if let Some(legend) = legend {
        b.prepend_child(legend);
    }
    finish_height(
        b,
        &HeightInput {
            pcw,
            inner_x,
            inner_y,
            cursor_y,
            legend_extra,
            border_box: width.border_box,
            vert_extras,
        },
    );
}
