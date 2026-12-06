#!/usr/bin/env bash
set -euo pipefail

evidence=$1
recipe=$(dirname "$2")
profile=$(mktemp -d)
export XDG_CONFIG_HOME="$profile/config" XDG_CACHE_HOME="$profile/cache" XDG_DATA_HOME="$profile/data"
export XDG_STATE_HOME="$profile/state" XDG_RUNTIME_DIR="$profile/runtime"
export LLVM_PROFILE_FILE="$evidence/native-%m-%p.profraw" NO_AT_BRIDGE=0
mkdir -m 700 "$XDG_RUNTIME_DIR"

app=
manager=
cleanup() {
  local status=$?
  trap - EXIT
  if [[ -n $app ]] && kill -0 "$app" 2>/dev/null; then
    local window
    local -a live
    mapfile -t live < <(xdotool search --onlyvisible --pid "$app" 2>/dev/null || true)
    for window in "${live[@]}"; do
      xdotool windowactivate --sync "$window" key --clearmodifiers alt+F4 || true
    done
    for _ in $(seq 1 32); do
      if ! kill -0 "$app" 2>/dev/null; then break; fi
      sleep .25
    done
    if kill -0 "$app" 2>/dev/null; then
      echo 'Normal Quit did not stop the installed test editor.' >>"$evidence/cleanup.txt"
      status=1
    else
      wait "$app" || status=1
    fi
  fi
  if [[ -n $manager ]]; then
    kill "$manager" 2>/dev/null || true
    wait "$manager" 2>/dev/null || true
  fi
  rm -rf -- "$profile"
  test ! -e "$profile" || status=1
  exit "$status"
}
trap cleanup EXIT

ip -json link show >"$evidence/native-test-links.json"
ip -json -4 route show table main >"$evidence/native-test-ipv4-routes.json"
ip -json -6 route show table main >"$evidence/native-test-ipv6-routes.json"
python3 - "$evidence" <<'PY'
import json
from pathlib import Path
import sys
root = Path(sys.argv[1])
assert [item['ifname'] for item in json.loads((root/'native-test-links.json').read_text())] == ['lo']
for version in ('ipv4', 'ipv6'):
    assert not json.loads((root/f'native-test-{version}-routes.json').read_text())
PY
printf '{}\n' >"$evidence/native-test-network.json"

workspace="$profile/Fixture workspace"
document="$workspace/Watched Source.md"
recovery_dir="$profile/Recovery documents"
recovery_file="$recovery_dir/After Fault.md"
export MARK_PROFILE_IDENTIFIER=com.xronocode.mark.qa.linux-watch-start-shortcut
prefs="$XDG_CACHE_HOME/$MARK_PROFILE_IDENTIFIER/preferences.json"
mkdir -p "$workspace" "$recovery_dir" "$(dirname "$prefs")"
printf '# Installed watcher startup refusal and global shortcut control\n' >"$document"
sha256sum "$document" >"$evidence/fixture.sha256"
sha256sum /usr/bin/mark >"$evidence/binary.sha256"
gcc -std=c11 -Wall -Wextra -Werror -fPIC -shared "$recipe/refuse-watcher-init.c" -ldl -o "$profile/watch-fault.so"
sha256sum "$profile/watch-fault.so" >"$evidence/watch-fault.sha256"
python3 - "$prefs" "$document" "$workspace" <<'PY'
import json
from pathlib import Path
import sys
prefs, document, workspace = sys.argv[1:]
primary = f'{1:032x}'
data = {'restoreSessionOnLaunch': True, 'language': 'en', 'sideBarVisibility': True,
        'autoSave': False, 'liveReload': True, 'spellcheckerEnabled': False,
        'editorSessionsV1': {'version': 1, 'primary': primary, 'records': [
            {'id': primary, 'focusOrder': 1, 'snapshot': {
                'tabs': [document], 'active': document, 'folders': [workspace], 'formats': [],
            }},
        ]}}
Path(prefs).write_text(json.dumps(data))
PY

nm -S /usr/bin/mark | awk '$4 ~ /m013b.*watch.*11start_group$/ {print $1, $2, $4}' > "$evidence/start-group-symbol.txt"
python3 - "$evidence/start-group-symbol.txt" <<'PY_SYMBOL' > "$evidence/start-group-range.txt"
from pathlib import Path
import sys
rows = Path(sys.argv[1]).read_text().splitlines()
assert len(rows)==1, rows
low, size, _ = rows[0].split()
begin, length = int(low,16),int(size,16)
assert length>0
print(f'{begin:x} {begin+length:x}')
PY_SYMBOL
read -r low high < "$evidence/start-group-range.txt"
openbox >"$evidence/openbox.log" 2>&1 &
manager=$!
LD_PRELOAD="$profile/watch-fault.so" MARK_QA_WATCH_GROUP_LOW="$low" MARK_QA_WATCH_GROUP_HIGH="$high" /usr/bin/mark >"$evidence/mark.log" 2>&1 &
app=$!
printf '%s\n' "$app" >"$evidence/pid.txt"

