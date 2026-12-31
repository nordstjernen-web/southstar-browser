//! Southstar — the byte counts, caps and bounds checks that keep WebGL calls inside their buffers.
//!
//! Copyright 2026 Andreas Røsdal
//! SPDX-License-Identifier: LicenseRef-NSL-1.0 OR GPL-3.0-or-later

use crate::consts::*;
use crate::ffi::gl;
use crate::tables::{WEBGL1, WEBGL2};

pub(crate) const MAX_ALLOC: usize = 1024 * 1024 * 1024;
pub(crate) const MAX_CONTEXTS: usize = 32;
pub(crate) const MAX_SHADER: usize = 4 * 1024 * 1024;

const INTEGER_PARAMETERS: &[&str] = &[
    "ACTIVE_TEXTURE",
    "ALPHA_BITS",
    "ARRAY_BUFFER_BINDING",
    "BLEND_DST_ALPHA",
    "BLEND_DST_RGB",
    "BLEND_EQUATION",
    "BLEND_EQUATION_ALPHA",
    "BLEND_SRC_ALPHA",
    "BLEND_SRC_RGB",
    "BLUE_BITS",
    "COLOR_WRITEMASK",
    "CULL_FACE_MODE",
    "CURRENT_PROGRAM",
    "DEPTH_BITS",
    "DEPTH_FUNC",
    "DEPTH_WRITEMASK",
    "ELEMENT_ARRAY_BUFFER_BINDING",
    "FRAMEBUFFER_BINDING",
    "FRONT_FACE",
    "GENERATE_MIPMAP_HINT",
    "GREEN_BITS",
    "IMPLEMENTATION_COLOR_READ_FORMAT",
    "IMPLEMENTATION_COLOR_READ_TYPE",
    "LINE_WIDTH",
    "MAX_COMBINED_TEXTURE_IMAGE_UNITS",
    "MAX_CUBE_MAP_TEXTURE_SIZE",
    "MAX_FRAGMENT_UNIFORM_VECTORS",
    "MAX_RENDERBUFFER_SIZE",
    "MAX_TEXTURE_IMAGE_UNITS",
    "MAX_TEXTURE_SIZE",
    "MAX_VARYING_VECTORS",
    "MAX_VERTEX_ATTRIBS",
    "MAX_VERTEX_TEXTURE_IMAGE_UNITS",
    "MAX_VERTEX_UNIFORM_VECTORS",
    "PACK_ALIGNMENT",
    "POLYGON_OFFSET_FACTOR",
    "POLYGON_OFFSET_FILL",
    "POLYGON_OFFSET_UNITS",
    "RED_BITS",
    "RENDERBUFFER_BINDING",
    "SAMPLES",
    "SAMPLE_ALPHA_TO_COVERAGE",
    "SAMPLE_BUFFERS",
    "SAMPLE_COVERAGE",
    "SAMPLE_COVERAGE_INVERT",
    "SAMPLE_COVERAGE_VALUE",
    "STENCIL_BACK_FAIL",
    "STENCIL_BACK_FUNC",
    "STENCIL_BACK_PASS_DEPTH_FAIL",
    "STENCIL_BACK_PASS_DEPTH_PASS",
    "STENCIL_BACK_REF",
    "STENCIL_BITS",
    "STENCIL_CLEAR_VALUE",
    "STENCIL_FAIL",
    "STENCIL_FUNC",
    "STENCIL_PASS_DEPTH_FAIL",
    "STENCIL_PASS_DEPTH_PASS",
    "STENCIL_REF",
    "SUBPIXEL_BITS",
    "TEXTURE_BINDING_2D",
    "TEXTURE_BINDING_CUBE_MAP",
    "UNPACK_ALIGNMENT",
];

