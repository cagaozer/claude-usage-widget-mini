#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Installs Claude Usage Widget for you alone, in ~/.local: no root, no packages.
# Run it again to upgrade. Run it with --uninstall to remove it.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: ./install.sh [--menu | --no-menu] [--autostart | --no-autostart]
       ./install.sh --uninstall [--purge | --keep-settings]

Installs Claude Usage Widget for you, in ~/.local/bin, and adds it to your
application menu. Run it again to upgrade; your settings and sign-in are kept.

  --menu, --no-menu            add it to the application menu (default: yes)
  --autostart, --no-autostart  start it when you log in (default: no)
  --uninstall                  remove the programs, the menu entry and autostart
  --purge, --keep-settings     with --uninstall: also delete your settings and
                               saved sign-in, or keep them (default: keep)
  --help                       show this help

Without these flags it asks, when run in a terminal.
EOF
}

usage_error() {
  echo "install.sh: $1" >&2
  echo >&2
  usage >&2
  exit 2
}

# ask <question> <default y|n>: succeeds for yes. End of input gives the default.
ask() {
  local reply
  while true; do
    printf '%s' "$1"
    if ! IFS= read -r reply; then
      echo
      [ "$2" = y ]
      return
    fi
    case "$reply" in
      "") [ "$2" = y ]; return ;;
      [Yy] | [Yy][Ee][Ss]) return 0 ;;
      [Nn] | [Nn][Oo]) return 1 ;;
      *) echo "Please answer y or n." ;;
    esac
  done
}

# 1. Refuse root: everything goes in the user's own home folder.
if [ "$(id -u)" -eq 0 ]; then
  echo "Run this as your normal user, not with sudo: it installs only for you, in ~/.local." >&2
  exit 1
fi

# 2. Flags.
mode=install
menu=""
autostart=""
purge=""
# pick <variable> <value> <flag>: sets the variable; a flag may not contradict an earlier one.
pick() {
  if [ -n "${!1}" ] && [ "${!1}" != "$2" ]; then
    usage_error "$3 contradicts an earlier option"
  fi
  printf -v "$1" '%s' "$2"
}
for arg in "$@"; do
  case "$arg" in
    --menu) pick menu yes "$arg" ;;
    --no-menu) pick menu no "$arg" ;;
    --autostart) pick autostart yes "$arg" ;;
    --no-autostart) pick autostart no "$arg" ;;
    --uninstall) mode=uninstall ;;
    --purge) pick purge yes "$arg" ;;
    --keep-settings) pick purge no "$arg" ;;
    -h | --help) usage; exit 0 ;;
    *) usage_error "unknown option: $arg" ;;
  esac
done
if [ "$mode" = uninstall ]; then
  if [ -n "$menu$autostart" ]; then
    usage_error "--menu, --no-menu, --autostart and --no-autostart cannot be used with --uninstall"
  fi
elif [ -n "$purge" ]; then
  usage_error "--purge and --keep-settings only go with --uninstall"
fi
if [ "$menu" = no ] && [ "$autostart" = yes ]; then
  usage_error "--autostart needs the menu entry, so it cannot be used with --no-menu"
fi
# Starting at login means installing the menu entry, so --autostart alone implies --menu.
if [ "$autostart" = yes ] && [ -z "$menu" ]; then
  menu=yes
fi

if [ -z "${HOME:-}" ]; then
  echo "install.sh: HOME is not set, so there is no home folder to install into." >&2
  exit 1
fi

# 3. Folders. Empty values count as unset, as they do for the programs themselves.
here="$(CDPATH='' cd -- "$(dirname -- "$0")" >/dev/null && pwd)"
bindir="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
cfg="${XDG_CONFIG_HOME:-$HOME/.config}"
launcher="$bindir/claude-usage-widget"
gui="$bindir/claude-usage-widget-gui"
entry="$data/applications/claude-usage-widget.desktop"
programs="claude-usage-widget claude-usage-widget-gui"

# Whether the desktop widget is running: it holds a lock on this file while it runs.
widget_running() {
  local lock="$cfg/claude-usage-widget/.lock" rc=0
  if [ ! -e "$lock" ] || ! command -v flock >/dev/null 2>&1; then
    return 1
  fi
  # -E: a distinct status for "held by someone else", so a lock file we can't open
  # doesn't read as running.
  flock -n -E 75 "$lock" true 2>/dev/null || rc=$?
  [ "$rc" -eq 75 ]
}

