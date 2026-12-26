#!/bin/sh
# Makes the desktop app for this Mac: target/termamp.app, with its name and its icon, to
# open like any other or drag into Applications.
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

cargo build --profile dist --locked -p termamp-desktop

# Put it together in a scratch folder, then move it.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
contents="$stage/termamp.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" "$stage/icon.iconset"
cp target/dist/termamp-desktop "$contents/MacOS/termamp"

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
    <key>CFBundleName</key><string>termamp</string>
    <key>CFBundleIdentifier</key><string>com.termamp.desktop</string>
    <key>CFBundleExecutable</key><string>termamp</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSHumanReadableCopyright</key><string>MIT licence</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$stage/termamp.app"

rm -rf target/termamp.app
mv "$stage/termamp.app" target/
echo "target/termamp.app: $(du -sh target/termamp.app | cut -f1 | tr -d ' ')"
