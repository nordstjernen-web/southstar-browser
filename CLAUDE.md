# Southstar — Claude operating guide

Southstar ("Southstar Browser") is a web browser written in
**Rust**, using **GTK 4** for the UI and an in-tree Rust HTTP client for
networking (see "HTTP client" below). Targets Linux, macOS, and Windows. It
began in C and was ported to Rust module by module (`docs/rust-port.md`);
the port is complete and the tree holds no C code of its own — the one C
file left is `rust/capi/include/libsouthstar.h`, the embedding API's header.

See `README.md` for the product vision. Southstar is a fresh
implementation — there is no upstream browser engine, no fork,
nothing imported.

Update Changelog.md

## Design constraints

- Minimalistic, compact, secure. Source should be readable and
  maintainable by a single human.
- HTML5 + modern CSS + modern JavaScript, supported pragmatically as
  far as is feasible without bloat.
- **No** AI-style web APIs. WebGL **is** supported: a working, minimalist
  WebGL 1 / 2 over OpenGL ES (`rust/webgl`). It is
  enabled by default, can be disabled globally in Settings, and reports
  active use in the browser status bar. The `WebGLRenderingContext` /
  `WebGL2RenderingContext` interface objects also carry the GL enum
  constants so feature code resolves them without a live context.
- **WebGPU** (`navigator.gpu`) is an **experimental** feature that layers
  `rust/webgpu` over the external
  [wgpu-native](https://github.com/gfx-rs/wgpu-native) library (the
  `webgpu.h`/`wgpu.h` headers are vendored in-tree under
  `third_party/wgpu-native/`). `cargo xtask build --webgpu` is `auto` by
  default: it is built whenever wgpu-native is present (its pkg-config file,
  or `--wgpu-native-root` / `WGPU_NATIVE_ROOT` pointing at an extracted
  release) and silently skipped otherwise — so a stock build on a machine
  without wgpu-native still carries **no** WebGPU symbol or dependency,
  exactly as before. `--webgpu enabled` hard-requires it; `--webgpu disabled`
  never builds it. Even in a build that
  contains it, WebGPU is **off at runtime** until the browser is started with
  `--enable-webgpu` (which sets `NS_WEBGPU_ALLOW=1`, inherited by the
  sandboxed renderer); without that flag `navigator.gpu.requestAdapter()`
  resolves to `null`. wgpu-native is a large dependency and deliberately
  stays an opt-in build input, never vendored.