# 5. Uninstall.
if [ "$mode" = uninstall ]; then
  if [ -z "$purge" ]; then
    purge=no
    if [ -t 0 ] && ask "Also delete your settings and saved sign-in? [y/N] " n; then
      purge=yes
    fi
  fi
  running=false
  if widget_running; then running=true; fi

  if [ "$purge" = yes ]; then
    # The installed program signs out; if it is already gone, the download's copy can.
    signer=""
    if [ -x "$launcher" ]; then
      signer="$launcher"
    elif [ -x "$here/claude-usage-widget" ]; then
      signer="$here/claude-usage-widget"
    fi
    if [ -z "$signer" ]; then
      echo "Warning: claude-usage-widget was not found, so the saved sign-in may still be in your" >&2
      echo "keyring. Run ./claude-usage-widget --sign-out from the download folder, or delete it" >&2
      echo "in your keyring app (Passwords and Keys)." >&2
    elif ! "$signer" --sign-out; then
      echo "Warning: could not remove the saved sign-in (see above). Deleting the settings anyway." >&2
    fi
  fi

  menu_done=false
  if [ -x "$launcher" ]; then
    if "$launcher" --uninstall-menu; then
      menu_done=true
    else
      echo "Warning: the program could not remove the menu files (see above). Removing them directly." >&2
    fi
  fi
  if ! $menu_done; then
    removed=0
    for f in \
      "$entry" \
      "$data"/icons/hicolor/{16x16,24x24,32x32,48x48,64x64,128x128,256x256}/apps/claude-usage-widget.png \
      "$data/icons/hicolor/scalable/apps/claude-usage-widget.svg" \
      "$cfg/autostart/claude-usage-widget.desktop"; do
      if [ -e "$f" ] || [ -L "$f" ]; then
        rm -f -- "$f"
        removed=$((removed + 1))
      fi
    done
    echo "Removed $removed file(s) for the application menu and autostart."
  fi

  if [ "$purge" = yes ]; then
    if $running; then
      echo "The widget is running, and it saves its settings again when it quits. Quit it from its menu, then run this purge again." >&2
    fi
    if [ -e "$cfg/claude-usage-widget" ]; then
      rm -rf -- "$cfg/claude-usage-widget"
      echo "Deleted your settings: $cfg/claude-usage-widget"
    fi
  elif [ -d "$cfg/claude-usage-widget" ]; then
    echo "Kept your settings in $cfg/claude-usage-widget (delete them with: ./install.sh --uninstall --purge)."
  fi

  gone=0
  for p in $programs; do
    if [ -e "$bindir/$p" ] || [ -L "$bindir/$p" ]; then gone=$((gone + 1)); fi
    rm -f -- "$bindir/$p" "$bindir/.$p.new."*
  done
  if [ "$gone" -gt 0 ]; then
    echo "Removed the programs from $bindir."
  fi
  echo "Claude Usage Widget is uninstalled."
  if $running; then
    echo "It is still running, and keeps running until you quit it from its menu."
  fi
  exit 0
fi

# 4. Install.
for p in $programs; do
  if [ ! -f "$here/$p" ]; then
    echo "install.sh: $p is missing from $here. Unpack the whole download and run install.sh from its folder." >&2
    exit 1
  fi
done

# 4.1 Copy each program beside its final name, then rename it into place: the rename is
# atomic, and a copy that is running keeps its old file, so this works while it runs.
mkdir -p "$bindir"
cleanup_new() {
  local p
  for p in $programs; do rm -f -- "$bindir/.$p.new.$$"; done
}
trap cleanup_new EXIT
for p in $programs; do
  cp -- "$here/$p" "$bindir/.$p.new.$$"
  chmod 755 "$bindir/.$p.new.$$"
  mv -f -- "$bindir/.$p.new.$$" "$bindir/$p"
done
echo "Installed claude-usage-widget and claude-usage-widget-gui in $bindir."

# 4.2 The menu: an existing entry means this is an upgrade, which asks nothing.
upgrade=false
if [ -e "$entry" ]; then upgrade=true; fi
if [ -z "$menu" ]; then
  if $upgrade; then
    menu=yes
  elif [ -t 0 ]; then
    if ask "Add Claude Usage Widget to your application menu? [Y/n] " y; then menu=yes; else menu=no; fi
  else
    menu=yes
  fi
fi

# 4.3 Autostart: only with the menu. An upgrade leaves it as it was unless a flag says.
if [ "$menu" = yes ] && [ -z "$autostart" ] && ! $upgrade; then
  if [ -t 0 ]; then
    if ask "Start Claude Usage Widget when you log in? [y/N] " n; then autostart=yes; else autostart=no; fi
  else
    autostart=no
  fi
fi

# 4.4 Write the menu entry, icons and (when decided) the autostart entry.
if [ "$menu" = yes ]; then
  set -- --install-menu
  case "$autostart" in
    yes) set -- "$@" --autostart ;;
    no) set -- "$@" --no-autostart ;;
  esac
  if ! "$launcher" "$@"; then
    echo "install.sh: the programs are installed, but adding the menu entry failed (see above)." >&2
    exit 1
  fi
fi

# 4.5 Libraries the desktop widget needs. A hint only: the console face works without them.
missing="$(ldd "$gui" 2>/dev/null | awk '/not found/ { print $1 }' || true)"
if [ -n "$missing" ]; then
  echo
  echo "These libraries are missing:"
  printf '%s\n' "$missing" | sed 's/^/  /'
  echo "The desktop widget needs these libraries. Install them with:"
  echo "  sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0"
fi

# 4.6 PATH.
command=claude-usage-widget
case ":$PATH:" in
  *":$bindir:"* | *":$bindir/:"*) ;;
  *)
    command="$bindir/claude-usage-widget"
    echo
    if [ "$menu" = yes ]; then
      echo "Note: ~/.local/bin is not on your PATH yet. The menu entry works anyway."
    else
      echo "Note: ~/.local/bin is not on your PATH yet."
    fi
    echo "To type claude-usage-widget in a terminal, log out and back in, or add the"
    echo "folder ~/.local/bin to your PATH."
    ;;
esac

# 4.7 A running widget keeps the old version until it restarts.
if widget_running; then
  echo
  echo "Claude Usage Widget is running. Quit it from its menu and start it again to use the new version."
fi

# 4.8 How to start it.
echo
if [ "$menu" = yes ]; then
  echo "Done. Start Claude Usage Widget from your application menu, or run:"
else
  echo "Done. Start Claude Usage Widget with:"
fi
printf '  %q --gui\n' "$command"
