#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."

cargo build --release

version=$(cargo pkgid -p gori | sed 's/.*[#@]//')
app=target/Gori.app
certificate=513C9E1A6DFAE26A6740BBE98CDF8E906F353CE9

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/gori "$app/Contents/MacOS/gori"
cp assets/Gori.icns "$app/Contents/Resources/Gori.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>gori</string>
    <key>CFBundleIconFile</key>
    <string>Gori</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.anhcao142.gori</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Gori</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>LSUIElement</key>
    <true/>
</dict>
</plist>
PLIST

# Without -v, because a self-made certificate is not trusted and -v would hide it.
identities=$(security find-identity -p codesigning)
if [[ "$identities" == *"$certificate"* ]]; then
    codesign --force --sign "$certificate" "$app"
    echo "Built $app"
else
    codesign --force --sign - "$app"
    echo "Built $app, signed ad hoc. An installed Gori will not accept this build as an update."
fi
