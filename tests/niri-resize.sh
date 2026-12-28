#!/usr/bin/env bash
# Verify that a floating BTPlayer window resizes live while dragged in an isolated Niri session.
# Requires a BTPlayer executable, Niri, xvfb-run, xdotool and jq.
set -eu
exec xvfb-run -a -s '-screen 0 2100x1450x24' bash -s -- "${1:-target/debug/btplayer}" "$(dirname "$0")/niri-session.sh" <<'TEST'
source "$2"
start_player
initial_size=$(window_size)
test -n "$initial_size"

# Hold Alt + right-click near the bottom-right of the centered window to start a resize drag.
xdotool mousemove 1400 900 sleep .15 keydown Alt_L mousedown 3 sleep .15
drag_and_measure() {
    for _ in {1..40}; do
        xdotool mousemove_relative -- 4 3
        sleep .035
    done
    sleep .5
    window_size
}
first_drag_size=$(drag_and_measure)
second_drag_size=$(drag_and_measure)
xdotool mouseup 3 keyup Alt_L
sleep .5
final_size=$(window_size)
echo "Window size: before drag $initial_size, during drag $first_drag_size -> $second_drag_size, after release $final_size"
test -n "$first_drag_size"
test -n "$second_drag_size"
test -n "$final_size"
test "$initial_size" != "$final_size"
test "$initial_size" != "$first_drag_size"
test "$first_drag_size" != "$second_drag_size"
TEST
