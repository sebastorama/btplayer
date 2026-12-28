# Shared Niri/Xvfb session helper sourced by the UI tests.
set -euo pipefail
player_bin=$1
unset WAYLAND_DISPLAY WAYLAND_SOCKET NIRI_SOCKET DBUS_SESSION_BUS_ADDRESS
runtime=$(mktemp -d)
export XDG_RUNTIME_DIR="$runtime" XDG_CONFIG_HOME="$runtime/config"
trap 'kill "${player_pid:-}" "${niri_pid:-}" 2>/dev/null || true; rm -rf "$runtime"' EXIT
cat > "$runtime/config.kdl" <<'CONFIG'
window-rule { open-floating true; }
animations { off; }
hotkey-overlay { skip-at-startup; }
CONFIG

RUST_LOG=error XDG_SESSION_TYPE=x11 niri -c "$runtime/config.kdl" &
niri_pid=$!
niri_window=$(timeout 10 xdotool search --sync --onlyvisible --pid "$niri_pid" | head -1)
xdotool windowsize --sync "$niri_window" 2000 1300 windowmove "$niri_window" 0 0 windowfocus "$niri_window"
NIRI_SOCKET=$(find "$runtime" -name 'niri*.sock' -print -quit)
WAYLAND_DISPLAY=$(find "$runtime" -type s -name 'wayland-*' -printf '%f' -quit)
export NIRI_SOCKET WAYLAND_DISPLAY
test -S "$NIRI_SOCKET"
test -S "$runtime/$WAYLAND_DISPLAY"

window_size() {
    niri msg -j windows | jq -r '.[] | select(.is_floating) | .layout.window_size | join("x")'
}

start_player() {
    XDG_SESSION_TYPE=wayland "$player_bin" "$@" &
    player_pid=$!
    for _ in {1..100}; do
        kill -0 "$player_pid"
        if [[ -n $(window_size) ]]; then break; fi
        sleep .1
    done
    sleep .8
}
