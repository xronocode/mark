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
find_menu_label() {
  local label=$1 receipt=$2
  for _ in $(seq 1 24); do
    import -window root "$tests/$receipt.png"
    tesseract "$tests/$receipt.png" stdout --psm 11 tsv >"$tests/$receipt.tsv" 2>"$tests/$receipt-ocr.log"
    if python3 - "$tests/$receipt.tsv" "$label" "$origin_x" "$origin_y" \
      "$tests/$receipt.png" "$tests/$receipt-cropped-label.txt" "$tests/$receipt-parent-row.txt" <<'PY_MENU'
import csv
from pathlib import Path
import subprocess
import sys

origin_x, origin_y = map(int, sys.argv[3:5])
with open(sys.argv[1], encoding="utf-8", newline="") as stream:
    words = [
        row for row in csv.DictReader(stream, delimiter="\t")
        if row["level"] == "5" and row["text"] and float(row["conf"]) >= 10
        and origin_x - 8 <= int(row["left"]) <= origin_x + 640
        and origin_y + 5 <= int(row["top"]) <= origin_y + 345
    ]
target = sys.argv[2].casefold().split()
found = []
for i in range(len(words) - len(target) + 1):
    part = words[i:i+len(target)]
    if [row["text"].casefold() for row in part] != target:
        continue
    if max(int(row["top"]) for row in part) - min(int(row["top"]) for row in part) > 10:
        continue
    if sum(float(row["conf"]) for row in part) / len(part) < 60:
        continue
    first = part[0]
    found.append((int(first["left"]) + int(first["width"]) // 2,
                  int(first["top"]) + int(first["height"]) // 2))
if not found and target == ['view']:
    # The native parent row can be blank in a screenshot. Identify its
    # position from the neighboring root rows; the next step must still
    # read an exact View submenu command before making an input selection.
    edits = [row for row in words if row['text'].casefold() == 'edit' and float(row['conf']) >= 70]
    windows = [row for row in words if row['text'].casefold() == 'window' and float(row['conf']) >= 70]
    supports = []
    for edit in edits:
        for window in windows:
            x = int(edit['left'])
            y = int(edit['top'])
            gap = int(window['top']) - y
            if abs(x - int(window['left'])) <= 4 and 44 <= gap <= 56:
                supports.append((x+20, y+gap//2+6, x, y, int(window['left']), int(window['top'])))
    if len(supports) == 1:
        x, y, ex, ey, wx, wy = supports[0]
        Path(sys.argv[7]).write_text(f'Edit {ex} {ey} -> View row {x} {y} -> Window {wx} {wy}\n')
        found.append((x,y))
if not found and target == ['toggle', 'tab', 'bar']:
    # The unchecked row can obscure the first word in a full-screen OCR scan.
    # Use the two high-confidence words to locate and reread the whole label.
    for tab, bar in zip(words, words[1:]):
        if ([tab['text'].casefold(), bar['text'].casefold()] != ['tab', 'bar']
                or min(float(row['conf']) for row in (tab, bar)) < 70
                or abs(int(tab['top']) - int(bar['top'])) > 4
                or not 0 < int(bar['left']) - int(tab['left']) < 45):
            continue
        left = max(0, int(tab['left']) - 50)
        top = max(0, min(int(tab['top']), int(bar['top'])) - 6)
        right = int(bar['left']) + int(bar['width']) + 8
        width = right - left
        crop = subprocess.check_output([
            'convert', sys.argv[5], '-crop', f'{width}x20+{left}+{top}',
            '+repage', '-filter', 'point', '-resize', '300%', '-colorspace', 'Gray', 'png:-',
        ])
        label = subprocess.check_output(
            ['tesseract', 'stdin', 'stdout', '--psm', '7'], input=crop, stderr=subprocess.DEVNULL,
        ).decode().strip()
        if label.casefold().split() == target:
            Path(sys.argv[6]).write_text(label + '\n')
            found.append((left + width // 2, top + 10))
if not found and target == ['toggle', 'tab', 'bar'] and Path(sys.argv[5]).name.startswith('toolbar-'):
    sidebar_rows = []
    documents_rows = []
    for first, next_word in zip(words, words[1:]):
        pair = (first['text'].casefold(), next_word['text'].casefold())
        if abs(int(first['top']) - int(next_word['top'])) > 4:
            continue
        if pair == ('toggle', 'sidebar'):
            sidebar_rows.append(first)
        if pair == ('open', 'documents'):
            documents_rows.append(first)
    neighbors = []
    for sidebar in sidebar_rows:
        for documents in documents_rows:
            x = int(sidebar['left'])
            y = int(sidebar['top'])
            gap = int(documents['top']) - y
            if abs(x - int(documents['left'])) <= 5 and 43 <= gap <= 59:
                neighbors.append((x+20, y+gap//2+4, x, y, int(documents['left']), int(documents['top'])))
    if len(neighbors) == 1:
        x,y,sx,sy,dx,dy = neighbors[0]
        Path(sys.argv[7]).write_text(
            f'Toggle Sidebar {sx} {sy} -> Toggle Tab Bar row {x} {y} -> Open documents {dx} {dy}\n'
        )
        found.append((x,y))
if len(found) != 1:
    raise SystemExit(1)
print(*found[0])
PY_MENU
    then return 0
    fi
    sleep .15
  done
  return 1
}

capture_menu_tree() {
  timeout 5 /usr/bin/python3 "$QA_DRIVER_DIR/capture-native-menu-tree.py" \
    "$owner" "$tests/$1-accessibility.json" >"$tests/$1-accessibility.log" 2>&1 || true
}
read_menu_origin() {
  read -r origin_x origin_y < <(
    xdotool getwindowgeometry --shell "$first" |
    awk -F= '$1=="X"{x=$2} $1=="Y"{y=$2} END{if(x!="" && y!="") print x,y}'
  )
  printf '%s %s\n' "$origin_x" "$origin_y" > "$tests/menu-scan-origin.txt"
}
capture_toolbar_inventory() {
  local phase=$1 view x y
  xdotool windowactivate --sync "$first" mousemove --window "$first" 29 41 click 1
  view=$(find_menu_label View "toolbar-ab-$phase-root")
  read -r x y <<<"$view"
  capture_menu_tree "toolbar-ab-$phase-root"
  xdotool mousemove "$x" "$y"
  find_menu_label 'Toggle Tab Bar' "toolbar-ab-$phase-view" > "$tests/toolbar-ab-$phase-view-position.txt"
  capture_menu_tree "toolbar-ab-$phase-view"
  xdotool key Escape Escape
  sleep .5
}
until_count 1
xdotool getwindowgeometry "$first" > "$tests/primary-geometry.txt"
grep -q 'Geometry: 1024x768' "$tests/primary-geometry.txt"
read_menu_origin
capture_toolbar_inventory before-peer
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
read_menu_origin
capture_toolbar_inventory after-peer-close
click_menu_label() {
  local position x y
  position=$(find_menu_label "$1" "$2")
  read -r x y <<<"$position"
  xdotool mousemove "$x" "$y" click 1
}

xdotool windowactivate --sync "$first" mousemove --window "$first" 104 12 click 1
click_menu_label 'Toggle Tab Bar' view-menu-before-toggle
for _ in $(seq 1 60); do
  grep -F 'id=view.toggle-tabbar checked=false' "$tests/mark.log" > "$tests/checkbox-hidden.txt" && break
  sleep .2
done
test -s "$tests/checkbox-hidden.txt"
import -window "$first" "$tests/tab-strip-hidden.png"
xdotool mousemove --window "$first" 104 12 click 1
click_menu_label 'Toggle Tab Bar' view-menu-before-show
for _ in $(seq 1 60); do
  if grep -F 'id=view.toggle-tabbar checked=' "$tests/mark.log" | tail -1 |
    grep -F 'checked=true' > "$tests/checkbox-shown.txt"
  then break
  fi
  sleep .2
done
test -s "$tests/checkbox-shown.txt"
xdotool mousemove --window "$first" 50 75 click 3
click_menu_label 'Add to Pinned' native-pin-context-menu
sleep .4
xdotool mousemove --window "$first" 50 75 click 3
click_menu_label 'Remove from Pinned' native-unpin-context-menu
sleep .4
xdotool mousemove --window "$first" 50 75 click 3
find_menu_label 'Add to Pinned' context-menu-after-unpin > "$tests/unpin-result-position.txt"
xdotool key Escape
sleep .4
toolbar_view_toggle() {
  local phase=$1 view toggle
  xdotool windowactivate --sync "$first" mousemove --window "$first" 29 41 click 1
  view=$(find_menu_label View "toolbar-$phase-view")
  local vx vy
  read -r vx vy <<<"$view"
  capture_menu_tree "toolbar-$phase-view"
  xdotool mousemove "$vx" "$vy"
  toggle=$(find_menu_label 'Toggle Tab Bar' "toolbar-$phase-toggle")
  local tx ty
  read -r tx ty <<<"$toggle"
  capture_menu_tree "toolbar-$phase-toggle"
  xdotool mousemove "$tx" "$ty" click 1
  if [[ $phase == hide ]]; then
    checked=false
  else
    checked=true
  fi
  for _ in $(seq 1 45); do
    if grep -F 'id=view.toggle-tabbar checked=' "$tests/mark.log" | tail -1 |
      grep -F "checked=$checked" >"$tests/toolbar-$phase-committed.txt"
    then return 0
    fi
    sleep .2
  done
  return 1
}
toolbar_view_toggle hide
toolbar_view_toggle show
/usr/bin/python3 "$QA_DRIVER_DIR/compare-native-popup-labels.py" "$tests"
printf 'Toolbar native app menu selected View -> Toggle Tab Bar in both directions.\n' >"$tests/toolbar-app-menu-result.txt"
xdotool windowactivate --sync "$first" key --clearmodifiers ctrl+q
for _ in $(seq 1 20); do
  kill -0 "$owner" 2>/dev/null || exit 0
  sleep .25
done
until_count 1
xdotool windowactivate --sync "$first"
sleep .3
xdotool key --clearmodifiers alt+F4
