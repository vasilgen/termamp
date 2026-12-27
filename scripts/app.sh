#!/bin/sh
# Makes the desktop app for a Mac, with its icon and its name, "Termamp" there, as other
# apps start with a capital letter too:
#
#     scripts/app.sh        target/Termamp.app, for this Mac, to open like any other app
#     scripts/app.sh dmg    dist/termamp-macos.dmg, for people to download: the app for
#                           every Mac (Apple Silicon and Intel), to drag into Applications
#
# It's signed "ad hoc": without that, a Mac with Apple Silicon doesn't run it. It isn't
# notarized, so on another Mac it has to be allowed once in System Settings.
set -eu
cd "$(dirname "$0")/.."

if [ "$(uname -s)" != Darwin ]; then
    echo "This makes the macOS app: run it on a Mac." >&2
    exit 1
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

export MACOSX_DEPLOYMENT_TARGET=11.0 # the oldest macOS it runs on

if [ "${1:-}" = dmg ]; then
    targets="aarch64-apple-darwin x86_64-apple-darwin"
    rustup target add $targets
else
    targets="$(uname -m | sed s/arm64/aarch64/)-apple-darwin"
fi
programs=
for target in $targets; do
    cargo build --profile dist --locked -p termamp-desktop --target "$target"
    programs="$programs target/$target/dist/termamp-desktop"
done

# Put it together in a scratch folder, then move it.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
contents="$stage/Termamp.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" "$stage/icon.iconset"
lipo -create $programs -output "$contents/MacOS/Termamp" # one file for both
cp LICENSE THIRD-PARTY-LICENSES.txt "$contents/Resources/"

# The icon; @2x is for sharp displays. macOS makes the smaller sizes from these: given
# ours, it puts them on a grey plate.
for size in 128 256 512; do
    for scale in 1 2; do
        name="icon_${size}x${size}$([ $scale = 2 ] && echo @2x || true).png"
        pixels=$((size * scale))
        sips -z $pixels $pixels crates/desktop/assets/icon.png --out "$stage/icon.iconset/$name" > /dev/null
    done
done
iconutil -c icns "$stage/icon.iconset" -o "$contents/Resources/icon.icns"

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Termamp</string>
    <key>CFBundleIdentifier</key><string>com.termamp.desktop</string>
    <key>CFBundleExecutable</key><string>Termamp</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSHumanReadableCopyright</key><string>MIT licence</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$stage/Termamp.app"

if [ "${1:-}" = dmg ]; then
    rm -r "$stage/icon.iconset"
    chmod 755 "$stage"
    ln -s /Applications "$stage/Applications"
    cp crates/desktop/assets/dmg.DS_Store "$stage/.DS_Store" # how it looks: scripts/dmg.py
    mkdir -p dist
    made=dist/termamp-macos.dmg
    hdiutil create -quiet -ov -volname Termamp -srcfolder "$stage" -fs HFS+ -format ULMO "$made"
else
    made=target/Termamp.app
    rm -rf "$made"
    mv "$stage/Termamp.app" "$made"
fi
echo "$made: $(du -sh "$made" | cut -f1 | tr -d ' ')"
