#!/usr/bin/env bash
# makes the Linux archive for a release: both programs with no path of this computer in them, and the licences
# bash tools/publish.sh <version>
set -euo pipefail
version="${1:?which version?}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# rust and the c compiler each write where a file was into what they build. the last match wins, so the widest goes first
separator=$'\x1f'
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=home$separator--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo$separator--remap-path-prefix=$root=fastspicetify"
export CFLAGS="-ffile-prefix-map=$HOME=home -ffile-prefix-map=$root=fastspicetify"
export CXXFLAGS="$CFLAGS"
export CARGO_PROFILE_RELEASE_STRIP=symbols
bash "$root/build.sh"

name="fastspicetify-$version-linux-x64"
folder="$root/dist/$name"
rm -rf "$folder"
mkdir "$folder"
for program in fastspicetify fastspicetify_cli; do
    if grep -qaF -e "$HOME" -e "$root" "$root/dist/$program"; then
        echo "$program still names a folder of this computer" >&2
        exit 1
    fi
    install -m 755 "$root/dist/$program" "$folder"
done
install -m 644 "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.md" "$folder"
# no name of this computer's user in the archive either
tar -C "$root/dist" --owner=0 --group=0 --numeric-owner -czf "$root/dist/$name.tar.gz" "$name"
rm -rf "$folder"
sha256sum "$root/dist/$name.tar.gz"
