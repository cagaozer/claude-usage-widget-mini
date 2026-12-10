#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Assemble ClaudeUsageWidget-linux-x86_64.tar.gz from target/release (build first:
#   cargo build --release -p claude_usage_widget_linux -p claude_usage_widget_linux_gui).
# Usage: scripts/linux-package.sh [output-dir]   (default: the repository root)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$(cd "${1:-$root}" && pwd)"
name="ClaudeUsageWidget-linux-x86_64"
rel="$root/target/release"

for f in "$rel/claude-usage-widget" "$rel/claude-usage-widget-gui"; do
  [ -x "$f" ] || { echo "missing $f - build the release binaries first" >&2; exit 1; }
done

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
install -m 755 "$rel/claude-usage-widget" "$rel/claude-usage-widget-gui" "$stage/$name/"
install -m 644 "$root/packaging/linux/claude-usage-widget.desktop" \
  "$root/packaging/linux/claude-usage-widget.png" \
  "$root/packaging/linux/INSTALL.txt" "$root/LICENSE" "$stage/$name/"

tar --sort=name --owner=0 --group=0 --numeric-owner -C "$stage" -czf "$out/$name.tar.gz" "$name"
echo "$out/$name.tar.gz"
