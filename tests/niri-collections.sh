#!/usr/bin/env bash
# Verify filtered selection, collection creation, and track removal in an isolated Niri session.
# Requires a BTPlayer executable, ffmpeg, Niri, xvfb-run, xdotool, and jq.
set -eu
exec xvfb-run -a -s '-screen 0 2100x1450x24' bash -s -- "${1:-target/debug/btplayer}" "$(dirname "$0")/niri-session.sh" <<'TEST'
source "$2"
for title in Rhythm "Solo A" "Solo B"; do
    ffmpeg -nostdin -loglevel error -f lavfi -i anullsrc -t 2 "$runtime/$title.wav"
done
start_player "$runtime/Rhythm.wav" "$runtime/Solo A.wav" "$runtime/Solo B.wav"
library="$XDG_CONFIG_HOME/btplayer/playlist.json"
expect_saved() {
    for _ in {1..50}; do
        if [[ -s $library ]] && jq -e "$1" "$library" >/dev/null; then return; fi
        sleep .1
    done
    echo "Expected saved library to match $1" >&2
    cat "$library" >&2
    exit 1
}

# Click coordinates are relative to the centered 1200x720 player window.
click() {
    xdotool mousemove "$((400 + $1))" "$((290 + $2))" sleep .15 click "${3:-1}" sleep .5
}
expect_saved '(.tracks | length) == 3 and .selected == 0'
xdotool key ctrl+f sleep .4 type --delay 80 Solo
xdotool key ctrl+a sleep .5
click 1000 119 3
click 1000 174
xdotool type --delay 80 Solos
xdotool key Return
expect_saved '.collections[0] == {"name":"Solos","tracks":[1,2]} and .selected == 0'

# Browsing collections leaves the current collection unchanged until Enter.
click 1000 30
xdotool key Down Escape
expect_saved '.active_collection == null'
click 1000 30
xdotool key Down Down Return
expect_saved '.active_collection == 0'

# The loaded track is outside Solos, so Down starts at the first row without changing playback until Enter.
xdotool key Down Down Up sleep .3
expect_saved '.selected == 0'
xdotool key Return
expect_saved '.selected == 1'
xdotool key ctrl+a sleep .3 key Delete
expect_saved '.collections[0].tracks == [] and (.tracks | length) == 3 and .selected == 1'

click 1000 30
xdotool key Up Return
expect_saved '.active_collection == null'
xdotool key ctrl+f sleep .3 type --delay 80 Solo
xdotool key Down Return
expect_saved '.selected == 2'
click 1000 160 3
xdotool key Down Return
expect_saved '.collections[0].tracks == [2]'
xdotool key Escape
click 1000 30
click 1000 114
expect_saved '.active_collection == 0 and .selected == 2'
echo "Filtered selection, keyboard navigation and collection membership passed."
TEST