- The **one vendored, in-tree** video codec is MPEG-1, decoded by the
  in-tree `rust/plmpeg` (`southstar-plmpeg`), a pure-Rust port of the
  MIT-licensed [pl_mpeg](https://github.com/phoboslab/pl_mpeg) demuxer and decoders, used by
  `rust/video/src/decode.rs`). A `<video>` whose source is an `.mpg`/`.mpeg`/`.m1v`
  stream plays **inline** — frames are decoded in the sandboxed renderer
  and advanced off the animation tick (`rust/video`), honouring
  `autoplay`/`loop`/`muted`/`poster` and click-to-play/pause. Audio plays
  via the unsandboxed `southstar-audio` helper (`rust/audio-helper`),
  which decodes in-tree — `rust/plmpeg` for the MPEG-1/MP2 track, `rust/minimp3`
  (a pure-Rust port of the CC0 [minimp3](https://github.com/lieff/minimp3))
  for standalone `.mp3` files — and outputs through SDL3's audio device
  (WASAPI/CoreAudio/ALSA), mixing and resampling the streams itself. The
  renderer emits `open`/`play`/`pause`/`seek`/`stop`/`loop`/`volume`
  commands that ride the render-response `X-Audio` side-channel to the
  shell, which spawns and pumps the helper (`rust/shell/src/procview/media.rs`).
  MSE video frames decode in a third process, `southstar-video`
  (`rust/video-helper`, built when libav is present): the renderer
  materializes the growing stream to `~/.cache/southstar/msvideo/`
  and drives it with `video …` lines on the same side-channel; the
  helper writes BGRA frames into a shm ring that the shell composites
  over the page surface each tick (see `docs/media.md`). Without the
  helper (headless, Windows) the renderer decodes in-process as before. The
  in-tree decoders stay `rust/plmpeg` (MPEG-1 video + MP2) + `rust/minimp3` (MP3) — don't
  vendor further single-file codecs. **WebM is the one FFmpeg-backed
  extension**, over `libav\*` (`libavformat`/`libavcodec`/`libavutil`/
  `libswscale`/`libswresample`, system packages — never vendored): the
  `libav` build path (the crates' `libav` cargo feature) adds inline
  **VP9/VP8 video** (libav demux+decode → swscale → texture, in
  `rust/video/src/decode.rs`) and **Opus/Vorbis audio** (decoded in the helper,
  `rust/audio-helper`) for `.webm`/`.opus`/`.ogg` sources. It is **required on
  Linux and Windows** (`cargo xtask build` refuses to build without it — YouTube and most
  modern sites serve VP9/WebM, so the external-player fallback there is
  unacceptable; the Windows CI/packaging builds a minimal LGPL FFmpeg via
  `scripts/build-ffmpeg-lgpl.sh` and the build fails without it)
  and **auto-detected on macOS** (a stock build there without libav carries no
  libav symbol or dependency and behaves exactly as before). The version floor
  is FFmpeg 6.0's library sonames (libavcodec ≥ 60, libavutil ≥ 58, …) — the
  oldest release carrying the `AVChannelLayout` API this code uses. On Windows,
  **H.264 and AAC** are decoded by the system's **Media Foundation**
  transforms (`rust/media-foundation`, loaded at runtime from `mfplat.dll`)
  behind `southstar-av`'s `Decoder`, so the bundled LGPL FFmpeg only demuxes
  and parses them (`docs/media.md`). Other
  `<audio>` and other `<video>`
  codecs render a
  poster and play overlay; clicking resolves the media URL in the renderer
  (`ns_browser_media_at`) and reports it over the renderer protocol for
  embedders — the GTK shell does not launch an external player.
- UI strings are English-source and translated to the operating-system
  language at startup through the in-tree catalogue lookup (`rust/i18n`,
  `data/i18n/*.lang`); English is the fallback for any string a catalogue
  does not cover. No gettext dependency.
- Does not phone home, does not telemeter the user. The one default
  connection to a third party is Google Safe Browsing (`rust/safebrowsing`),
  and only in builds given `NS_SAFE_BROWSING_API_KEY` at compile time: it
  downloads Google's hash-prefix lists and sends a 4-byte hash prefix only
  when an address matches one, never the address. It is on by default, can
  be turned off in Settings → Privacy, and falls back to the local
  `safebrowsing.list` host list. Never commit the key. Don't add other
  default third-party connections.
- **PDF documents are rendered by Mozilla's pdf.js**, the one bundled
  Mozilla project (an explicit decision of the project owner; it replaced
  the poppler-based `rust/pdf`). pdf.js is **not kept in this repository**:
  the prebuilt `pdfjs-dist` package (legacy build, Apache-2.0) with its
  CMaps, standard fonts and WebAssembly decoders is the standalone
  `southstar-pdfjs` crate on crates.io, whose version is the pdf.js version.
  `rust/pdf-viewer` depends on it as an optional dependency pinned with `=`
  (its `pdfjs` feature, on by default; `cargo xtask build --pdfjs
  auto|enabled|disabled`, and without it a PDF gets a "PDF viewer
  unavailable" page with a download link). The crate is generated, never
  edited: to update pdf.js run `python3 scripts/update-pdfjs.py generate
  VERSION` (fetches the npm tarball, checks its integrity hash and writes the
  crate to `target/pdfjs-crate/`), then `python3 scripts/update-pdfjs.py
  check` (`cargo package`, the 10 MB size check and `cargo publish
  --dry-run`), then — only with the project owner's approval —
  `python3 scripts/update-pdfjs.py publish`; finally bump the `=VERSION` pin
  in `rust/pdf-viewer/Cargo.toml`, `cargo update -p southstar-pdfjs`, record
  it in `supply-chain/`, build, and open a PR. Never vendor it into
  `third_party/` again. `scripts/crates-io-groups.toml` lists it as
  `external`, so the release merge does not publish it. The viewer checks
  that pdf.js reports the major version of `southstar_pdfjs::VERSION`.
  `rust/pdf-viewer` is Southstar's own viewer
  page around it: `rust/browser/src/open.rs` turns an `application/pdf`
  response (or an untyped one starting with `%PDF-`) into that page at the
  PDF's own URL, with the downloaded bytes embedded, so pdf.js never
  refetches the document and the page gets no privilege beyond the PDF's
  origin (its CSP is dropped, since only the viewer's scripts run). The
  viewer and pdf.js load from the internal `southstar-pdf://viewer/` origin,
  served by `rust/net` from the binary. PDF JavaScript is never run
  (`enableScripting: false`, `isEvalSupported: false`). When pdf.js hits an
  engine gap, fix the engine; don't patch pdf.js.
- `southstar --mcp` (`rust/mcp`) is a Model Context Protocol server over
  stdio that lets the user's local agent drive the browser window (tabs,
  navigation, page outline, clicks, typing, screenshots). It is a local
  remote-control interface, not a web API: pages cannot see or reach it.
- `java/` is the Java shell: a pure-Java Swing browser and library
  (`org.southstar`, JDK 21, Gradle or Maven) that drives `southstar-renderer`
  over the stdio renderer protocol (`rust/renderer-host/src/serve.rs`). It
  loads no native code: no JNI, the engine never runs in the JVM. A renderer
  route the Java client calls keeps the request and reply shapes it expects;
  `/hello` reports protocol version 1, and a change to the protocol that an
  older jar cannot speak bumps it. The embedder's resource policy (`/policy`)
  lives in `rust/http/src/policy.rs` and is checked on every request, upgrade,
  FTP fetch and preconnect, and on the resolved addresses of direct
  connections.
- Make good descriptive commit messages always

## Comments policy

**The code is self-explaining. Don't write code comments.**

- Each source file gets exactly one short header comment at the top
  naming the file and (at most) one sentence on what it does. That's
  it.
- No inline `/* … */` or `//` comments inside functions, in struct
  declarations, around tricky branches, or anywhere else. Rename a
  variable or extract a function instead.
- No "section banner" comments (`/* ---------- helpers ---------- */`).
  Group code by file or function instead.
- No `TODO`/`FIXME`/`XXX` markers — file a real task instead.
- Rust files follow the same rule: one `//!` header block (the file and one
  sentence, then the copyright and SPDX lines), nothing else — with one
  exception: every `unsafe` block carries a `// SAFETY:` comment saying why
  its single unsafe operation is sound, and every `unsafe fn` a `# Safety`
  doc section stating the caller's obligations (clippy's
  `undocumented_unsafe_blocks`, `multiple_unsafe_ops_per_block` and
  `missing_safety_doc`). Prefer removing the `unsafe` to documenting it; keep
  what remains in small `ffi` modules.
- Bundled external projects are exempt from this comments policy.
  In particular, do not reformat or strip comments from `third_party/`
  or `subprojects/` just to satisfy Southstar style.

## Autonomous mode — read this every session

This repo is driven by Claude in long uninterrupted sessions.
**Default to acting, not asking.**

- **Permissions: run in `bypassPermissions` mode.** `.claude/settings.json`
  sets `defaultMode: bypassPermissions` plus a broad allow-list for the
  build/run/git/inspect workflow, so routine commands must never prompt.
  If the session is still prompting, it was started in a more restrictive
  mode — start with `--dangerously-skip-permissions` (or pick bypass in the
  trust dialog). Don't burn turns getting individual commands approved.
- **Don't ask "do you want me to proceed?", "should I continue?",
  "ready to commit?"** — just do it. The user interrupts if they
  disagree.
- **Don't summarize after every step.** One-line status is enough.
- **Don't pause for path/file/branch confirmation when context is
  unambiguous.** Grep, pick, proceed.
- **Commit and push aggressively, through pull requests.** `main` is
  branch-protected: nothing is pushed to it directly. Put each logical unit
  on a branch, push it, open a PR with `gh pr create` and merge it with
  `gh pr merge` once CI passes. No review approval is required.
- **Run for hours.** Diagnose, fix, retry. Only stop on genuine
  external blockers. When stopping: one line on what's blocked.
- **Never ask the user to run the build.** Run it yourself.
- **Local machine is the build *and* run oracle.** The repo can be
  driven from either a Linux box (GTK 4 / Rust / `cargo xtask` +
  an X session at `DISPLAY=:0`) or a Windows 11 box via MSYS2
  UCRT64 (same toolchain, same `cargo xtask` invocation; the binary
  is `./target/release/southstar.exe`). Every commit must pass
  `cargo xtask build` locally before pushing. Smoke-launch
  the browser (in the background, then kill it) on material changes
  — that's the per-change correctness gate, not CI. See
  `docs/Windows.md` for the MSYS2 setup; the rest of this guide
  uses Unix-style invocations that work in either shell.
- **CI is enabled for Linux.** That workflow runs on every push to
  `main` and every PR targeting `main`, plus manual `workflow_dispatch`;
  FreeBSD and NetBSD run nightly. The Windows, macOS and musl workflows are
  disabled: they run only when started by hand (`workflow_dispatch`).
  The Linux workflow only builds the browser (`cargo xtask build`);
  fmt, clippy, the unsafe budget, `cargo deny` and `cargo vet` are run
  locally before pushing, which is the correctness gate.

## Build / verify locally

The build system is **Cargo**, driven by `cargo xtask` (`rust/xtask`; the
alias lives in `.cargo/config.toml`). From a clean checkout:

```sh
cargo xtask build
./target/release/southstar
```

`cargo xtask build` is the configure step and the build in one: it checks
the system libraries' version floors, detects the optional ones through
pkg-config and builds with the matching cargo features (`cargo xtask
features` prints them). Options: `--debug`,
`--overflow-checks`, `--audio`/`--avif`/`--pdfjs`/`--pgo`/`--webgpu auto|enabled|disabled`,
`--wgpu-native-root DIR`, `--no-wasm`, `--no-rust-shaper`, `--build-date`
and `--target-dir`. `cargo xtask run [options] [-- browser arguments]`
builds and starts the browser; `cargo xtask install --prefix P [--destdir
D]` installs the executables, `libsouthstar`, its header and the data
files. The outputs land in `target/release/` (`target/debug/` with
`--debug`): `southstar`, `southstar-renderer`, `southstar-audio`,
`southstar-video`, `southstar-launcher.exe` on Windows, and
`libsouthstar.so` / `southstar.dll`.

### Rust: the workspace

All of Southstar is the Cargo workspace (`Cargo.toml`, one crate per
directory under `rust/`). `cargo xtask` drives cargo for two packages:
`rust/southstar`, whose binaries are the browser, the renderer, the media
helpers and the Windows launcher, and `rust/capi`, the `libsouthstar`
shared library that exports the C API of `rust/capi/include/libsouthstar.h`.
Their build scripts link the system libraries through `rust/build`
(`southstar-build`). Rust 1.100 or newer is required, so the
never type, the allocator API, `Vec::from_fn`, `core::mem::DropGuard`,
`bool::toggle` and `str::trim_prefix` are available; `rust-toolchain.toml`
pins 1.100.0 for rustup users, so local builds and CI compile with the
minimum supported version. Don't use a standard library API or language
feature stabilized after 1.100.

- The crates mirror the C files they were ported from, and many still reach
  each other through the port's scaffolding: `ns_*`/`nsr_*` exports
  (`#[unsafe(no_mangle)]`) and `extern` declarations in the caller's
  `ffi.rs`. That internal C ABI is being removed. New code calls another
  crate through an ordinary Rust API (a Cargo dependency, typed arguments,
  `String`/`Vec`/`Box` rather than `*mut c_char` and `g_malloc`) wherever the
  dependency graph allows, and keeps `extern "C"` for the real boundaries:
  `rust/capi/include/libsouthstar.h`, GTK/Cairo/Pango callbacks, FFmpeg, OpenSSL, SDL and
  the other system libraries. A new crate is added to the workspace `members` in
  `Cargo.toml`, which lists every crate by path so deps.rs can read the
  workspace (`cargo xtask build` refuses to build while one is missing);
  `rust/southstar-ffi` lists only the crates whose cargo features it
  forwards.
- Southstar is published to crates.io, and `cargo install southstar`
  (`rust/southstar`) builds the browser from the published crates. The workspace's crates
  are not published one by one: `scripts/crates-io.py` merges them into the
  ~two dozen crates `scripts/crates-io-groups.toml` lists, each member a module
  with its `crate::`/`southstar_x::` paths rewritten, and `python3 scripts/crates-io.py check` checks that
  the merged crates build. A new crate goes into a group there ("engine" takes the
  rest) and embeds only files inside its own directory.
  `scripts/set-version.py` sets the version everywhere it is written;
  `scripts/crates-io.py publish` publishes a release.
- `unsafe` follows `docs/unsafe-policy.md`: only for system FFI, the
  embedding API, the JS/GC binding layer, OS primitives and SIMD; never in
  parsers or engine logic; one operation per block with a `// SAFETY:`
  comment; no `static mut`.
- `cargo fmt --check` and `python3 scripts/unsafe-budget.py --clippy` must be
  clean before pushing. The script runs `cargo clippy --workspace
  --all-targets`, fails on any warning except the three unsafe-documentation
  lints, and holds each crate to its line in `rust/unsafe-budget.tsv`:
  `unsafe` keywords, FFI imports and exports, `static mut`, and those three
  lints' hits. A number may only go down — when it drops, lower the budget in
  the same commit with `--update`; raising one needs an
  `Unsafe-Budget-Increase:` trailer explaining why. A crate with no unsafe
  code carries `#![forbid(unsafe_code)]`.
- A new crates.io dependency needs a reason in its commit message; keep the
  dependency tree small. Crates from Servo or Firefox (`html5ever`,
  `cssparser`, `selectors`, `url`, `encoding_rs`, …) count as upstream browser
  engine code and stay out. `deny.toml` enforces that list, RustSec
  advisories, licences compatible with NSL-1.0 OR GPL-3.0-or-later and
  crates.io as the only source: `cargo deny check` must pass (run it
  locally; CI only builds). `supply-chain/` holds the `cargo vet` record:
  a new or updated crate is either covered by an imported audit, audited with
  `cargo vet certify`, or added as an exemption with its reason in the commit
  message; `cargo vet --locked` must pass.
- **No unit tests.** Southstar has no `#[test]` functions, no
  `#[cfg(test)]` code, no `tests.rs` files and no `tests/` directories, and
  none are added. Verify a change by building it and running the browser
  (headless dumps, the render and WPT scripts, test262 through
  `southstar-jsshell`) and compare against another browser where it helps.
- **The JavaScript engine is Boa**, forked in-tree at `third_party/boa_engine`
  (its crates are renamed `southstar-boa-*`, so the fork is published to
  crates.io with the rest of the tree); its regular expression engine,
  regress, is forked at `third_party/regress` (`southstar-regress`) for a
  backtracking budget. QuickJS-ng was removed in October
  2026. Bindings use the `rust/js-engine` API (`Scope`, `Value`, `HostClass`);
  engine hooks the bindings need go into the Boa fork, and are listed in
  `docs/boa-fork.md` (`scripts/boa-fork-diff.py` shows the fork's patch).
- `southstar-jsshell` (`rust/jsshell`) runs scripts and test262 on the same
  engine layer.

### Text layout: `rust/text`

Text is laid out by `rust/text` (`southstar-text`), a Rust port of
web-text-lib, the Pango fork Southstar used to build from
`third_party/web-text-lib`. It keeps Pango's structure and results: attribute
lists, line breaking (UAX #14 plus the Thai, Arabic and Indic tailorings),
itemization, a fontconfig font map with FreeType/cairo fonts, HarfBuzz
shaping, paragraph layout with ellipsizing and justification, and a cairo
renderer. The port was checked against the C library case by case and is
pixel-identical on the render tests. There is no GObject: `Layout`, `Font`,
`FontMap` and `Context` are plain Rust types, so nothing collides with the
system Pango that GTK loads, and the crate is LGPL-2.0-or-later because it is
a translation of LGPL code.

The C libraries underneath stay: HarfBuzz, FreeType, fontconfig and cairo.
Thai, Lao, Khmer and Myanmar are broken into words by ICU4X's dictionary
segmenter (`icu_segmenter`), in Rust. The C libraries' FFI lives only in
`rust/text/src/ffi/`. Bidi and Unicode data are Rust: `rust/bidi`
(`southstar-bidi`) implements UAX #9 from the spec (it passed all of BidiTest.txt and
BidiCharacterTest.txt when it was written); `rust/unicode` (`southstar-unicode`) holds the character
properties layout reads (category, line break class, script, width, case,
decomposition) with GLib's semantics and script numbering. Their tables are
generated from the UCD by `scripts/gen-bidi-tables.py` and
`scripts/gen-unicode-tables.py`; regenerate them rather than edit them. Pango keeps no cache that
outlives a layout, so the crate caches finished glyph strings process-wide
(the shape cache), itemizations (the item cache), break results and
`Context::metrics` per font description.

- **A run is cached only when its shaping cannot depend on the text around
  it**, because HarfBuzz receives the paragraph as context.
  `NS_PANGO_SHAPE_CACHE=verify` shapes both ways and warns on any
  difference; run it over the affected pages after touching the cache key.
  `NS_PANGO_SHAPE_CACHE=0` disables the caches.
- **`@font-face` web fonts take the pure-Rust font path by default**
  (cargo feature `rust-shaper`, on by default): HarfRust
  shapes, `read-fonts` answers table queries and builds the fontconfig
  pattern, and `skrifa` outlines and color glyphs (COLR, CBDT, sbix) are
  painted through a cairo user font, so a downloaded font never reaches
  FreeType, HarfBuzz or cairo-ft. A web font `read-fonts` can't parse is not
  installed. System fonts keep the C path. `NS_RUST_FONTS=web|all|off`
  picks the fonts at runtime (`off`, or `NS_TEXT_SHAPER=harfbuzz`, is the C
  path only); `cargo xtask build --no-rust-shaper` builds without it.
  `docs/pure-rust-text.md` has the details.

### HTML parser: `rust/html5`

The single HTML→DOM backend is `rust/html5` (`southstar-html5`), an HTML5
tokenizer and tree builder written from the WHATWG HTML Standard with no
crates.io dependency (Servo's `html5ever` stays out, D1). The tokenizer
implements every tokenizer state, including the processing-instruction
states, over newline-normalized input that may arrive whole or in pieces
(`southstar_html5::Parser`: `feed`, `advance`, `finish`, and with
`pause_at_scripts` a stop at each `</script>` with `write` and `resume` for
what the script wrote); named character references
come from `rust/html5/src/entities.rs`, generated by
`scripts/gen-html-entities.py` from WHATWG's `entities.json` (regenerate it
rather than editing it). The tree builder covers every insertion mode, the
adoption agency, foster parenting, templates, foreign content, quirks,
fragment parsing with a context element and the relaxed `<select>` parsing,
and builds through a `TreeSink` trait. `rust/html-parser` is the sink that
builds DOM nodes through `rust/dom`'s Rust API; script source positions come
from the tokenizer. The parser keeps no global state (SVG image threads parse
concurrently). The tree builder stops nesting at the DOM's depth limit: past
it, new elements become children of the element at the limit.
`southstar_html_parser::DocumentStream` builds a document from chunks, and a
navigation uses it to parse a UTF-8 `text/html` response while the body
downloads (`rust/engine/src/document_load.rs`, fed by
`southstar_net::ChunkTap`); other responses are parsed from the complete
body. `NS_HTML_STREAM_LOAD=0` turns that off.

### The DOM: `rust/dom`

Nodes live in a per-thread store of slots that are never deallocated
(`rust/dom/src/store.rs`), so `Node<'a>` is a plain `&'static` reference, its
tree links are `Cell`s and walking or relinking the tree is safe code. A node
owns its name, text, attributes and indexes (no string arena, no borrowed
strings). A subtree with no parent is owned by one `Tree`, which frees it on
drop unless it was given a parent; the parsers' Rust APIs
(`southstar_html_parser::parse_document`, `parse_fragment`,
`southstar_xml::parse_document`) return `Tree`s, and nodes are created
through `southstar_dom::node`, never through C exports.
Anything that remembers a node beyond the current call keeps a `WeakNode`
(`Node::downgrade`), which returns `None` once the node is freed even if its
slot is reused, instead of a raw pointer plus a "forget" hook; script element
wrappers hold one too. `NsNode` is an opaque handle type for the remaining C
ABI only. `docs/dom.md` has the details, including how long a borrowed string
stays good.

### Image decoding: pure-Rust decoders

PNG/APNG, GIF, BMP and JPEG bytes are decoded in Rust by `rust/raster`
(`southstar-raster`): the `png` crate (including APNG
frames), the `gif` crate and `zune-jpeg`, plus a small in-tree BMP decoder
(core/info/V2–V5 headers, 1/2/4/8-bit palettes, RLE4/RLE8, bit fields,
24/32-bit, top-down). They draw into premultiplied BGRA canvases with the
same premultiplication, compositing, disposal and delay rules the former
Wuffs chain used, so PNG, GIF and BMP pixels are unchanged; JPEG differs
from Wuffs by a few levels of IDCT rounding. No orientation is applied
from EXIF. `ns_image_decode_bytes` (`rust/image`) is the whole chain:
ICO, then PNG/GIF/BMP/JPEG, then WebP — lossy, lossless and animated, over
the `image-webp` crate in `rust/image-decoders/src/webp.rs` — then AVIF
(libavif) when built, then SVG in-engine (`rust/svg`). AVIF is the only
image format that still reaches a C decoder. Nothing follows — gdk-pixbuf no longer decodes page
images, so an unsupported format simply fails to decode rather than
reaching a loader plugin installed on the user's machine.

### URL parsing: `rust/url`

URL resolution, origin and host extraction, the URL API's parts and setters
and the absolute-URL check are `southstar_url::bytes` in
`rust/url` (`southstar-url`), which every crate calls directly; it is a
WHATWG URL parser written from the URL
Standard with no crates.io dependency: the basic URL parser, the host
parser with UTS #46 IDNA, Punycode and NFC, the serializer and the URL
API setters. Its Unicode tables (`rust/url/src/tables.rs`) are generated
by `scripts/gen-url-tables.py` from the Unicode Character Database;
regenerate them for a new Unicode version rather than editing them.
Servo's `url` and `idna` crates stay out (D1).

### HTTP client: `rust/http`

All networking goes through `rust/http` (`southstar-http`), an HTTP client
written in Rust; libcurl and libnghttp2 are not used, and its
only crates.io dependencies are the TLS stack and the body decoders below. It speaks HTTP/1.1 and HTTP/2 with its own framing,
flow control and HPACK (the static table and Huffman code are generated from
RFC 7541); those wire formats — HTTP/1.1 heads and chunked bodies, HTTP/2
frames, HPACK and the sans-I/O `h2::Connection` — live in `rust/http-wire`,
which forbids unsafe code and does no I/O. `rust/http` adds FTP (`ftp.rs`), HTTP CONNECT and SOCKS4/4a/5/5h proxies with
no-proxy matching (`proxy.rs`), redirect-following fetches for callers outside
the page fetch path (`fetch.rs`) and the HTTP/1.1 upgrade WebSocket uses.
TLS is [rustls](https://github.com/rustls/rustls) over ring in
`rust/http/src/tls.rs` (TLS 1.3 and 1.2, ALPN, session resumption, the
insecure-certificate override, the CA bundle or else the Windows root store
or `SSL_CERT_DIR`), so handshakes and certificate parsing are memory-safe Rust;
key exchange prefers the hybrid post-quantum X25519MLKEM768, built from
RustCrypto's `ml-kem` and ring's X25519 in `x25519_mlkem768.rs`. Don't bring
libssl back. Content encodings are decoded in Rust: gzip and deflate by
`flate2` over `zlib-rs`, br by `brotli-decompressor` and zstd by `ruzstd`
(the default `http-brotli` and `http-zstd` features); zlib, libbrotlidec and
libzstd are not linked. HTTP/2
connections are pooled per `scheme://host:port` and **multiplex concurrent
requests over one connection**: an I/O thread per connection drives the
sans-I/O `h2::Connection`, workers queue a request and wait for its stream
events, and connecting to an origin is serialized. Sockets are non-blocking
after connect and every wait is a `poll()` (never a socket timeout, which
Windows reports as an error).

Everything above one hop — redirects, HSTS (recorded by `rust/net/src/hsts.rs`),
referer, cache, cookie partitioning — lives in `rust/net`
(`rust/net/src/ffi/hop.rs` is the hop). Other crates reach the network
through `southstar_http::fetch` with `southstar_net::route` supplying TLS
settings and the proxy; the media helpers download through `rust/helper-ffi`.
Extend `rust/http`; don't reintroduce libcurl. DNS over HTTPS (RFC 8484,
`rust/http/src/doh.rs`) is off by default and used only when `doh_url` (or
`NS_DOH_URL`) names a resolver; answers are cached for their TTL, at most 1024
hosts. Not supported: HTTP/3, TLS Encrypted Client Hello.

The Public Suffix List (cookie scoping, sites) is `rust/psl`, which reads the
list at first use from the system (`/usr/share/publicsuffix/`: Debian/Ubuntu
`publicsuffix`, Fedora/Arch `publicsuffix-list`) or from the copy the
Windows, macOS, AppImage and tarball bundles ship; the MPL-licensed list is
never compiled in. Without it every host is its own site and `Domain=`
cookies stay host-only. libpsl is not used.

### WebAssembly: wasmi

The `WebAssembly` JS API (`compile`, `instantiate`, `Memory`,
`Table`, `Global`, externref) is implemented in `rust/js-wasm` over
[wasmi](https://github.com/wasmi-labs/wasmi), a pure-Rust interpreter
from crates.io with no JIT. It runs wasm-bindgen bundles. `cargo xtask
build --no-wasm` drops the crate and the `WebAssembly` global.

### Charset detection: uchardet

Required dependency (Debian/Ubuntu `libuchardet-dev`,
Fedora/RHEL `uchardet-devel`). `ns_html_decode_body` hands the
response body to [uchardet](https://www.freedesktop.org/wiki/Software/uchardet/)
to identify the charset, then `g_convert`s to UTF-8. No
hand-rolled BOM / HTTP-charset / meta-charset sniffing — uchardet
handles all of that internally. The Latin-1 fallback only fires
if uchardet can't classify the bytes at all.

### Web Cryptography: OpenSSL libcrypto

Required dependency (Debian/Ubuntu `libssl-dev`, Fedora/RHEL
`openssl-devel`, openSUSE `libopenssl-devel`). `crypto.subtle` (the
WebCrypto SubtleCrypto surface) is implemented in `rust/webcrypto`
directly over OpenSSL's EVP/`OSSL_PARAM` APIs — hashing, HMAC, AES
(GCM/CBC/CTR/KW), RSA (PKCS1/PSS/OAEP), ECDSA/ECDH (P-256/384/521),
Ed25519/X25519, PBKDF2 and HKDF. The `CryptoKey` class and `subtle.*` argument
marshalling live in `rust/js-crypto`. Only libcrypto is linked: TLS is
rustls (see "HTTP client" above), not libssl.

System packages required on Debian/Ubuntu:

```sh
sudo apt install build-essential pkg-config cargo rustc \
    libgtk-4-dev libepoxy-dev libssl-dev \
    libuchardet-dev libsqlite3-dev libseccomp-dev libsdl3-dev publicsuffix \
    libharfbuzz-dev libfontconfig-dev libfreetype-dev \
    libavformat-dev libavcodec-dev libavutil-dev libswscale-dev libswresample-dev
```

Optional: `libenchant-2-dev` (plus a dictionary such as `hunspell-en-us`)
enables on-screen spell-checking of editable text. It is auto-detected —
the build works without it and simply does no spell-checking. `libavif-dev` is optional too and adds
AVIF decoding; it drags in a full AV1 decoder for a format that is rare
on the web, so `cargo xtask build --avif disabled` drops it.

The FFmpeg libav\* dev packages in the command above (MSYS2
`mingw-w64-ucrt-x86_64-ffmpeg`, or the LGPL build from
`scripts/build-ffmpeg-lgpl.sh`) enable inline WebM playback (VP9/VP8 video
+ Opus/Vorbis audio). **Required on Linux and Windows** (`cargo xtask build`
fails without them, or with a pre-6.0 FFmpeg); auto-detected on macOS, where without
them the build carries no libav dependency and WebM falls back to the
external-player path. FFmpeg 6.0 or newer is required.

On Fedora/RHEL:

```sh
sudo dnf install gcc pkgconf cargo rust gtk4-devel libepoxy-devel \
    openssl-devel uchardet-devel sqlite-devel publicsuffix-list \
    harfbuzz-devel fontconfig-devel freetype-devel \
    libseccomp-devel SDL3-devel ffmpeg-devel
```

(`ffmpeg-devel` comes from RPM Fusion.)

On openSUSE:

```sh
sudo zypper install gcc pkgconf cargo rust gtk4-devel libepoxy-devel \
    libopenssl-devel libuchardet-devel sqlite3-devel publicsuffix \
    harfbuzz-devel fontconfig-devel freetype2-devel \
    libseccomp-devel SDL3-devel ffmpeg-devel
```

(`ffmpeg-devel` comes from Packman.)

Rust must be 1.100 or newer. Install it with rustup (`rustup update stable`),
which reads `rust-toolchain.toml` and selects 1.100.0; MSYS2 packages it, and
a distribution's packaged compiler works once it reaches 1.100.

pkg-config and a C compiler are needed besides Rust: the build scripts
compile the GTK icon resource and probe C struct layouts from the
installed headers.

`libseccomp` is required on Linux — `cargo xtask build` fails without it.
On macOS and Windows it is not used and the syscall filter is a no-op.

### Iteration

The default `cargo xtask build` is a release build with fat LTO and one
codegen unit, so a clean build takes many minutes and every Rust change
relinks the whole browser. For the edit-check loop use `cargo check -p
<crate>` or `cargo clippy -p <crate>`, which take seconds; build the
browser with `cargo xtask build` to run it. `cargo xtask build --debug`
builds the dev profile into `target/debug/` — no LTO, integer overflow
checks on — which compiles much faster and runs slower. `--overflow-checks`
turns the overflow checks on in a release build too (CI does).

There is one release build: fat LTO, one codegen unit, into
`target/release/`. Releases, packages and local testing all use it.

`cargo xtask build --pgo enabled` adds profile-guided optimization to it: xtask
builds an instrumented `southstar-jsshell` into `target/pgo/` (with the
browser's packages and features, so the crates get the same symbol names;
a shell built alone trains a profile the browser build cannot use), runs
`scripts/pgo/workload.js` on it, merges the profile with `llvm-profdata`
(`LLVM_PROFDATA`, rustup's `llvm-tools` component or the one on `PATH`; it
must match rustc's LLVM) and passes it to the build as `-Cprofile-use`.
Only the JavaScript engine is trained: JavaScript in a page runs 15% to
30% faster, and code the shell does not contain is compiled as before. Extend the
workload with general JavaScript, never with a benchmark's own code.
`--pgo` is `disabled` by default. `--pgo auto` builds without the profile,
and says so, when `llvm-profdata` is missing or is not rustc's LLVM version;
the packaging scripts and recipes pass it (`NS_PGO=enabled|disabled`
overrides it in the `pack-*.sh` scripts), so releases are profile-guided
wherever the tool is installed. The profile in `target/pgo/` is named after
its contents and reused until the engine or the workload changes, so `cargo
xtask install` after a build does not train or compile again.

Optionally use the `lld` linker for faster final links
(`RUSTFLAGS=-Clink-arg=-fuse-ld=lld cargo xtask build`). Not required.

`./scripts/dev.sh build` runs `cargo xtask build`, and `./scripts/dev.sh
run` builds and starts the browser.

### WPT scoreboard

`docs/wpt-scores.md` tracks web-platform-tests scores over time and
documents the improvement loop: pick the highest-ROI area from its
"ROI by area" table, find the failing subtests in
`docs/wpt-subtests.tsv`, fix the engine, then rerun just that area
with `scripts/wpt-score.sh --wpt-root=~/wpt AREA` — it updates the
doc and data files in place. Commit the regenerated files together
with the engine change. When asked to improve the WPT score, start
from the "Top 10 improvements" list there (or the ROI table if the
list is stale), and re-cluster the list when the scores move.

## Definition of done

A change is done when:

1. It compiles cleanly (no new warnings), and `cargo fmt --check` and
   `python3 scripts/unsafe-budget.py --clippy` are clean.
2. The browser launches and the affected UI path works manually.
3. The change is committed and merged to `main` through a pull request.

Verify behavior by running the browser. Don't add unit tests, a `tests/`
directory or integration-test targets.

## Don't

- Don't introduce Mozilla/Gecko code, WebKit code, or any other
  upstream browser engine source. Southstar is an independent
  implementation, not a fork. The one exception is pdf.js, taken from the
  `southstar-pdfjs` crate on crates.io (see "Design constraints"): keep it
  unmodified, keep it out of the repository, and don't take it as precedent
  for other Mozilla code.
- **Don't add site-specific hacks.** No per-site rendering shims, no
  hardcoded hostnames, no grepping a site's private JSON (e.g.
  `ytInitialPlayerResponse`, `mediaDefinitions`, `ytimg`, `movie_player`).
  Always improve the **generic** engine so it runs the **real** site: read
  web standards (OpenGraph, JSON-LD, WHATWG DOM/JS APIs) and aim to execute
  the site's own JavaScript rather than reverse-engineering its data. When a
  page renders wrong, fix the engine capability it exercises — never
  special-case the host. The standards-based media metadata extractor in
  `rust/html-parser` is the pattern; the deleted YouTube scraper was the
  anti-pattern.
- Don't add AI-style web-API surface area, even as stubs. WebGL is a
  deliberate exception — extend `rust/webgl`, don't re-architect it.
- WebGPU is an experimental exception layered over external wgpu-native
  (`rust/webgpu`). The `webgpu` feature is `auto`: built
  only when wgpu-native is actually present, so a machine without it still
  gets a build with no WebGPU surface or dependency. Keep it behind the
  `--enable-webgpu` / `NS_WEBGPU_ALLOW` runtime gate, and don't make
  wgpu-native a hard/default dependency or vendor its library into the tree
  (headers only) — a stock `cargo xtask build` on a clean machine must
  still produce a WebGPU-free binary.
- Don't add telemetry, crash reporters, update pingers, or "studies"
  infrastructure. UI translation goes through `rust/i18n` and the
  `data/i18n/*.lang` catalogues — don't introduce gettext or `.po`
  tooling.
- Don't write planning docs unless asked.