const INTEGER_PARAMETERS_V2: &[&str] = &[
    "COPY_READ_BUFFER_BINDING",
    "COPY_WRITE_BUFFER_BINDING",
    "FRAGMENT_SHADER_DERIVATIVE_HINT",
    "MAX_3D_TEXTURE_SIZE",
    "MAX_ARRAY_TEXTURE_LAYERS",
    "MAX_COLOR_ATTACHMENTS",
    "MAX_COMBINED_FRAGMENT_UNIFORM_COMPONENTS",
    "MAX_COMBINED_UNIFORM_BLOCKS",
    "MAX_COMBINED_VERTEX_UNIFORM_COMPONENTS",
    "MAX_DRAW_BUFFERS",
    "MAX_ELEMENTS_INDICES",
    "MAX_ELEMENTS_VERTICES",
    "MAX_ELEMENT_INDEX",
    "MAX_FRAGMENT_INPUT_COMPONENTS",
    "MAX_FRAGMENT_UNIFORM_BLOCKS",
    "MAX_FRAGMENT_UNIFORM_COMPONENTS",
    "MAX_PROGRAM_TEXEL_OFFSET",
    "MAX_SAMPLES",
    "MAX_SERVER_WAIT_TIMEOUT",
    "MAX_TEXTURE_LOD_BIAS",
    "MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS",
    "MAX_TRANSFORM_FEEDBACK_SEPARATE_ATTRIBS",
    "MAX_TRANSFORM_FEEDBACK_SEPARATE_COMPONENTS",
    "MAX_UNIFORM_BLOCK_SIZE",
    "MAX_UNIFORM_BUFFER_BINDINGS",
    "MAX_VARYING_COMPONENTS",
    "MAX_VERTEX_OUTPUT_COMPONENTS",
    "MAX_VERTEX_UNIFORM_BLOCKS",
    "MAX_VERTEX_UNIFORM_COMPONENTS",
    "MIN_PROGRAM_TEXEL_OFFSET",
    "PACK_ROW_LENGTH",
    "PACK_SKIP_PIXELS",
    "PACK_SKIP_ROWS",
    "PIXEL_PACK_BUFFER_BINDING",
    "PIXEL_UNPACK_BUFFER_BINDING",
    "RASTERIZER_DISCARD",
    "READ_BUFFER",
    "READ_FRAMEBUFFER_BINDING",
    "SAMPLER_BINDING",
    "TEXTURE_BINDING_2D_ARRAY",
    "TEXTURE_BINDING_3D",
    "TRANSFORM_FEEDBACK_ACTIVE",
    "TRANSFORM_FEEDBACK_BINDING",
    "TRANSFORM_FEEDBACK_BUFFER_BINDING",
    "TRANSFORM_FEEDBACK_PAUSED",
    "UNIFORM_BUFFER_BINDING",
    "UNIFORM_BUFFER_OFFSET_ALIGNMENT",
    "UNPACK_IMAGE_HEIGHT",
    "UNPACK_ROW_LENGTH",
    "UNPACK_SKIP_IMAGES",
    "UNPACK_SKIP_PIXELS",
    "UNPACK_SKIP_ROWS",
    "VERTEX_ARRAY_BINDING",
    "DRAW_BUFFER0",
    "DRAW_BUFFER1",
    "DRAW_BUFFER2",
    "DRAW_BUFFER3",
    "DRAW_BUFFER4",
    "DRAW_BUFFER5",
    "DRAW_BUFFER6",
    "DRAW_BUFFER7",
    "DRAW_BUFFER8",
    "DRAW_BUFFER9",
    "DRAW_BUFFER10",
    "DRAW_BUFFER11",
    "DRAW_BUFFER12",
    "DRAW_BUFFER13",
    "DRAW_BUFFER14",
    "DRAW_BUFFER15",
];

fn names_parameter(table: &[(&str, i64)], known: &[&str], pname: u32) -> bool {
    table
        .iter()
        .any(|&(name, value)| value == i64::from(pname) && known.contains(&name))
}