wait_for_text() {
  local expression=$1
  local output=$2
  for _ in $(seq 1 120); do
    if grep -F -- "$expression" "$evidence/mark.log" >"$evidence/$output"; then return 0; fi
    if ! kill -0 "$app" 2>/dev/null; then break; fi
    sleep .25
  done
  printf 'Timed out waiting for %s\n' "$expression" >&2
  return 1
}

wait_for_text '[MARK_QA][refused watcher init once]' rejected-system-call.txt
wait_for_text "BLOCK_OPENED path=$document" initial-document.txt
wait_for_text 'BLOCK_DRAIN_COMPLETE' primary-ready.txt
wait_for_text 'MT_WATCH_START_FAILED' startup-error.txt
grep -F "SUBSCRIBE_FAILED] root=$workspace" "$evidence/startup-error.txt"
if grep -F 'BLOCK_REGISTER_NOTIFY sub_id=w-00000001 ' "$evidence/mark.log"; then exit 1; fi
window=$(xdotool search --onlyvisible --pid "$app")
test -n "$window"
xdotool getwindowname "$window" > "$evidence/initial-window.txt"
wait_for_text '[Shortcuts][register_global][BLOCK_OK shortcut=CmdOrCtrl+Shift+M cmd=app.show-window]' shortcut-registration.txt
xdotool windowminimize --sync "$window"
if xdotool search --onlyvisible --pid "$app" > "$evidence/minimized-window.txt"; then exit 1; fi
xdotool key --clearmodifiers ctrl+shift+m
wait_for_text '[Shortcuts][on_global_fired][BLOCK_DISPATCH shortcut=CmdOrCtrl+Shift+M cmd=app.show-window]' shortcut-dispatched.txt
for _ in $(seq 1 60); do
  if [[ $(xdotool search --onlyvisible --pid "$app" 2>/dev/null || true) == "$window" ]] &&
     [[ $(xdotool getactivewindow 2>/dev/null || true) == "$window" ]]; then break; fi
  sleep .25
done
[[ $(xdotool search --onlyvisible --pid "$app") == "$window" ]]
[[ $(xdotool getactivewindow) == "$window" ]]
printf '%s
' "$window" > "$evidence/restored-window.txt"
printf '# New file after the watcher refused startup
' > "$recovery_file"
timeout 12 /usr/bin/mark "$recovery_file" >> "$evidence/forward.log" 2>&1
wait_for_text "BLOCK_OPENED path=$recovery_file" later-document.txt
for _ in $(seq 1 60); do
  grep -F 'BLOCK_REGISTER_NOTIFY ' "$evidence/mark.log" | grep -F "path=$recovery_dir recursive=false" > "$evidence/new-file-watcher.txt" && break
  sleep .25
done
test -s "$evidence/new-file-watcher.txt"
printf '# The recovered watcher read this external edit\n' >"$recovery_file"
wait_for_text 'BLOCK_LIVE_RELOAD path=After Fault.md source=disk' recovery-reloaded.txt
test "$(grep -Fc '[MARK_QA][refused watcher init once]' "$evidence/mark.log")" -eq 1
test "$(grep -Fc '[Shortcuts][on_global_fired][BLOCK_DISPATCH shortcut=CmdOrCtrl+Shift+M cmd=app.show-window]' "$evidence/mark.log")" -eq 1
test "$(xdotool search --onlyvisible --pid "$app")" = "$window"
xdotool windowactivate --sync "$window" key --clearmodifiers ctrl+q
for _ in $(seq 1 32); do
  if ! kill -0 "$app" 2>/dev/null; then break; fi
  sleep .25
done
if kill -0 "$app" 2>/dev/null; then
  xdotool windowactivate --sync "$window" key --clearmodifiers alt+F4
fi
for _ in $(seq 1 32); do
  if ! kill -0 "$app" 2>/dev/null; then break; fi
  sleep .25
done
if kill -0 "$app" 2>/dev/null; then
  echo 'Installed application did not quit.' >&2
  exit 1
fi
wait "$app"
test -z "$(xdotool search --onlyvisible --pid "$app" 2>/dev/null || true)"
sha256sum --check "$evidence/fixture.sha256" >"$evidence/verified-bytes.txt"
printf 'Closed by native input.\n' >"$evidence/cleanup.txt"
