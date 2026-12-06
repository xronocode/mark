#!/usr/bin/env bash
set -euo pipefail
recipe=$1
evidence=$2
watch_recipe=$3
gtk_recipe=$4
revision=26216c17f9a93fbb3f8872e34efa5ff1ccf67f77
tree=dad9622016b1ea2e0b7a4343a4ae676e32589923
test "$(git rev-parse HEAD)" = "$revision"
test "$(git rev-parse 'HEAD^{tree}')" = "$tree"
test -z "$(git status --porcelain)"
test "$(uname -m)" = aarch64
mkdir "$evidence"
printf '%s\n' "$revision" "$tree" >"$evidence/source.txt"
rustc -vV >"$evidence/toolchain.txt"
bundle_dir=$(mktemp -d "${RUNNER_TEMP:?}/mark-bundle.XXXXXX")
package="$bundle_dir/mark-installed-candidate.deb"
installed=0
package_name=mark
cleanup() {
  local rc=$?
  trap - EXIT
  if [[ $installed == 1 ]]; then
    # Redirect output as the owning runner user.
    # shellcheck disable=SC2024
    sudo dpkg --purge "$package_name" >>"$evidence/cleanup-package.log" 2>&1 || rc=1
  fi
  rm -rf -- "$bundle_dir" "$CARGO_TARGET_DIR"
  if [[ -e /usr/bin/mark || -e $bundle_dir || -e $CARGO_TARGET_DIR ]]; then rc=1; fi
  printf '%s\n' "$rc" >"$evidence/exit.txt"
  exit "$rc"
}
export CARGO_TARGET_DIR="$bundle_dir/target"
trap cleanup EXIT
test ! -e /usr/bin/mark
sha256sum Cargo.lock >"$evidence/Cargo.lock.sha256"
npm ci --no-audit --no-fund
cargo fetch --locked --target aarch64-unknown-linux-gnu
export CARGO_NET_OFFLINE=true RUSTC_BOOTSTRAP=1
export RUSTFLAGS='-C instrument-coverage -Z coverage-options=branch'
export CARGO_BUILD_JOBS=3 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
npm run tauri build -- --debug --bundles deb --config '{"bundle":{"createUpdaterArtifacts":false}}' -- --locked
sha256sum --check "$evidence/Cargo.lock.sha256"
mapfile -t bundles < <(find "$CARGO_TARGET_DIR" -name '*.deb' -type f)
test "${#bundles[@]}" = 1
mv -- "${bundles[0]}" "$package"
test "$(dpkg-deb -f "$package" Architecture)" = arm64
sha256sum "$package" >"$evidence/package.sha256"
package_name=$(dpkg-deb -f "$package" Package)
test "$package_name" = mark
if dpkg-query -s "$package_name" >/dev/null 2>&1; then
  echo "Package already present on the QA runner" >&2
  exit 1
fi
installed=1
dpkg-deb --extract "$package" "$bundle_dir/embedded"
embedded="$bundle_dir/embedded/usr/bin/mark"
test -f "$embedded"
test ! -L "$embedded"
sha256sum "$embedded" >"$evidence/embedded-binary.sha256"
sudo dpkg -i "$package"
llvm="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | awk '/^host:/ {print $2}')/bin"
run_installed_case() {
  local case_recipe=$1
  local case_artifacts=$2
  local profile
  local -a profiles
  mkdir "$case_artifacts"
  cp "$evidence/source.txt" "$case_artifacts/source.txt"
  sudo unshare --net --fork -- runuser -u "$(id -un)" -- dbus-run-session -- \
    xvfb-run -a -s '-screen 0 1280x900x24' bash "$case_recipe/installed-display.sh" "$case_artifacts" "$case_recipe/native-drive.sh"
  test "$(cut -d' ' -f1 "$case_artifacts/binary.sha256")" = "$(cut -d' ' -f1 "$evidence/embedded-binary.sha256")"
  mapfile -t profiles < <(find "$case_artifacts" -maxdepth 1 -type f -name '*.profraw' -print)
  test "${#profiles[@]}" -gt 0
  profile="$case_artifacts/native.profdata"
  "$llvm/llvm-profdata" merge -sparse "${profiles[@]}" -o "$profile"
  "$llvm/llvm-cov" export /usr/bin/mark -instr-profile="$profile" >"$case_artifacts/native-gui.json"
}
run_installed_case "$recipe" "$evidence/toolbar"
run_installed_case "$watch_recipe" "$evidence/watcher"
run_installed_case "$gtk_recipe" "$evidence/gtk-detach"
sha256sum --check "$evidence/package.sha256"
