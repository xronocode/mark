#!/usr/bin/env bash
set -euo pipefail
recipe=$1
evidence=$2
revision=26216c17f9a93fbb3f8872e34efa5ff1ccf67f77
tree=dad9622016b1ea2e0b7a4343a4ae676e32589923
test "$(git rev-parse HEAD)" = "$revision"
test "$(git rev-parse 'HEAD^{tree}')" = "$tree"
test -z "$(git status --porcelain)"
test "$(uname -m)" = aarch64
mkdir "$evidence"
printf '%s\n' "$revision" "$tree" >"$evidence/source.txt"
target="$(mktemp -d "${RUNNER_TEMP:?}/mark-policy-target.XXXXXX")"
module=src-tauri/src/m001_editor_sessions.rs
original="$target/candidate-sessions.rs"
cp "$module" "$original"
cleanup() {
  local code=$?
  trap - EXIT
  cp "$original" "$module" || code=1
  rm -rf -- "$target"
  if [[ -e $target || -n $(git status --porcelain) ]]; then code=1; fi
  printf '%s\n' "$code" >"$evidence/exit.txt"
  exit "$code"
}
trap cleanup EXIT
sha256sum "$module" "$recipe/sessions-test-append.rs" >"$evidence/inputs.sha256"
cat "$recipe/sessions-test-append.rs" >>"$module"
head -c "$(wc -c <"$original")" "$module" | cmp - "$original"
test "$(git diff --name-only)" = "$module"
rustc -vV >"$evidence/toolchain.txt"
npm ci --no-audit --no-fund
npm run build
cargo fetch --locked --target aarch64-unknown-linux-gnu
export CARGO_TARGET_DIR="$target"
export CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=3 CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0
export RUSTC_BOOTSTRAP=1 RUSTFLAGS='-C instrument-coverage -Z coverage-options=branch'
export LLVM_PROFILE_FILE="$target/build-%m-%p.profraw"
cargo test --manifest-path src-tauri/Cargo.toml --locked --bin mark --no-run --message-format=json >"$evidence/build.jsonl"
binary=$(jq -r 'select(.reason=="compiler-artifact" and .target.name=="mark" and .profile.test and .executable!=null)|.executable' "$evidence/build.jsonl")
test -x "$binary"
case "$binary" in "$target"/*) ;; *) exit 1;; esac
sha256sum "$binary" >"$evidence/test-image.sha256"
# The owning runner user captures test output.
# shellcheck disable=SC2024
sudo unshare --net --fork -- runuser -u "$(id -un)" -- dbus-run-session -- xvfb-run -a   bash -c 'printf "%s\n" "$$" >"$1/process.txt"; export LLVM_PROFILE_FILE="$1/run-%m-%p.profraw"; exec "$2" release_linux_poisoned_session_delivery_ --test-threads=1'   qa "$evidence" "$binary" >"$evidence/tests.log" 2>&1
grep -F '1 passed; 0 failed; 0 ignored' "$evidence/tests.log"
if kill -0 "$(cat "$evidence/process.txt")" 2>/dev/null; then exit 1; fi
llvm="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | awk '/^host:/ {print $2}')/bin"
"$llvm/llvm-profdata" merge -sparse "$evidence"/run-*.profraw -o "$evidence/native.profdata"
"$llvm/llvm-cov" export "$binary" -instr-profile="$evidence/native.profdata" >"$evidence/coverage.json"
jq -e '[.data[].functions[] | select(.filenames[0]|endswith("/src-tauri/src/m001_editor_sessions.rs"))
        | select((.regions[0][0]==292 or .regions[0][0]==304) and (.name|contains("NC"))) | select(.count>0)]
        | map(.regions[0][0]) | unique == [292,304]' "$evidence/coverage.json"
