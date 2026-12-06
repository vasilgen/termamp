#!/bin/sh
# Builds termamp and packs it for Mac users without Rust: on an Apple Silicon Mac,
# dist/termamp-macos-arm64.tar.gz, and its SHA-256 beside it. Upload both to the GitHub
# release.
#
# The archive holds a folder, termamp, with the program and the licence.
set -eu
cd "$(dirname "$0")/.."

if [ "$(uname -s)" != Darwin ]; then
    echo "This packs the macOS version: run it on a Mac." >&2
    exit 1
fi
name="termamp-macos-$(uname -m)"

cargo build --release --locked -p termamp

# Put the files together in a scratch folder, then pack that.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/termamp"
cp target/release/termamp "$stage/termamp/"
if [ -f LICENSE ]; then
    cp LICENSE "$stage/termamp/"
fi

mkdir -p dist
# Without macOS's hidden file attributes: they mean nothing on other people's Macs.
tar --no-xattrs --no-mac-metadata -czf "dist/$name.tar.gz" -C "$stage" termamp
(cd dist && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256")

echo "$(target/release/termamp --version): dist/$name.tar.gz"
cat "dist/$name.tar.gz.sha256"
