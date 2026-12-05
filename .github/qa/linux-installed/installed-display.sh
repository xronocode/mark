#!/usr/bin/env bash
set -euo pipefail
evidence=$1
driver_path=$2
trap 'printf "Installed UI setup stopped at line %s\n" "$LINENO" >&2' ERR
# Netlink queries reflect the current network namespace. The system's
# existing sysfs mount can still expose the host's interface names.
ip -json link show >"$evidence/native-test-links.json"
ip -json -4 route show table main >"$evidence/native-test-ipv4-routes.json"
ip -json -6 route show table main >"$evidence/native-test-ipv6-routes.json"
python3 - "$evidence" <<'PY_NETWORK'
import json
import pathlib
import sys

evidence = pathlib.Path(sys.argv[1])
def read(name):
    return json.loads((evidence / name).read_text())
interfaces = read("native-test-links.json")
assert [interface["ifname"] for interface in interfaces] == ["lo"], interfaces
assert not read("native-test-ipv4-routes.json")
assert not read("native-test-ipv6-routes.json")
PY_NETWORK
printf '{}\n' >"$evidence/native-test-network.json"
profile=$(mktemp -d /tmp/mark-multiwindow.XXXXXX)
export XDG_CONFIG_HOME="$profile/config" XDG_CACHE_HOME="$profile/cache" XDG_DATA_HOME="$profile/data"
export XDG_STATE_HOME="$profile/state" XDG_RUNTIME_DIR="$profile/runtime"
mkdir -m 700 "$XDG_RUNTIME_DIR"
export LLVM_PROFILE_FILE="$evidence"/native-%m-%p.profraw
export NO_AT_BRIDGE=0
export QA_DRIVER_DIR="$(dirname "$driver_path")"
openbox >"$evidence"/openbox.log 2>&1 &
manager=$!
app=''
# Called by the EXIT trap.
# shellcheck disable=SC2329
cleanup() {
  rc=$?
  trap - EXIT
  if [[ -n $app ]] && kill -0 "$app" 2>/dev/null; then
    mapfile -t live < <(xdotool search --onlyvisible --pid "$app" || true)
    for window in "${live[@]}"; do
      xdotool windowactivate --sync "$window" key --clearmodifiers alt+F4 || true
    done
    for _ in $(seq 1 12); do
      kill -0 "$app" 2>/dev/null || break
      sleep 1
    done
    if kill -0 "$app" 2>/dev/null; then
      echo 'Normal close did not stop the owned process' >> "$evidence"/cleanup.txt
      rc=1
    fi
  fi
  if [[ -n ${driver:-} ]]; then wait "$driver" || rc=1; fi
  kill "$manager" 2>/dev/null || true
  wait "$manager" 2>/dev/null || true
  rm -rf -- "$profile"
  test ! -e "$profile" || rc=1
  exit "$rc"
}
trap cleanup EXIT
fixture="$profile/Primary.md"
printf '# Linux Multiwindow QA\n\nSaved primary document.\n' > "$fixture"
sha256sum "$fixture" > "$evidence"/fixture.sha256
sha256sum /usr/bin/mark > "$evidence"/binary.sha256
printf '%s\n' com.xronocode.mark > "$evidence"/identity.txt
(bash -c 'printf "%s\n" "$$" > "$1/pid.txt"; exec /usr/bin/mark "$2"' _ "$evidence" "$fixture") >"$evidence"/mark.log 2>&1 &
app=$!
wait_windows() {
  local expected=$1
  for _ in $(seq 1 50); do
    mapfile -t windows < <(xdotool search --onlyvisible --pid "$app" 2>/dev/null || true)
    if [[ ${#windows[@]} == "$expected" ]]; then return 0; fi
    sleep 0.3
  done
  return 1
}
wait_windows 1
first=${windows[0]}
printf '%s\n' "$first" > "$evidence"/initial-window.txt
xdotool windowactivate --sync "$first"
sleep 2
import -window "$first" "$evidence"/primary-before.png
printf '%s\n' "$DISPLAY" > "$evidence"/display.txt
printf '%s\n' 'ready' > "$evidence"/gui-ready.txt
owner="$app" first="$first" tests="$evidence" bash "$driver_path" >"$evidence"/native-drive.log 2>&1 &
driver=$!
for _ in $(seq 1 120); do
  if [[ -n $driver ]] && ! kill -0 "$driver" 2>/dev/null; then
    wait "$driver"
    driver=
  fi
  if ! kill -0 "$app" 2>/dev/null; then
    wait "$app"
    sha256sum --check "$evidence"/fixture.sha256 > "$evidence"/verified-bytes.txt
    printf 'Closed by native input.\n' > "$evidence"/cleanup.txt
    exit 0
  fi
  sleep 1
done
printf 'Native controller exceeded its time limit.\n' >&2
exit 1
