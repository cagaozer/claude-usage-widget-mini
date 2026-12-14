#!/bin/sh
# Assemble ClaudeUsageWidget.app from a built binary and ad-hoc sign it.
#
# Usage: macos/scripts/bundle.sh <binary> <out_dir> <version>
# Run from the repository root on macOS. Produces <out_dir>/ClaudeUsageWidget.app.
set -eu

BIN=$1
OUT=$2
VERSION=$3
APP="$OUT/ClaudeUsageWidget.app"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/ClaudeUsageWidget"
sed "s/__VERSION__/$VERSION/g" macos/Info.plist > "$APP/Contents/Info.plist"

# App icon, rendered from assets/images/icon.svg by scripts/make-icons.sh.
iconutil -c icns macos/assets/AppIcon.iconset -o "$APP/Contents/Resources/AppIcon.icns"

# Ad-hoc signature ("-"): no Apple Developer ID, but satisfies Apple Silicon's
# requirement that all code is signed. Gatekeeper still asks the user to approve it.
codesign --force --deep --sign - "$APP"
echo "built $APP"
