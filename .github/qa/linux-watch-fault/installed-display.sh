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
blocked="$workspace/Refused Child"
healthy="$workspace/Healthy Child"
export MARK_PROFILE_IDENTIFIER=com.xronocode.mark.qa.linux-watch-fault
prefs="$XDG_CACHE_HOME/$MARK_PROFILE_IDENTIFIER/preferences.json"
mkdir -p "$workspace" "$(dirname "$prefs")"
printf '# Installed watcher refusal control\n' >"$document"
sha256sum "$document" >"$evidence/fixture.sha256"
sha256sum /usr/bin/mark >"$evidence/binary.sha256"
gcc -std=c11 -Wall -Wextra -Werror -fPIC -shared "$recipe/refuse-new-child-watch.c" -ldl -o "$profile/watch-fault.so"
sha256sum "$profile/watch-fault.so" >"$evidence/watch-fault.sha256"
python3 - "$prefs" "$document" "$workspace" <<'PY'
import json
from pathlib import Path
import sys
prefs, document, workspace = sys.argv[1:]
primary = f'{1:032x}'
data = {'restoreSessionOnLaunch': True, 'language': 'en', 'sideBarVisibility': True,
        'autoSave': False, 'spellcheckerEnabled': False,
        'editorSessionsV1': {'version': 1, 'primary': primary, 'records': [
            {'id': primary, 'focusOrder': 1, 'snapshot': {
                'tabs': [document], 'active': document, 'folders': [workspace], 'formats': [],
            }},
        ]}}
Path(prefs).write_text(json.dumps(data))
PY

openbox >"$evidence/openbox.log" 2>&1 &
manager=$!
LD_PRELOAD="$profile/watch-fault.so" MARK_QA_REFUSE_CHILD_WATCH="$blocked" /usr/bin/mark >"$evidence/mark.log" 2>&1 &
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

wait_for_text 'BLOCK_REGISTER_NOTIFY' watcher-registration.txt
grep -F "path=$workspace recursive=true" "$evidence/watcher-registration.txt"
wait_for_text "BLOCK_OPENED path=$document" initial-document.txt
window=$(xdotool search --onlyvisible --pid "$app")
test -n "$window"
xdotool getwindowname "$window" >"$evidence/initial-window.txt"
mkdir "$blocked"
wait_for_text '[MARK_QA][child watch refused once]' rejected-system-call.txt
wait_for_text 'BLOCK_WATCH_FAULT source=' watcher-fault.txt
test "$(wc -l <"$evidence/rejected-system-call.txt")" -eq 1

before=$(grep -Fc 'BLOCK_DEBOUNCE_COALESCE' "$evidence/mark.log" || true)
mkdir "$healthy"
for _ in $(seq 1 80); do
  after=$(grep -Fc 'BLOCK_DEBOUNCE_COALESCE' "$evidence/mark.log" || true)
  if [[ $after -gt $before ]]; then break; fi
  sleep .25
done
test "$after" -gt "$before"
printf '%s\n' "$before" "$after" >"$evidence/recovered-event-count.txt"

# Check a real document operation after the fault as well as watcher delivery.
printf '# Installed editor still accepts files\n' >"$workspace/After Fault.md"
timeout 12 /usr/bin/mark "$workspace/After Fault.md" >>"$evidence/forward.log" 2>&1
wait_for_text "BLOCK_OPENED path=$workspace/After Fault.md" later-document.txt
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
