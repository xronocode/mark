#!/usr/bin/env bash
set -exuo pipefail
owner=${owner:?}
tests=${tests:?}
wait_until() {
  for _ in $(seq 1 80); do
    if "$@"; then return 0; fi
    sleep .2
  done
  return 1
}
window_count() {
  mapfile -t visible < <(xdotool search --onlyvisible --pid "$owner" 2>/dev/null || true)
  [[ ${#visible[@]} == "$1" ]]
}
drain_count() {
  [[ $(grep -Fc 'BLOCK_DRAIN_COMPLETE' "$tests/mark.log") -ge $1 ]]
}
open_peer() {
  xdotool windowactivate --sync "$first" key --clearmodifiers ctrl+shift+n
  wait_until window_count 2
  for window in "${visible[@]}"; do
    if [[ $window != "$first" ]]; then peer=$window; fi
  done
  test -n "$peer"
  wait_until drain_count "$1"
}
log_marker='[m001][editor_windows][BLOCK_DETACH_MENU_FAILED reason=runtime error: failed to send message to the webview]'
wait_until window_count 1
first=${visible[0]}
wait_until drain_count 1
open_peer 2
first_peer=$peer
touch "$tests/arm-gtk-detach"
wmctrl -i -c "$(printf '0x%x' "$first_peer")"
wait_until test -s "$tests/gtk-transport-fault.json"
wait_until grep -F "$log_marker" "$tests/mark.log"
wait_until window_count 1
[[ ${visible[0]} == "$first" ]]
printf '%s %s %s\n' "$first" "$first_peer" "${visible[0]}" > "$tests/primary-survived-failed-detach.txt"
peer=
open_peer 3
[[ $peer != "$first_peer" && $peer != "$first" ]]
wmctrl -i -c "$(printf '0x%x' "$peer")"
wait_until window_count 1
[[ ${visible[0]} == "$first" ]]
[[ $(grep -Fc "$log_marker" "$tests/mark.log") == 1 ]]
printf '%s %s %s\n' "$first" "$peer" "${visible[0]}" > "$tests/primary-survived-control-close.txt"
xdotool windowactivate --sync "$first" key --clearmodifiers ctrl+q
for _ in $(seq 1 20); do
  kill -0 "$owner" 2>/dev/null || exit 0
  sleep .2
done
wmctrl -i -c "$(printf '0x%x' "$first")"
