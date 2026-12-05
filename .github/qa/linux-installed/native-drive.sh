#!/usr/bin/env bash
set -x
set -euo pipefail
test -d "$tests"
until_count() {
  local count=$1
  for _ in $(seq 1 60); do
    mapfile -t visible < <(xdotool search --onlyvisible --pid "$owner" 2>/dev/null || true)
    [[ ${#visible[@]} == "$count" ]] && return 0
    sleep .2
  done
  return 1
}
until_count 1
xdotool getwindowgeometry "$first" > "$tests/primary-geometry.txt"
grep -q 'Geometry: 1024x768' "$tests/primary-geometry.txt"
xdotool windowactivate --sync "$first" key --clearmodifiers ctrl+shift+n
until_count 2
printf '%s\n' "${visible[@]}" > "$tests/keyboard-window-ids.txt"
welcome=
for win in "${visible[@]}"; do
  if [[ $win != "$first" ]]; then welcome=$win; fi
done
test -n "$welcome"
for _ in $(seq 1 80); do
  grep -F 'BLOCK_EMIT add_blank_tab=true' "$tests/mark.log" > "$tests/welcome-renderer-ready.txt" && break
  sleep .25
done
test -s "$tests/welcome-renderer-ready.txt"
xdotool windowactivate --sync "$welcome"
import -window "$welcome" "$tests/keyboard-welcome.png"
# Target the native window manager request by XID so focus changes cannot retarget Close.
wmctrl -i -c "$(printf '0x%x' "$welcome")"
until_count 1
test "${visible[0]}" = "$first"
printf '%s
' "${visible[@]}" > "$tests/primary-survived-welcome-close.txt"
xdotool windowactivate --sync "$first" mousemove --window "$first" 104 12 click 1
sleep .35
import -window root "$tests/view-menu-before-toggle.png"
xdotool mousemove 281 135 click 1
for _ in $(seq 1 60); do
  grep -F 'id=view.toggle-tabbar checked=false' "$tests/mark.log" > "$tests/checkbox-hidden.txt" && break
  sleep .2
done
test -s "$tests/checkbox-hidden.txt"
import -window "$first" "$tests/tab-strip-hidden.png"
xdotool mousemove --window "$first" 104 12 click 1
sleep .35
xdotool mousemove 281 135 click 1
sleep .5
grep 'id=view.toggle-tabbar checked=' "$tests/mark.log" | tail -1 | grep -F 'checked=true' > "$tests/checkbox-shown.txt"
xdotool mousemove --window "$first" 50 75 click 3
sleep .35
import -window root "$tests/native-pin-context-menu.png"
xdotool mousemove 244 139 click 1
sleep .45
xdotool mousemove --window "$first" 50 75 click 3
sleep .35
import -window root "$tests/native-unpin-context-menu.png"
xdotool mousemove 244 139 click 1
sleep .45
xdotool mousemove --window "$first" 50 75 click 3
sleep .35
import -window root "$tests/context-menu-after-unpin.png"
xdotool key Escape
sleep .35
xdotool windowactivate --sync "$first" key --clearmodifiers ctrl+q
for _ in $(seq 1 20); do
  kill -0 "$owner" 2>/dev/null || exit 0
  sleep .25
done
until_count 1
xdotool windowactivate --sync "$first"
sleep .3
xdotool key --clearmodifiers alt+F4
