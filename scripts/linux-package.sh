#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Assemble ClaudeUsageWidget-linux-x86_64.tar.gz from target/release (build first:
#   cargo build --release -p claude_usage_widget_linux -p claude_usage_widget_linux_gui).
# Usage: scripts/linux-package.sh [output-dir]   (default: the repository root)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p "${1:-$root}"
out="$(cd "${1:-$root}" && pwd)"
name="ClaudeUsageWidget-linux-x86_64"
rel="$root/target/release"

for f in "$rel/claude-usage-widget" "$rel/claude-usage-widget-gui"; do
  [ -x "$f" ] || { echo "missing $f - build the release binaries first" >&2; exit 1; }
done

stage="$(mktemp -d)"
part="$out/.$name.tar.gz.$$"
trap 'rm -rf "$stage" "$part"' EXIT
mkdir "$stage/$name"
chmod 755 "$stage/$name"
install -m 755 "$rel/claude-usage-widget" "$rel/claude-usage-widget-gui" \
  "$root/packaging/linux/install.sh" "$stage/$name/"
install -m 644 "$root/packaging/linux/claude-usage-widget.desktop" \
  "$root/packaging/linux/INSTALL.txt" "$root/LICENSE" "$stage/$name/"
mkdir "$stage/$name/icons"
install -m 644 "$root"/packaging/linux/icons/* "$stage/$name/icons/"

# Reproducible: fixed order, owner and mtime, and no timestamp in the gzip header.
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@${SOURCE_DATE_EPOCH:-0}" \
  -C "$stage" -cf - "$name" | gzip -n > "$part"
mv "$part" "$out/$name.tar.gz"
echo "$out/$name.tar.gz"
