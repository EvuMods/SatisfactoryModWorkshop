#!/usr/bin/env bash
# The AppImage carries shared libraries from the build machine (WebKitGTK, GTK, GLib and
# others, mostly LGPL). This collects their licence files and the exact package versions
# into dist-licenses/system/ so they ship with the AppImage. Debian/Ubuntu only.
# Usage: system-licenses.sh <path to the .AppDir>
set -euo pipefail
appdir=${1:?usage: system-licenses.sh <AppDir>}
cd "$(dirname "$0")/.."
out=dist-licenses/system
rm -rf "$out" && mkdir -p "$out"

# Map every bundled library back to the system package it was copied from.
pkgs=$(find "$appdir" -type f \( -name '*.so' -o -name '*.so.*' \) -printf '%f\n' | sort -u |
  while read -r lib; do
    for dir in /usr/lib/x86_64-linux-gnu /lib/x86_64-linux-gnu /usr/lib; do
      if [ -e "$dir/$lib" ]; then dpkg -S "$(readlink -f "$dir/$lib")" 2>/dev/null | cut -d: -f1; break; fi
    done
  done | sort -u)
# Helper programs and data linuxdeploy's GTK plugin copies in besides libraries.
for extra in libwebkit2gtk-4.1-0 libjavascriptcoregtk-4.1-0 libgtk-3-0 libglib2.0-0 gstreamer1.0-plugins-base; do
  dpkg -s "$extra" >/dev/null 2>&1 && pkgs="$pkgs"$'\n'"$extra"
done
pkgs=$(printf '%s\n' "$pkgs" | sed '/^$/d' | sort -u)
[ -n "$pkgs" ] || { echo "no bundled system packages found in $appdir" >&2; exit 1; }

{
  echo "Libraries bundled in the AppImage"
  echo "================================="
  echo
  echo "The AppImage contains unmodified shared libraries from the packages below, taken from"
  echo "$(. /etc/os-release && echo "$PRETTY_NAME"). Many are under the GNU LGPL; the licence of each"
  echo "package is in the file named after it in this folder."
  echo
  echo "Source code: every package is available from the distribution, for example with"
  echo "'apt-get source <package>=<version>' or at https://packages.ubuntu.com/. The libraries are"
  echo "loaded dynamically; you can replace any of them by unpacking the AppImage"
  echo "(--appimage-extract), swapping the file under usr/lib and running AppRun."
  echo
  printf '%-45s %-35s %s\n' "PACKAGE" "VERSION" "SOURCE PACKAGE"
} > "$out/README.txt"

while read -r pkg; do
  name=${pkg%%:*}
  version=$(dpkg-query -W -f='${Version}' "$pkg" 2>/dev/null || true)
  source=$(dpkg-query -W -f='${source:Package}' "$pkg" 2>/dev/null || true)
  printf '%-45s %-35s %s\n' "$name" "$version" "$source" >> "$out/README.txt"
  if [ -f "/usr/share/doc/$name/copyright" ]; then
    cp -L "/usr/share/doc/$name/copyright" "$out/$name.txt"
  else
    echo "warning: no copyright file for $name" >&2
  fi
done <<< "$pkgs"

# The full texts the copyright files refer to.
for l in LGPL-2 LGPL-2.1 LGPL-3 GPL-2 GPL-3 MPL-2.0 Apache-2.0 BSD; do
  [ -f "/usr/share/common-licenses/$l" ] && cp "/usr/share/common-licenses/$l" "$out/COMMON-$l.txt"
done
echo "$(printf '%s\n' "$pkgs" | wc -l) packages -> $out"