pub(crate) fn is_integer_parameter(pname: u32, v2: bool) -> bool {
    pname == MAX_TEXTURE_MAX_ANISOTROPY_EXT as u32
        || names_parameter(WEBGL1, INTEGER_PARAMETERS, pname)
        || (v2 && names_parameter(WEBGL2, INTEGER_PARAMETERS_V2, pname))
}

pub(crate) fn components(format: u32) -> usize {
    match format {
        RED | RED_INTEGER | ALPHA | LUMINANCE | DEPTH_COMPONENT => 1,
        RG | RG_INTEGER | LUMINANCE_ALPHA | DEPTH_STENCIL => 2,
        RGB | RGB_INTEGER | SRGB_EXT => 3,
        _ => 4,
    }
}

fn type_bytes(kind: u32) -> usize {
    match kind {
        BYTE | UNSIGNED_BYTE => 1,
        SHORT | UNSIGNED_SHORT | HALF_FLOAT | HALF_FLOAT_OES => 2,
        _ => 4,
    }
}

pub(crate) fn pixel_bytes(format: u32, kind: u32) -> usize {
    match kind {
        UNSIGNED_SHORT_5_6_5 | UNSIGNED_SHORT_4_4_4_4 | UNSIGNED_SHORT_5_5_5_1 => 2,
        UNSIGNED_INT_2_10_10_10_REV
        | UNSIGNED_INT_10F_11F_11F_REV
        | UNSIGNED_INT_5_9_9_9_REV
        | UNSIGNED_INT_24_8 => 4,
        FLOAT_32_UNSIGNED_INT_24_8_REV => 8,
        _ => components(format) * type_bytes(kind),
    }
}

struct Store {
    align: usize,
    row_length: usize,
    skip_rows: usize,
    skip_pixels: usize,
    image_height: usize,
    skip_images: usize,
}

fn store(extended: bool, pack: bool, volume: bool) -> Store {
    let read = |pname: u32| gl::get_integer(pname).max(0) as usize;
    let mut s = Store {
        align: gl::get_integer(if pack {
            PACK_ALIGNMENT
        } else {
            UNPACK_ALIGNMENT
        })
        .max(1) as usize,
        row_length: 0,
        skip_rows: 0,
        skip_pixels: 0,
        image_height: 0,
        skip_images: 0,
    };
    if extended {
        s.row_length = read(if pack {
            PACK_ROW_LENGTH
        } else {
            UNPACK_ROW_LENGTH
        });
        s.skip_rows = read(if pack {
            PACK_SKIP_ROWS
        } else {
            UNPACK_SKIP_ROWS
        });
        s.skip_pixels = read(if pack {
            PACK_SKIP_PIXELS
        } else {
            UNPACK_SKIP_PIXELS
        });
        if !pack && volume {
            s.image_height = read(UNPACK_IMAGE_HEIGHT);
            s.skip_images = read(UNPACK_SKIP_IMAGES);
        }
    }
    s
}

pub(crate) fn transfer_bytes(
    version: i32,
    size: (i32, i32, i32),
    format: u32,
    kind: u32,
    pack: bool,
) -> usize {
    let (w, h, depth) = size;
    if w <= 0 || h <= 0 || depth <= 0 {
        return 0;
    }
    let pix = pixel_bytes(format, kind);
    let s = store(version >= 2, pack, true);
    transfer_span(&s, (w as usize, h as usize, depth as usize), pix).unwrap_or(usize::MAX)
}

pub(crate) fn gl_transfer_bytes(
    size: (i32, i32, i32),
    pixel: (u32, u32),
    pack: bool,
    volume: bool,
) -> usize {
    let (w, h, depth) = size;
    if w <= 0 || h <= 0 || depth <= 0 {
        return 0;
    }
    let pix = pixel_bytes(pixel.0, pixel.1);
    let extended = gl::is_desktop_gl() || gl::gl_version() >= 30;
    let s = store(extended, pack, volume);
    transfer_span(&s, (w as usize, h as usize, depth as usize), pix).unwrap_or(usize::MAX)
}

