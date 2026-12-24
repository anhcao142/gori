#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."

certificate=513C9E1A6DFAE26A6740BBE98CDF8E906F353CE9

fail() {
    echo "$1" >&2
    exit 1
}

changes=$(git status --porcelain)
if [[ -n "$changes" ]]; then
    fail "The working tree has changes. Commit them first."
fi

if [[ "$(git branch --show-current)" != main ]]; then
    fail "Releases are made from main only."
fi

git fetch --quiet origin main
commit=$(git rev-parse HEAD)
if [[ "$commit" != "$(git rev-parse origin/main)" ]]; then
    fail "HEAD is not origin/main. Pull or push first."
fi

identities=$(security find-identity -p codesigning)
if [[ "$identities" != *"$certificate"* ]]; then
    fail "The signing certificate $certificate is not in the keychain."
fi

scripts/bundle.sh

version=$(cargo pkgid -p gori | sed 's/.*[#@]//')
archive=target/Gori.zip
rm -f "$archive"
/usr/bin/ditto -c -k --keepParent target/Gori.app "$archive"

gh release create "v$version" "$archive" --target "$commit" --title "Gori $version" --generate-notes
