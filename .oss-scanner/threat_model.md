# Threat model

`docs/security-model.md` is the full description of the defences and the
known limits, and `SECURITY.md` says what counts as a security bug. This file
is the short version for a scan.

## What this project does and where untrusted input enters

Southstar is a web browser with its own engine, written in Rust. Everything a
page or a server can send is hostile: HTML, CSS, JavaScript, WebAssembly,
images, SVG, fonts, audio, video, PDF files, and the HTTP, WebSocket and
EventSource traffic that carries them.

Each tab runs in a `southstar-renderer` process, sandboxed on Linux with
Landlock and seccomp. The GTK shell is the more trusted process. Treat every
message from a renderer to the shell as coming from an attacker.

## Components that matter most / least

Most:
- the `unsafe` code: `docs/unsafe-policy.md` says where it is allowed, and
  `rust/unsafe-budget.tsv` counts it for each crate. Above all the
  JavaScript binding (`rust/js-*`), where DOM objects meet the garbage
  collector, and our fork of Boa in `third_party/boa_*`;
- the internal C ABI between our own crates (`ns_*` and `nsr_*` functions),
  which passes raw pointers;
- FFI to FFmpeg, GTK, OpenSSL, SQLite and the other C libraries;
- renderer messages and shared memory: `rust/ipc`, `rust/renderer-client`,
  `rust/renderer-host`, `rust/media-shm`, `rust/shell`;
- the sandbox: `rust/sandbox`;
- the network policy: `rust/http`, `rust/net`, `rust/csp`, `rust/psl`,
  `rust/http-cache`, `rust/netstore`;
- frame isolation: `rust/js-frames`, `rust/js-window`.

In scope, less important: panics and endless loops in the safe parsers
(`rust/html5`, `rust/css*`, `rust/url`, `rust/image-decoders`,
`rust/plmpeg`, `rust/minimp3`), `rust/webgl`, `rust/extensions` and
`rust/mcp`, the remote control, which is off by default.

Out of scope:
- crates.io dependencies, PDF.js and the system C libraries. Our misuse of
  one of them is in scope;
- upstream Boa bugs with no effect beyond wrong script results;
- `scripts/`, `packaging/`, `data/fixtures/`, `rust/xtask`;
- the entries under "Known limits" in `docs/security-model.md`;
- Spectre-class side channels, attacks that need local code execution as the
  user, and anything that needs a debugging switch such as `NS_NO_SANDBOX=1`
  to be a problem.

## How to exercise it

The image holds the debug build in `target/debug/`, with debug info, integer
overflow checks and debug assertions. It runs without a display:

    ./target/debug/southstar --headless --dump=text file:///src/data/fixtures/basics.html

`--dump=layout` and `--dump=dom` give other outputs. `NS_ALLOW_ROOT=1` is set
in the image because the browser refuses to run as root. The Linux sandbox is
on by default; if it gets in the way of a debugger, `NS_NO_SANDBOX=1` turns it
off. For same-origin and network-policy tests, serve pages with
`python3 -m http.server` on 127.0.0.1.

`cargo xtask build --debug` rebuilds without a network. `bash scripts/dev.sh
smoke` renders the fixtures and compares them with their baselines. An
overflow panic in the debug build is a wrapped value in the release build:
say what the wrapped value leads to.

## How you rate severity

- **Critical:** memory corruption or code execution in the shell process
  caused by web content or by a renderer's messages, or a sandbox escape.
- **High:** memory corruption in a renderer or a media helper caused by web
  content; a bypass of the same-origin policy; reading another site's cookies
  or storage from script.
- **Medium:** a bypass of CSP, CORS, iframe sandboxing, HSTS, mixed-content
  blocking or cookie and cache partitioning; address-bar spoofing; a panic in
  the shell caused by web content.
- **Low:** a page that crashes, hangs or exhausts its own renderer without
  memory corruption, panics included; unsound `unsafe` code that no page can
  reach.

A finding needs a page, a server response or a renderer message that
triggers it.
