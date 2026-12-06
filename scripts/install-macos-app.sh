#!/bin/sh
set -eu

usage() {
    echo "usage: $0 [--target universal-apple-darwin|aarch64-apple-darwin|x86_64-apple-darwin]" >&2
}

package_target=${TIPTOPTYP_PACKAGE_TARGET:-universal-apple-darwin}
while [ "$#" -gt 0 ]; do
    case "$1" in
        --target)
            if [ "$#" -lt 2 ]; then usage; exit 2; fi
            package_target=$2
            shift 2
            ;;
        --help|-h) usage; exit 0 ;;
        *) usage; exit 2 ;;
    esac
done
case "$package_target" in
    universal-apple-darwin|aarch64-apple-darwin|x86_64-apple-darwin) ;;
    *) echo "unsupported macOS package target: $package_target" >&2; usage; exit 2 ;;
esac
export TIPTOPTYP_PACKAGE_TARGET="$package_target"

if [ "$(uname -s)" != "Darwin" ]; then
    echo "install-macos-app.sh requires macOS" >&2
    exit 1
fi

# Let Cargo use the repository's macOS runner for the packaging hook and verifier.
unset CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER CARGO_TARGET_X86_64_APPLE_DARWIN_RUNNER

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
applications_dir=${TIPTOPTYP_APPLICATIONS_DIR:-/Applications}
case "$applications_dir" in
    /*) ;;
    *) applications_dir="$(pwd)/$applications_dir" ;;
esac
app_name='tiptoptyp.app'
source_app="$root_dir/target/release/$app_name"
installed_app="$applications_dir/$app_name"

if ! command -v cargo-packager >/dev/null 2>&1; then
    echo "cargo-packager is required; install it with: cargo install cargo-packager --locked" >&2
    exit 1
fi

echo "Building the release app bundle ($package_target)"
(cd "$root_dir" && cargo packager --config "$root_dir/packager-prod.toml" --target "$package_target")

echo "Verifying the packaged app"
(cd "$root_dir" && cargo run --manifest-path xtask/Cargo.toml -- verify-package --target "$package_target")

if [ ! -d "$source_app" ]; then
    echo "packager did not produce $source_app" >&2
    exit 1
fi

source_executable="$source_app/Contents/MacOS/tiptoptyp"
if [ ! -x "$source_executable" ]; then
    echo "packaged app has no runnable executable: $source_executable" >&2
    exit 1
fi

echo "Checking saved settings with the packaged app"
if "$source_executable" --check-settings; then
    :
else
    check_status=$?
    echo "Settings compatibility check failed; the installed app has not been replaced." >&2
    exit "$check_status"
fi

mkdir -p "$applications_dir"
if [ -e "$installed_app" ]; then
    rm -rf -- "$installed_app"
fi
ditto --rsrc --extattr "$source_app" "$installed_app"

echo "Installed $installed_app"
