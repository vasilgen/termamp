#!/bin/sh
# Builds the terminal app and packs it for people without Rust:
#
#     scripts/package.sh                          for this computer
#     scripts/package.sh x86_64-apple-darwin      for another system
#
# It makes dist/termamp-<system>.tar.gz (a .zip for Windows) and its SHA-256 beside it. The
# archive holds a folder, termamp, with the program and the licences. The install scripts
# (web/install.sh, web/install.ps1), Homebrew and Scoop download these by name.
set -eu
cd "$(dirname "$0")/.."

target=${1:-$(rustc -vV | sed -n 's/^host: //p')}
name="termamp-$target"
export MACOSX_DEPLOYMENT_TARGET=11.0 # the oldest macOS it runs on

cargo build --profile dist --locked -p termamp --target "$target"

# Put the files together in a scratch folder, then pack that.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p dist "$stage/termamp"
cp LICENSE THIRD-PARTY-LICENSES.txt "$stage/termamp/"
case $target in
*windows*)
    cp "target/$target/dist/termamp.exe" "$stage/termamp/"
    archive=$name.zip
    rm -f "dist/$archive"
    dist=$(pwd)/dist
    (cd "$stage" && 7z a -bso0 "$dist/$archive" termamp)
    ;;
*)
    cp "target/$target/dist/termamp" "$stage/termamp/"
    archive=$name.tar.gz
    # Without macOS's hidden file attributes: they mean nothing on other people's Macs.
    case $target in *apple*) plain="--no-xattrs --no-mac-metadata" ;; *) plain= ;; esac
    # shellcheck disable=SC2086 # two options, or none
    tar $plain -czf "dist/$archive" -C "$stage" termamp
    ;;
esac

cd dist
if command -v sha256sum >/dev/null; then sha256sum "$archive"; else shasum -a 256 "$archive"; fi >"$archive.sha256"
cat "$archive.sha256"
