#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Tests install.sh from a built Linux download: install, upgrade (also while the console
# face runs), missing libraries, bad flags, the questions, root, and uninstall.
# Usage: scripts/test-install.sh <path-to-ClaudeUsageWidget-linux-x86_64.tar.gz>
# Exits 0 when every check passes; otherwise prints the failing check and exits 1.
set -euo pipefail

[ $# -eq 1 ] || { echo "Usage: $0 <path-to-tarball>" >&2; exit 2; }
tarball="$1"
[ -f "$tarball" ] || { echo "$0: no such file: $tarball" >&2; exit 2; }

# Physical path, so it matches the launcher's canonicalized Exec= path.
work="$(mktemp -d)"
work="$(cd "$work" && pwd -P)"
bg=""
face=""
cleanup() {
  # script(1) runs the console face in a session of its own, so kill it by pid too.
  if [ -n "$face" ]; then kill "$face" 2>/dev/null || true; fi
  if [ -n "$bg" ]; then
    kill -- "-$bg" 2>/dev/null || true
    wait "$bg" 2>/dev/null || true
  fi
  rm -rf "$work"
}
trap cleanup EXIT

tar -xzf "$tarball" -C "$work"
pkg="$work/ClaudeUsageWidget-linux-x86_64"
out="$work/out.txt"
: > "$out"
name=""
status=0

fail() {
  echo "FAIL: $name: $*" >&2
  echo "--- install.sh output ---" >&2
  sed 's/^/  | /' "$out" >&2
  exit 1
}
ok() { echo "ok - $name"; }

# run <home> <PATH> [install.sh args...]: runs ./install.sh from the unpacked download with
# a clean environment (no XDG_* variables) and no terminal; sets $status, output in $out.
run() {
  local home="$1" path="$2"
  shift 2
  status=0
  (cd "$pkg" && env -i HOME="$home" PATH="$path" ./install.sh "$@") </dev/null >"$out" 2>&1 || status=$?
}

newhome() {
  local h="$work/$1"
  mkdir -p "$h"
  printf '%s' "$h"
}

has() { grep -qF -- "$1" "$out"; }

sys=/usr/bin:/bin
sizes="16 24 32 48 64 128 256"

# The files --install-menu writes, under <home>, without autostart.
menu_files() {
  local h="$1" n
  echo "$h/.local/share/applications/claude-usage-widget.desktop"
  for n in $sizes; do
    echo "$h/.local/share/icons/hicolor/${n}x${n}/apps/claude-usage-widget.png"
  done
  echo "$h/.local/share/icons/hicolor/scalable/apps/claude-usage-widget.svg"
}

autostart_of() { printf '%s' "$1/.config/autostart/claude-usage-widget.desktop"; }

# 1. Fresh install.
name="fresh install"
home="$(newhome "my home")"
bindir="$home/.local/bin"
run "$home" "$sys"
[ "$status" -eq 0 ] || fail "exit status $status"
for p in claude-usage-widget claude-usage-widget-gui; do
  [ -x "$bindir/$p" ] || fail "$bindir/$p is missing or not executable"
done
while IFS= read -r f; do
  [ -f "$f" ] || fail "missing $f"
done < <(menu_files "$home")
grep -qFx "Exec=\"$bindir/claude-usage-widget\" --gui" \
  "$home/.local/share/applications/claude-usage-widget.desktop" \
  || fail "menu entry Exec= is not the quoted launcher path plus --gui"
[ ! -e "$(autostart_of "$home")" ] || fail "autostart file created without being asked for"
has "not on your PATH" || fail "no PATH note"
ok

# 2. --autostart.
name="--autostart"
run "$home" "$sys" --autostart
[ "$status" -eq 0 ] || fail "exit status $status"
[ -f "$(autostart_of "$home")" ] || fail "no autostart file"
ok

# 3. A plain re-run is an upgrade: it refreshes the menu entry and icons, keeps autostart.
name="upgrade refreshes the menu, keeps autostart"
icon48="$home/.local/share/icons/hicolor/48x48/apps/claude-usage-widget.png"
menu_entry="$home/.local/share/applications/claude-usage-widget.desktop"
rm -f "$icon48"
echo "Exec=stale" > "$menu_entry"
run "$home" "$sys"
[ "$status" -eq 0 ] || fail "exit status $status"
[ -f "$icon48" ] || fail "deleted icon was not restored"
grep -qFx "Exec=\"$bindir/claude-usage-widget\" --gui" "$menu_entry" || fail "menu entry was not refreshed"
[ -f "$(autostart_of "$home")" ] || fail "autostart file was removed"
ok

# 4. Upgrade while the console face runs from the installed program.
name="upgrade while running"
# setsid gives the job its own process group, so cleanup can kill all of it.
# $0 is expanded by the inner bash, on purpose.
# shellcheck disable=SC2016
setsid env -i HOME="$home" PATH="$sys" TERM=xterm bash -c \
  'sleep 20 | script -qfec "stty cols 100 rows 30; exec \"$0\" --tui" /dev/null' "$bindir/claude-usage-widget" \
  >/dev/null 2>&1 </dev/null &
bg=$!
# Wait (up to 5 s) for the installed program to be running.
for _ in $(seq 50); do
  for e in /proc/[0-9]*/exe; do
    if [ "$(readlink "$e" 2>/dev/null)" = "$bindir/claude-usage-widget" ]; then
      face="${e#/proc/}"
      face="${face%/exe}"
      break 2
    fi
  done
  sleep 0.1
done
[ -n "$face" ] || fail "the console face did not start, so this case tests nothing"
sleep 1
kill -0 "$face" 2>/dev/null || fail "the console face exited early, so this case tests nothing"
run "$home" "$sys"
[ "$status" -eq 0 ] || fail "exit status $status"
! has "Text file busy" || fail "Text file busy"
kill "$face" 2>/dev/null || true
kill -- "-$bg" 2>/dev/null || true
wait "$bg" 2>/dev/null || true
bg=""
face=""
ok

# 5. Missing libraries: a hint, not a failure.
name="missing libraries"
mkdir -p "$work/fakebin"
printf '#!/bin/sh\nprintf "\\tlibwebkit2gtk-4.1.so.0 => not found\\n"\n' > "$work/fakebin/ldd"
chmod 755 "$work/fakebin/ldd"
home5="$(newhome home5)"
run "$home5" "$work/fakebin:$sys"
[ "$status" -eq 0 ] || fail "exit status $status"
has "libwebkit2gtk-4.1.so.0" || fail "missing library not named"
has "sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0" || fail "no apt line"
[ -f "$home5/.local/share/applications/claude-usage-widget.desktop" ] || fail "no menu entry"
ok

# 6. Bad flags.
name="bad flags"
home6="$(newhome home6)"
run "$home6" "$sys" --no-menu --autostart
[ "$status" -eq 2 ] || fail "--no-menu --autostart: exit status $status, expected 2"
[ ! -e "$home6/.local/bin/claude-usage-widget" ] || fail "installed despite bad flags"
run "$home6" "$sys" --bogus
[ "$status" -eq 2 ] || fail "--bogus: exit status $status, expected 2"
ok

# 7. The questions, answered in a terminal: Enter (menu: yes), then y (autostart).
name="interactive answers"
home7="$(newhome home7)"
status=0
(cd "$pkg" && printf '\ny\n' | env -i HOME="$home7" PATH="$sys" TERM=xterm \
  script -qec "./install.sh" /dev/null) >"$out" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "exit status $status"
has "Add Claude Usage Widget to your application menu? [Y/n] " || fail "menu question not asked"
has "Start Claude Usage Widget when you log in? [y/N] " || fail "autostart question not asked"
[ -f "$home7/.local/share/applications/claude-usage-widget.desktop" ] || fail "no menu entry"
[ -f "$(autostart_of "$home7")" ] || fail "no autostart file"
ok

# 8. Root is refused.
name="root check"
if unshare -r true 2>/dev/null; then
  home8="$(newhome home8)"
  status=0
  (cd "$pkg" && env -i HOME="$home8" PATH="$sys" unshare -r ./install.sh) </dev/null >"$out" 2>&1 || status=$?
  [ "$status" -eq 1 ] || fail "exit status $status, expected 1"
  has "Run this as your normal user, not with sudo" || fail "no sudo message"
  [ ! -e "$home8/.local/bin/claude-usage-widget" ] || fail "installed as root"
  ok
else
  echo "skipped: root check (no user namespaces)"
fi

# 9. Plain uninstall keeps settings.
name="uninstall"
mkdir -p "$home/.config/claude-usage-widget"
echo '{}' > "$home/.config/claude-usage-widget/settings.json"
run "$home" "$sys" --uninstall
[ "$status" -eq 0 ] || fail "exit status $status"
for p in claude-usage-widget claude-usage-widget-gui; do
  [ ! -e "$bindir/$p" ] || fail "$bindir/$p still there"
done
while IFS= read -r f; do
  [ ! -e "$f" ] || fail "$f still there"
done < <(menu_files "$home")
[ ! -e "$(autostart_of "$home")" ] || fail "autostart file still there"
[ -f "$home/.config/claude-usage-widget/settings.json" ] || fail "settings.json was deleted"
ok

# 10. Uninstall with --purge deletes the settings, even when signing out fails (no keyring).
name="uninstall --purge"
home10="$(newhome home10)"
run "$home10" "$sys"
[ "$status" -eq 0 ] || fail "install: exit status $status"
mkdir -p "$home10/.config/claude-usage-widget"
echo '{}' > "$home10/.config/claude-usage-widget/settings.json"
run "$home10" "$sys" --uninstall --purge
[ "$status" -eq 0 ] || fail "exit status $status"
[ ! -e "$home10/.config/claude-usage-widget" ] || fail "config folder still there"
[ ! -e "$home10/.local/bin/claude-usage-widget" ] || fail "program still there"
ok

# 11. A plain uninstall, then --purge as its message suggests: the programs are gone from
# ~/.local/bin, so the download's copy must sign out; it must not be skipped silently.
name="purge after a plain uninstall"
home11="$(newhome home11)"
run "$home11" "$sys"
[ "$status" -eq 0 ] || fail "install: exit status $status"
mkdir -p "$home11/.config/claude-usage-widget"
echo '{}' > "$home11/.config/claude-usage-widget/settings.json"
run "$home11" "$sys" --uninstall
[ "$status" -eq 0 ] || fail "uninstall: exit status $status"
has "--uninstall --purge" || fail "uninstall did not suggest --purge"
run "$home11" "$sys" --uninstall --purge
[ "$status" -eq 0 ] || fail "exit status $status"
[ ! -e "$home11/.config/claude-usage-widget" ] || fail "config folder still there"
has "Signed out" || has "could not remove the saved sign-in" || fail "sign-out was not attempted"
! has "Removed the programs" || fail "claimed to remove programs that were already gone"
ok

# 12. An exported CDPATH must not break locating the download folder: run the installer by
# a relative path other than ./install.sh.
name="CDPATH exported"
home12="$(newhome home12)"
status=0
(cd "$work" && env -i HOME="$home12" PATH="$sys" CDPATH=.:/nonexistent \
  ClaudeUsageWidget-linux-x86_64/install.sh) </dev/null >"$out" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "exit status $status"
[ -x "$home12/.local/bin/claude-usage-widget" ] || fail "program not installed"
ok

# 13. Purging while the widget runs says to quit it first (it saves its settings on quit).
if command -v flock >/dev/null 2>&1; then
  name="purge while running"
  home13="$(newhome home13)"
  run "$home13" "$sys"
  [ "$status" -eq 0 ] || fail "install: exit status $status"
  mkdir -p "$home13/.config/claude-usage-widget"
  echo '{}' > "$home13/.config/claude-usage-widget/settings.json"
  : > "$home13/.config/claude-usage-widget/.lock"
  flock "$home13/.config/claude-usage-widget/.lock" sleep 20 &
  holder=$!
  sleep 0.5
  run "$home13" "$sys" --uninstall --purge
  kill "$holder" 2>/dev/null || true
  wait "$holder" 2>/dev/null || true
  [ "$status" -eq 0 ] || fail "exit status $status"
  has "Quit it from its menu, then run this purge again" || fail "no quit-first message"
  ok
fi

echo "All install.sh checks passed."
