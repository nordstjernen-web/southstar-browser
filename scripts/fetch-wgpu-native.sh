#!/usr/bin/env bash
# Fetch a pinned wgpu-native release for the host platform and print the
# extracted root (containing lib/ and include/webgpu/) on stdout, so a build
# can pass it to cargo xtask as --wgpu-native-root. The archive is checked
# against the SHA-256 pinned below before every extraction, cached or not.
# Exits non-zero (without printing a root) when wgpu-native is unavailable for
# the platform, the version or asset has no pinned checksum, the download fails
# or the checksum does not match, so callers degrade to a WebGPU-free build.
set -uo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)

VERSION=${WGPU_NATIVE_VERSION:-v29.0.1.1}
BASEURL=${WGPU_NATIVE_BASEURL:-https://github.com/gfx-rs/wgpu-native/releases/download}
CACHE=${WGPU_NATIVE_CACHE:-$ROOT/third_party/wgpu-native/dl}

log() { printf '[fetch-wgpu-native] %s\n' "$*" >&2; }

pinned_sha256() {
    case "$1/$2" in
        v29.0.1.1/wgpu-linux-x86_64-release.zip)       echo 95a4d90c071005a98d03eab348beaa6b07e16eb00d1dcdb9f8348f75eb97ec5a ;;
        v29.0.1.1/wgpu-linux-aarch64-release.zip)      echo 015fcdf1dbae82e614a783cc38017e5399ae0927a889fe9b69c9b664bc61b47a ;;
        v29.0.1.1/wgpu-macos-x86_64-release.zip)       echo 8e2f7378548ddd0e2cf21e7d864dda46e953f0af724855a33778b85ead206d41 ;;
        v29.0.1.1/wgpu-macos-aarch64-release.zip)      echo a5797a37b1adf720bcd5dcffb291edbbd5b7b14be0a3874c28e6393a655a7a3e ;;
        v29.0.1.1/wgpu-windows-x86_64-gnu-release.zip) echo d471e3614733c1d4ddd61bfd19868356477d0d37bf531bf8c6cb64a7f579bd2a ;;
        *) return 1 ;;
    esac
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        log "neither sha256sum nor shasum available"
    fi
}

verified() {
    [ -f "$1" ] && [ "$(sha256_of "$1")" = "$2" ]
}

os=$(uname -s 2>/dev/null || echo unknown)
arch=$(uname -m 2>/dev/null || echo unknown)

case "$arch" in
    x86_64|amd64)   arch=x86_64 ;;
    arm64|aarch64)  arch=aarch64 ;;
    *) log "unsupported arch '$arch'"; exit 2 ;;
esac

case "$os" in
    Linux)
        if [ -n "${WGPU_NATIVE_FORCE_GLIBC:-}" ]; then
            :
        elif ldd --version 2>&1 | grep -qi musl \
             || [ -e /lib/ld-musl-"$arch".so.1 ]; then
            log "musl libc detected; wgpu-native ships no musl build — skipping WebGPU"
            exit 2
        fi
        asset="wgpu-linux-${arch}-release.zip" ;;
    Darwin)
        asset="wgpu-macos-${arch}-release.zip" ;;
    MINGW*|MSYS*|CYGWIN*|Windows_NT)
        asset="wgpu-windows-${arch}-gnu-release.zip" ;;
    *) log "unsupported OS '$os'"; exit 2 ;;
esac

if ! sha256=$(pinned_sha256 "$VERSION" "$asset"); then
    log "no pinned SHA-256 for $asset of wgpu-native $VERSION; add it to pinned_sha256 in this script"
    exit 2
fi

if ! command -v unzip >/dev/null 2>&1; then
    log "unzip not found; cannot extract wgpu-native release"
    exit 3
fi
fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 3 -o "$1" "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$1" "$2"
    else
        log "neither curl nor wget available"; return 3
    fi
}

zip="$CACHE/$VERSION/$asset"
dest="$CACHE/$VERSION/${asset%.zip}"
if verified "$zip" "$sha256"; then
    log "using cached $zip"
else
    url="$BASEURL/$VERSION/$asset"
    mkdir -p "$CACHE/$VERSION"
    rm -f "$zip" "$zip.part"
    log "downloading $url"
    if ! fetch "$zip.part" "$url"; then
        log "download failed: $url"
        rm -f "$zip.part"
        exit 3
    fi
    if ! verified "$zip.part" "$sha256"; then
        log "checksum mismatch for $url (got $(sha256_of "$zip.part"), expected $sha256)"
        rm -f "$zip.part"
        exit 3
    fi
    mv "$zip.part" "$zip"
fi

rm -rf "$dest"
mkdir -p "$dest"
if ! unzip -q -o "$zip" -d "$dest"; then
    log "extract failed"
    rm -rf "$dest"
    exit 3
fi
if [ ! -e "$dest/include/webgpu/webgpu.h" ]; then
    log "extracted release missing include/webgpu/webgpu.h (unexpected layout)"
    rm -rf "$dest"
    exit 3
fi
log "extracted $VERSION -> $dest"
printf '%s\n' "$dest"