fn transfer_span(s: &Store, size: (usize, usize, usize), pix: usize) -> Option<usize> {
    let (w, h, depth) = size;
    let mut row = pix.checked_mul(if s.row_length > 0 { s.row_length } else { w })?;
    let rem = row % s.align;
    if rem != 0 {
        row += s.align - rem;
    }
    let image_height = if s.image_height > 0 {
        s.image_height
    } else {
        h
    };
    let full_rows = s
        .skip_images
        .checked_add(depth - 1)?
        .checked_mul(image_height)?
        .checked_add(s.skip_rows)?
        .checked_add(h - 1)?;
    let last = s.skip_pixels.checked_add(w)?.checked_mul(pix)?;
    row.checked_mul(full_rows)?.checked_add(last)
}

pub(crate) fn flip_safe(
    flip_y: bool,
    size: (i32, i32),
    format: u32,
    kind: u32,
    need: usize,
    len: usize,
) -> bool {
    if !flip_y || kind != UNSIGNED_BYTE {
        return false;
    }
    let (w, h) = size;
    if w <= 0 || h <= 0 {
        return false;
    }
    let tight = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(components(format)));
    tight == Some(need) && need <= len
}

pub(crate) fn flip_rows(src: &[u8], size: (i32, i32), bpp: usize) -> Vec<u8> {
    let row = size.0 as usize * bpp;
    let h = size.1 as usize;
    let mut out = Vec::with_capacity(row * h);
    for y in (0..h).rev() {
        out.extend_from_slice(&src[y * row..(y + 1) * row]);
    }
    out
}

pub(crate) fn attr_elem_bytes(kind: u32, size: i32) -> u64 {
    if kind == INT_2_10_10_10_REV || kind == UNSIGNED_INT_2_10_10_10_REV {
        return 4;
    }
    let comp = match kind {
        BYTE | UNSIGNED_BYTE => 1,
        SHORT | UNSIGNED_SHORT | HALF_FLOAT => 2,
        FLOAT | INT | UNSIGNED_INT | FIXED => 4,
        _ => return 0,
    };
    if !(1..=4).contains(&size) {
        return 0;
    }
    comp * size as u64
}

fn attr_type_cols(kind: u32) -> i32 {
    match kind {
        FLOAT_MAT2 | FLOAT_MAT2X3 | FLOAT_MAT2X4 => 2,
        FLOAT_MAT3 | FLOAT_MAT3X2 | FLOAT_MAT3X4 => 3,
        FLOAT_MAT4 | FLOAT_MAT4X2 | FLOAT_MAT4X3 => 4,
        _ => 1,
    }
}

pub(crate) fn current_program_linked() -> bool {
    let program = gl::get_integer(CURRENT_PROGRAM);
    program > 0 && gl::get_programiv(program as u32, LINK_STATUS) != 0
}

fn shader_language_input(name: &[u8]) -> bool {
    matches!(name, b"gl_VertexID" | b"gl_InstanceID")
}

pub(crate) fn program_attrib_mask() -> Option<u64> {
    let program = gl::get_integer(CURRENT_PROGRAM);
    if program <= 0 {
        return Some(0);
    }
    let program = program as u32;
    let count = gl::get_programiv(program, ACTIVE_ATTRIBUTES);
    if count <= 0 {
        return Some(0);
    }
    let mut max = gl::get_programiv(program, ACTIVE_ATTRIBUTE_MAX_LENGTH);
    if max <= 0 {
        max = 64;
    }
    let mut mask = 0u64;
    for i in 0..count {
        let active = gl::active_variable(gl::ActiveKind::Attrib, program, i as u32, max);
        if active.name.starts_with(b"gl_") {
            if shader_language_input(&active.name) {
                continue;
            }
            return None;
        }
        let loc = gl::get_attrib_location(program, &active.name);
        if loc < 0 {
            continue;
        }
        let slots = attr_type_cols(active.kind) * if active.size > 0 { active.size } else { 1 };
        for s in 0..slots {
            let l = loc + s;
            if (0..64).contains(&l) {
                mask |= 1u64 << l;
            }
        }
    }
    Some(mask)
}

