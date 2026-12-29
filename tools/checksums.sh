#!/usr/bin/env bash
# makes dist/checksums.txt, which the app checks an update against. upload it with both packages
# bash tools/checksums.sh <version>
set -euo pipefail
version="${1:?which version?}"
cd "$(dirname "${BASH_SOURCE[0]}")/../dist"
sha256sum "fastspicetify-v$version-x86_64-pc-windows-msvc.zip" "fastspicetify-v$version-x86_64-unknown-linux-gnu.tar.gz" > checksums.new
mv checksums.new checksums.txt
cat checksums.txt
