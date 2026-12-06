#!/usr/bin/env bash
set -euo pipefail
evidence=$1
driver=$2
export QA_GTK_EVIDENCE="$evidence"
ip -json link show > "$evidence/native-test-links.json"
python3 - "$evidence/native-test-links.json" <<'PY'
from pathlib import Path
import json
import sys

assert [link["ifname"] for link in json.loads(Path(sys.argv[1]).read_text())] == ["lo"]
PY
profile=$(mktemp -d)
export XDG_CONFIG_HOME="$profile/config" XDG_CACHE_HOME="$profile/cache" XDG_DATA_HOME="$profile/data"
export XDG_STATE_HOME="$profile/state" XDG_RUNTIME_DIR="$profile/runtime" NO_AT_BRIDGE=0
export LLVM_PROFILE_FILE="$evidence/native-%m-%p.profraw"
mkdir -m 700 "$XDG_RUNTIME_DIR"
export LC_ALL=C.utf8
app=
debugger=
manager=
cleanup() {
  local rc=$?
  local window
  trap - EXIT
  rm -f "$evidence/arm-gtk-detach"
  if [[ -n $app ]] && kill -0 "$app" 2>/dev/null; then
    while read -r window; do
      wmctrl -i -c "$(printf '0x%x' "$window")" || true
    done < <(xdotool search --onlyvisible --pid "$app" 2>/dev/null || true)
    for _ in $(seq 1 40); do
      kill -0 "$app" 2>/dev/null || break
      sleep .25
    done
    if kill -0 "$app" 2>/dev/null; then
      echo 'The owned editor required termination after native close timed out.' >> "$evidence/cleanup.txt"
      kill -TERM "$app" || true
      rc=1
    fi
  fi
  if [[ -n $debugger ]]; then wait "$debugger" || rc=1; fi
  if [[ -n $manager ]]; then kill "$manager" 2>/dev/null || true; wait "$manager" 2>/dev/null || true; fi
  rm -rf -- "$profile"
  test ! -e "$profile" || rc=1
  if [[ -n $app ]] && kill -0 "$app" 2>/dev/null; then rc=1; fi
  printf '%s\n' "$rc" > "$evidence/display-exit.txt"
  exit "$rc"
}
trap cleanup EXIT
openbox > "$evidence/openbox.log" 2>&1 &
manager=$!
fixture="$profile/Primary.md"
printf '# Linux GTK detach QA\n\nSaved primary document.\n' > "$fixture"
sha256sum "$fixture" > "$evidence/fixture.sha256"
sha256sum /usr/bin/mark > "$evidence/binary.sha256"
nm -n /usr/bin/mark | awk '/ [tT] / && (/21destroy_editor_window$/ || /crossbeam_channel.*4list.*tauri_runtime_wry7Message.*10start_send/) {print $NF}' > "$evidence/installed-symbols.txt"
test -s "$evidence/installed-symbols.txt"
gdb --nx --batch -x "$(dirname "$driver")/dispatch-refusal.py" --args /usr/bin/mark "$fixture" > "$evidence/mark.log" 2>&1 &
debugger=$!
for _ in $(seq 1 70); do
  [[ -s $evidence/pid.txt ]] && break
  kill -0 "$debugger" || exit 1
  sleep .2
done
app=$(cat "$evidence/pid.txt")
kill -0 "$app"
owner="$app" tests="$evidence" bash "$driver" > "$evidence/native-drive.log" 2>&1
for _ in $(seq 1 60); do
  kill -0 "$app" 2>/dev/null || break
  sleep .25
done
if kill -0 "$app" 2>/dev/null; then exit 1; fi
wait "$debugger"
debugger=
grep -F 'exited normally' "$evidence/mark.log" > "$evidence/normal-process-exit.txt"
sha256sum --check "$evidence/fixture.sha256" > "$evidence/verified-bytes.txt"
printf 'Closed by native input.\n' > "$evidence/cleanup.txt"