pub(crate) fn buffer_usage_ok(version: i32, usage: u32) -> bool {
    match usage {
        STREAM_DRAW | STATIC_DRAW | DYNAMIC_DRAW => true,
        STREAM_READ | STREAM_COPY | STATIC_READ | STATIC_COPY | DYNAMIC_READ | DYNAMIC_COPY => {
            version >= 2
        }
        _ => false,
    }
}

pub(crate) fn pixel_store_ok(version: i32, pname: u32) -> bool {
    match pname {
        PACK_ALIGNMENT | UNPACK_ALIGNMENT => true,
        PACK_ROW_LENGTH | PACK_SKIP_ROWS | PACK_SKIP_PIXELS | UNPACK_ROW_LENGTH
        | UNPACK_SKIP_ROWS | UNPACK_SKIP_PIXELS | UNPACK_SKIP_IMAGES | UNPACK_IMAGE_HEIGHT => {
            version >= 2
        }
        _ => false,
    }
}

pub(crate) fn index_bytes(kind: u32) -> usize {
    match kind {
        UNSIGNED_BYTE => 1,
        UNSIGNED_SHORT => 2,
        UNSIGNED_INT => 4,
        _ => 0,
    }
}

pub(crate) fn elem_max_index(
    data: &[u8],
    offset: usize,
    count: usize,
    isz: usize,
    skip_restart: bool,
) -> Option<u64> {
    if count == 0 || isz == 0 {
        return None;
    }
    let span = count.checked_mul(isz)?.checked_add(offset)?;
    if span > data.len() {
        return None;
    }
    let restart: u64 = match isz {
        1 => 0xFF,
        2 => 0xFFFF,
        _ => 0xFFFF_FFFF,
    };
    let indices = &data[offset..span];
    let max = indices
        .chunks_exact(isz)
        .map(|c| match isz {
            1 => u64::from(c[0]),
            2 => u64::from(u16::from_ne_bytes([c[0], c[1]])),
            _ => u64::from(u32::from_ne_bytes([c[0], c[1], c[2], c[3]])),
        })
        .filter(|&v| !(skip_restart && v == restart))
        .max();
    Some(max.unwrap_or(0))
}

pub(crate) fn param_cap(pname: u32) -> i32 {
    match pname {
        MAX_TEXTURE_SIZE | MAX_CUBE_MAP_TEXTURE_SIZE | MAX_RENDERBUFFER_SIZE => 16384,
        MAX_VERTEX_ATTRIBS => 16,
        MAX_VERTEX_UNIFORM_VECTORS => 1024,
        MAX_VARYING_VECTORS => 30,
        MAX_FRAGMENT_UNIFORM_VECTORS => 1024,
        MAX_VERTEX_TEXTURE_IMAGE_UNITS | MAX_TEXTURE_IMAGE_UNITS => 16,
        MAX_COMBINED_TEXTURE_IMAGE_UNITS => 32,
        MAX_3D_TEXTURE_SIZE | MAX_ARRAY_TEXTURE_LAYERS => 2048,
        MAX_DRAW_BUFFERS | MAX_COLOR_ATTACHMENTS => 8,
        MAX_SAMPLES => 4,
        MAX_VERTEX_UNIFORM_COMPONENTS | MAX_FRAGMENT_UNIFORM_COMPONENTS => 4096,
        MAX_VERTEX_OUTPUT_COMPONENTS => 64,
        MAX_FRAGMENT_INPUT_COMPONENTS | MAX_VARYING_COMPONENTS => 120,
        MAX_VERTEX_UNIFORM_BLOCKS | MAX_FRAGMENT_UNIFORM_BLOCKS => 12,
        MAX_COMBINED_UNIFORM_BLOCKS | MAX_UNIFORM_BUFFER_BINDINGS => 24,
        MAX_UNIFORM_BLOCK_SIZE => 16384,
        _ => 0,
    }
}

