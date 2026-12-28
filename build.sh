#!/usr/bin/env bash
# makes dist/fastspicetify (with Spicetify themes) and dist/fastspicetify_cli on Linux from a clean spotifast
# bash build.sh [--demo]
set -euo pipefail
version=0.19.0
root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [ ! -d "$root/spotifast" ]; then
    git clone --depth 1 --branch "v$version" -c core.autocrlf=false https://github.com/crmne/spotifast.git "$root/spotifast"
    # without the patch it would build the original app the next time
    git -C "$root/spotifast" apply "$root/patches/spotifast-$version.patch" || { rm -rf "$root/spotifast"; exit 1; }
fi

# milkdrop needs more libraries, and is left out on Windows too
features=(--no-default-features)
if [ "${1:-}" = --demo ]; then
    features+=(--features demo)
fi
(cd "$root/spotifast" && cargo build --release --target-dir "$root/spotifast/target" "${features[@]}")
(cd "$root/engine" && cargo build --release --target-dir "$root/engine/target")

mkdir -p "$root/dist"
# spotifast's updater only replaces a file named spotifast
install -m 755 "$root/spotifast/target/release/spotifast" "$root/dist/fastspicetify"
install -m 755 "$root/engine/target/release/fastspicetify_cli" "$root/dist/fastspicetify_cli"
echo "done: $root/dist"
