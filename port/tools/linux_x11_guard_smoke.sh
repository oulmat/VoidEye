#!/usr/bin/env bash
# Run only against a fresh authenticated Xvfb display. No user desktop is touched.
set -euo pipefail
app="$(realpath "$1")"
here="$(cd "$(dirname "$0")" && pwd)"
qa="$(mktemp -d)"
trap 'rm -rf -- "$qa"' EXIT
mkdir -m 700 "$qa/home" "$qa/runtime" "$qa/config"
printf '%s\n' '{"config":{"preset":"Original","fps_limit":12,"quality":0.55}}' > "$qa/config/VoidEye.json"
cc -std=c17 -Wall -Wextra -Werror "$here/linux_x11_guard_smoke.c" -lX11 -lXext -lXtst -o "$qa/guard"
timeout 120s xvfb-run -a -s '-screen 0 640x360x24 -nolisten tcp' \
    env XDG_SESSION_TYPE=x11 WAYLAND_DISPLAY= HOME="$qa/home" XDG_RUNTIME_DIR="$qa/runtime" \
    VOIDEYE_ISOLATED_X11_SMOKE=1 WGPU_BACKEND=vulkan VOIDEYE_GPU_SOFTWARE=1 LP_NUM_THREADS=2 \
    bash -eu -c '
        openbox --sm-disable >"$1/openbox.log" 2>&1 &
        wm=$!
        trap '"'"'kill "$wm" 2>/dev/null || true; wait "$wm" 2>/dev/null || true'"'"' EXIT
        for n in {1..100}; do
            xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null | grep -q "window id" && break
            sleep 0.05
        done
        "$1/guard" "$2" "$1/config"
    ' _ "$qa" "$app"