pub(crate) fn buffer_target_ok(version: i32, target: u32) -> bool {
    match target {
        ARRAY_BUFFER | ELEMENT_ARRAY_BUFFER => true,
        COPY_READ_BUFFER
        | COPY_WRITE_BUFFER
        | PIXEL_PACK_BUFFER
        | PIXEL_UNPACK_BUFFER
        | TRANSFORM_FEEDBACK_BUFFER
        | UNIFORM_BUFFER => version >= 2,
        _ => false,
    }
}

pub(crate) fn range_ok(offset: i32, size: i32, buffer_size: usize) -> bool {
    offset >= 0
        && size >= 0
        && (offset as u64)
            .checked_add(size as u64)
            .is_some_and(|end| end <= buffer_size as u64)
}

pub(crate) fn transfer_buffer_bound(version: i32, binding: u32) -> bool {
    version >= 2 && gl::get_integer(binding) != 0
}

pub(crate) fn uniform_blocks_bound(buffer_size: impl Fn(u32) -> usize) -> bool {
    let program = gl::get_integer(CURRENT_PROGRAM);
    if program <= 0 {
        return true;
    }
    let program = program as u32;
    let blocks = gl::get_programiv(program, ACTIVE_UNIFORM_BLOCKS).clamp(0, 64) as u32;
    (0..blocks).all(|block| {
        let mut binding = [0i32; 16];
        let mut need = [0i32; 16];
        gl::get_active_uniform_block(program, block, UNIFORM_BLOCK_BINDING, &mut binding);
        gl::get_active_uniform_block(program, block, UNIFORM_BLOCK_DATA_SIZE, &mut need);
        let binding = binding[0].max(0) as u32;
        let buffer = gl::get_integer_indexed(UNIFORM_BUFFER_BINDING, binding);
        if buffer <= 0 {
            return false;
        }
        let total = buffer_size(buffer as u32) as u64;
        let start = gl::get_integer64_indexed(UNIFORM_BUFFER_START, binding).max(0) as u64;
        let size = gl::get_integer64_indexed(UNIFORM_BUFFER_SIZE, binding).max(0) as u64;
        let available = if size == 0 {
            total.saturating_sub(start)
        } else if start.saturating_add(size) <= total {
            size
        } else {
            0
        };
        start <= total && available >= need[0].max(0) as u64
    })
}

pub(crate) fn buffer_binding_query(target: u32) -> u32 {
    match target {
        ARRAY_BUFFER => ARRAY_BUFFER_BINDING,
        ELEMENT_ARRAY_BUFFER => ELEMENT_ARRAY_BUFFER_BINDING,
        COPY_READ_BUFFER => COPY_READ_BUFFER,
        COPY_WRITE_BUFFER => COPY_WRITE_BUFFER,
        PIXEL_PACK_BUFFER => PIXEL_PACK_BUFFER_BINDING,
        PIXEL_UNPACK_BUFFER => PIXEL_UNPACK_BUFFER_BINDING,
        TRANSFORM_FEEDBACK_BUFFER => TRANSFORM_FEEDBACK_BUFFER_BINDING,
        UNIFORM_BUFFER => UNIFORM_BUFFER_BINDING,
        _ => 0,
    }
}

pub(crate) fn bound_buffer(target: u32) -> u32 {
    let query = buffer_binding_query(target);
    if query == 0 {
        return 0;
    }
    gl::get_integer(query).max(0) as u32
}
