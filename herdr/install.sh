#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Adds the plan usage section to the Herdr desktop app's sidebar (macOS and Linux).
# Copies the mod, then adds one line to a copy of the layout you use. Your own layout is
# not changed. Run it again to update the mod.
set -eu

mod=claude-space-usage
line='{ "id": "plan-usage", "type": "block", "size": { "px": 116 }, "min": 60, "content": { "mod": "claude-space-usage" } },'
here=$(cd "$(dirname "$0")" && pwd)
home=${HERDR_APP_HOME:-${XDG_CONFIG_HOME:-$HOME/.config}/herdr-app}

fail() { printf 'install: %s\n' "$*" >&2; exit 1; }

PATH=$PATH:$HOME/.local/bin
command -v herdr-app >/dev/null || fail "herdr-app was not found. Install the Herdr desktop app first."
command -v perl >/dev/null || fail "perl was not found. Follow \"Install by hand\" in the README."

# 1. The mod.
mkdir -p "$home/mods"
rm -rf "${home:?}/mods/$mod"
cp -R "$here/mods/$mod" "$home/mods/$mod"
out=$(herdr-app check "$home/mods/$mod" 2>&1) || fail "Herdr could not load the mod:
$out"
echo "Copied the mod to $home/mods/$mod"

# 2. The layout Herdr shows now.
status=$(herdr-app status 2>&1) || fail "the mod is copied. Open Herdr, then run this again to add it to the sidebar."
name=$(printf '%s\n' "$status" | sed -n 's/^  "layout": "\([^"]*\)".*/\1/p')
[ -n "$name" ] && [ -f "$home/layouts/$name.json" ] || fail "could not tell which layout Herdr is showing."

has_mod() { grep -q "\"$mod\"" "$home/layouts/$1.json"; }
herdr_do() { out=$(herdr-app do "$@" 2>&1) || fail "Herdr said: $out"; }

if has_mod "$name"; then
  echo "Your layout \"$name\" already shows it. Done."
  exit 0
fi

# Prints a layout with the line added before the block that holds "id": "sidebar-footer".
add_line() {
  LINE=$line perl -0777 -ne '
    my @at; push @at, $-[0] while /"id"\s*:\s*"sidebar-footer"/g;
    exit 1 unless @at == 1;
    my ($i, $depth) = ($at[0], 0);
    while (--$i >= 0) {
      my $c = substr($_, $i, 1);
      if ($c eq "}") { $depth++ } elsif ($c eq "{") { last if !$depth--; }
    }
    exit 1 if $i < 0;
    my ($indent) = substr($_, 0, $i) =~ /([ \t]*)\z/;
    substr($_, $i, 0) = "$ENV{LINE}\n$indent";
    print;' "$1"
}
add_line "$home/layouts/$name.json" >/dev/null || fail "your layout \"$name\" has no single \"sidebar-footer\" block, so nothing was changed in it.
Duplicate the layout in Herdr and add this line where you want the section:
  $line"

# 3. A copy of it with the section.
copy=$name-usage n=2
while [ -e "$home/layouts/$copy.json" ]; do
  if has_mod "$copy"; then
    herdr_do layout.switch --name "$copy"
    echo "Switched to your layout \"$copy\", which shows it. Done."
    exit 0
  fi
  copy=$name-usage-$n n=$((n + 1))
done
herdr_do layout.clone --name "$name" --as "$copy"
new=$(add_line "$home/layouts/$copy.json") || fail "could not add the section to \"$copy\"."
printf '%s\n' "$new" > "$home/layouts/$copy.json"

sleep 2 # Herdr reads the file and notes any problem
if grep -qs "layouts/$copy.json" "$home/layout.error"; then
  fail "$(cat "$home/layout.error")
Switch back to \"$name\" with Ctrl+Shift+L."
fi
echo "Herdr now shows \"$copy\": your layout \"$name\" with the section above the sidebar's footer."
echo "Ctrl+Shift+L (Cmd+Shift+L on macOS) switches between layouts."
