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
# A persistent X server prevents short-lived startup clients from resetting it
# between the start of Openbox and the fixture's first connection.
timeout 180s xvfb-run -a -s '-screen 0 640x360x24 -nolisten tcp -noreset' \
    env XDG_SESSION_TYPE=x11 WAYLAND_DISPLAY= HOME="$qa/home" XDG_RUNTIME_DIR="$qa/runtime" \
    VOIDEYE_ISOLATED_X11_SMOKE=1 WGPU_BACKEND=vulkan VOIDEYE_GPU_SOFTWARE=1 LP_NUM_THREADS=2 \
    bash -se -- "$qa" "$app" <<'ISOLATED_X11'
qa="$1"
app="$2"
wm=""
fixture=""
finish() {
    local status=$?
    if (( status != 0 )); then
        printf '\n--- Openbox state on X11 smoke failure ---\n' >&2
        if [ -n "$wm" ] && kill -0 "$wm" 2>/dev/null; then
            echo "Openbox process still alive: $wm" >&2
        else
            echo "Openbox not running at fixture completion" >&2
        fi
        cat "$qa/openbox.log" >&2 2>/dev/null || true
        if [ -f "$qa/power.log" ]; then tail -n 40 "$qa/power.log" >&2; fi
        xprop -root _NET_SUPPORTING_WM_CHECK _NET_CLIENT_LIST_STACKING _NET_ACTIVE_WINDOW >&2 || true
        xwininfo -root -tree >&2 || true
    fi
    if [ -n "$fixture" ]; then
        kill "$fixture" 2>/dev/null || true
        wait "$fixture" 2>/dev/null || true
    fi
    if [ -n "$wm" ]; then
        kill "$wm" 2>/dev/null || true
        wait "$wm" 2>/dev/null || true
    fi
    return "$status"
}
trap finish EXIT
# Openbox publishes EWMH ownership before its startup event processing
# is complete. A MapRequest in that interval was reproducibly lost both
# on CI and on a local VirtualBox guest, before VoidEye had even started.
# Map the ordinary fixture while no WM exists, then let Openbox adopt it.
# The fixture still requires real management, visibility, stacking and
# actual press/release delivery before starting any wallpaper test.
# Optional explicit exercise of EWMH fullscreen transitions and zero presents.
unset VOIDEYE_POWER_TRACE
if [ "${VOIDEYE_POWER_SMOKE:-0}" = 1 ]; then export VOIDEYE_POWER_TRACE="$qa/power.log"; fi
export VOIDEYE_FIXTURE_READY_FILE="$qa/fixture.ready"
"$qa/guard" "$app" "$qa/config" &
fixture=$!
for n in {1..400}; do
    [ -s "$VOIDEYE_FIXTURE_READY_FILE" ] && break
    kill -0 "$fixture" 2>/dev/null || break
    sleep 0.025
done
if [ ! -s "$VOIDEYE_FIXTURE_READY_FILE" ]; then
    echo "Linux X11 smoke: FAIL: ordinary fixture did not map before WM startup" >&2
    exit 1
fi
openbox --sm-disable --config-file /etc/xdg/openbox/rc.xml >"$qa/openbox.log" 2>&1 &
wm=$!
wait "$fixture"
fixture=""
ISOLATED_X11
