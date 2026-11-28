#!/usr/bin/env bash
# Southstar dev helper: smoke-tests a built-in list of local fixtures through
# the headless engine and renders the visual fixtures in data/render-tests/.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN=${NS_BIN:-$ROOT/target/release/southstar}
export NS_ALLOW_ROOT=${NS_ALLOW_ROOT:-1}
BASE=${NS_BASE:-$ROOT/data/baseline}

cd "$ROOT"

usage() {
    cat <<EOF
Usage: ./scripts/dev.sh <command> [args]

Commands:
  build [options]    Run 'cargo xtask build' (options as for cargo xtask).
  run [-- args]      Run 'cargo xtask run': build, then start the browser.
  smoke              For each built-in fixture target, render headless and
                     diff against its baseline. Reports drift.
  baseline <target>  Render one target and (re)write its baseline.
  baselines          Refresh baselines from every built-in fixture target.
  render-tests [dir] Render every data/render-tests/ fixture to a PNG in dir
                     (default ./render-tests-out) for inspection by eye.

Each target in the list is '[mode ]url', where mode is text (default),
layout, or dom. text/dom baselines are <slug>.txt/<slug>.dom.txt;
layout baselines are <slug>.layout.txt. Use layout targets for
geometry (text-free, fixed-size fixtures) so the diff is font-stable.

Env:
  NS_BIN   path to southstar binary (default: $BIN)
  NS_BASE  baseline dir                (default: $BASE)
  NS_TEST_VIEWPORT  render-tests viewport width (default: 800)
EOF
}

# Built-in headless smoke targets (formerly reading-list.txt): local fixtures,
# so the regression net is deterministic and offline — it detects drift from
# code changes, not network/remote-site churn. One '[mode ]url' per line; mode
# is text (default), layout, or dom. Refresh baselines after an intended change
# with './scripts/dev.sh baselines'.
smoke_targets() {
    cat <<'EOF'
data/fixtures/basics.html
data/fixtures/flex-order.html
data/fixtures/grid-order.html
data/fixtures/table.html
data/fixtures/js-dom.html
data/fixtures/canvas-huge-coords.html
layout data/fixtures/geo-flex.html
layout data/fixtures/geo-grid.html
layout data/fixtures/geo-position.html
layout data/fixtures/geo-box.html
EOF
}

slugify() {
    printf '%s' "$1" | tr -cs 'A-Za-z0-9._-' '_' \
        | sed 's/__*/_/g; s/^_//; s/_$//'
}

parse_target() {
    local spec="$1"
    T_MODE=text
    T_URL="$spec"
    case "$spec" in
        "text "*|"layout "*|"dom "*)
            T_MODE="${spec%% *}"
            T_URL="${spec#* }"
            ;;
    esac
}

baseline_path() {
    if [ "$1" = text ]; then printf '%s/%s.txt' "$BASE" "$2"
    else printf '%s/%s.%s.txt' "$BASE" "$2" "$1"; fi
}

render() {
    "$BIN" --headless --dump="$1" --settle-ms=300 "$2"
}

trim() {
    local s="${1%%#*}"
    s="${s%"${s##*[![:space:]]}"}"
    printf '%s' "${s#"${s%%[![:space:]]*}"}"
}

cmd_smoke() {
    local fail=0
    local tmp
    tmp=$(mktemp)
    trap 'rm -f -- "${tmp-}"' EXIT
    mkdir -p "$BASE"
    while IFS= read -r line; do
        spec=$(trim "$line")
        [ -z "$spec" ] && continue
        parse_target "$spec"
        slug=$(slugify "$T_URL")
        base=$(baseline_path "$T_MODE" "$slug")
        render "$T_MODE" "$T_URL" >"$tmp" 2>/dev/null || true
        if [ ! -f "$base" ]; then
            printf 'NEW   %s [%s] (no baseline; run: ./scripts/dev.sh baselines)\n' "$T_URL" "$T_MODE"
            fail=1
            continue
        fi
        if diff -q "$base" "$tmp" >/dev/null 2>&1; then
            printf 'OK    %s [%s]\n' "$T_URL" "$T_MODE"
        else
            printf 'DRIFT %s [%s]\n' "$T_URL" "$T_MODE"
            diff "$base" "$tmp" | head -8 | sed 's/^/      /'
            fail=1
        fi
    done < <(smoke_targets)
    return $fail
}

cmd_baseline() {
    parse_target "$1"
    mkdir -p "$BASE"
    slug=$(slugify "$T_URL")
    local base
    base=$(baseline_path "$T_MODE" "$slug")
    render "$T_MODE" "$T_URL" > "$base"
    printf 'wrote %s\n' "$base"
}

cmd_baselines() {
    while IFS= read -r line; do
        spec=$(trim "$line")
        [ -z "$spec" ] && continue
        cmd_baseline "$spec"
    done < <(smoke_targets)
}

cmd_render_tests() {
    local src="$ROOT/data/render-tests"
    local out="${1:-$ROOT/render-tests-out}"
    local port=8137
    local vw="${NS_TEST_VIEWPORT:-800}"
    [ -x "$BIN" ] || { echo "build first: scripts/dev.sh build" >&2; exit 1; }
    mkdir -p "$out"
    python3 -m http.server "$port" --directory "$src" >/dev/null 2>&1 &
    RENDER_SERVER=$!
    trap 'kill "$RENDER_SERVER" 2>/dev/null || true' EXIT
    sleep 1
    local f name
    for f in "$src"/*.html; do
        name=$(basename "$f" .html)
        if "$BIN" --headless --url="http://127.0.0.1:$port/$name.html" \
               --dump="png:$out/$name.png" --viewport="$vw" >/dev/null 2>&1; then
            echo "  $name.png"
        else
            echo "  $name FAILED" >&2
        fi
    done
    echo "Rendered into $out"
}

cmd_build() {
    cd "$ROOT"
    cargo xtask build "$@"
}

cmd_run() {
    cd "$ROOT"
    cargo xtask run "$@"
}

case "${1:-}" in
    build)     shift; cmd_build "$@" ;;
    run)       shift; cmd_run "$@" ;;
    smoke)     cmd_smoke ;;
    baseline)  shift; cmd_baseline "${1:?url required}" ;;
    baselines) cmd_baselines ;;
    render-tests) shift; cmd_render_tests "$@" ;;
    *)         usage ; exit 2 ;;
esac
