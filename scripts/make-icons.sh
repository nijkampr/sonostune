#!/usr/bin/env bash
# Makes every icon file from the two drawings in assets/icon/ (icon.svg and icon-small.svg).
# Run it from anywhere after you change a drawing, and check in what it writes. A build needs none of these tools.
#
# Needs: magick (ImageMagick), iconutil (macOS) and Chrome or Chromium, which draws the SVG.
# Set CHROME to the browser's program if it is not found.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
src=$root/assets/icon
res=$root/android/app/src/main/res

if [ -z "${CHROME:-}" ]; then
  for c in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" google-chrome google-chrome-stable chromium chromium-browser; do
    if command -v "$c" > /dev/null 2>&1; then CHROME=$c; break; fi
  done
fi
[ -n "${CHROME:-}" ] || { echo "No Chrome or Chromium found. Set CHROME to its program." >&2; exit 1; }
for tool in magick iconutil; do
  command -v "$tool" > /dev/null || { echo "$tool is needed and was not found." >&2; exit 1; }
done

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# macOS draws an app icon as a rounded square 824 points wide in a 1024 canvas, so the picture needs a transparent margin of 100.
# The window's icon on a Mac gets the same margin, because the program hands it to the Dock.
mac_margin() {
  { echo '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'
    echo '<g transform="translate(100 100) scale(0.8046875)">'
    sed '1d;$d' "$1"
    echo '</g>'
    echo '</svg>'
  } > "$2"
}
mac_margin "$src/icon.svg" "$tmp/mac.svg"
mac_margin "$src/icon-small.svg" "$tmp/mac-small.svg"
cp "$src/icon.svg" "$tmp/full.svg"
cp "$src/icon-small.svg" "$tmp/small.svg"

# draw each SVG once, 1024 pixels wide, with a see-through background
for name in full small mac mac-small; do
  "$CHROME" --headless=new --disable-gpu --user-data-dir="$tmp/profile" --hide-scrollbars \
    --default-background-color=00000000 --window-size=1024,1024 \
    --screenshot="$tmp/$name-1024.png" "file://$tmp/$name.svg" > /dev/null 2>&1
  [ -s "$tmp/$name-1024.png" ] || { echo "Chrome did not draw $name.svg." >&2; exit 1; }
done

# png NAME SIZE OUT: NAME-1024.png at SIZE pixels. A palette of at most 256 colours, which is plenty for flat shapes with soft edges:
# the 1024 pixel picture is 7 KB instead of 33 KB.
png() {
  magick "$tmp/$1-1024.png" -filter Lanczos -resize "$2x$2" -strip +dither -define png:compression-level=9 "PNG8:$3"
}

# Windows: the small drawing up to 32 pixels, the full one from 48
for n in 16 24 32; do png small $n "$tmp/ico-$n.png"; done
for n in 48 256; do png full $n "$tmp/ico-$n.png"; done
# ImageMagick writes the 256 pixel picture uncompressed (270 KB), so the file is put together here: every picture stays a PNG,
# which Windows has read inside an icon since Vista.
le() { local i; for ((i = 0; i < $2; i++)); do printf "\\$(printf '%03o' $((($1 >> (8 * i)) & 255)))"; done; }
make_ico() {
  local out=$1 offset=$((6 + 16 * ($# - 1))) f n size
  shift
  { le 0 2; le 1 2; le $# 2
    for f in "$@"; do
      n=$(magick identify -format %w "$f"); size=$(wc -c < "$f" | tr -d ' ')
      le $((n % 256)) 1; le $((n % 256)) 1; le 0 1; le 0 1; le 1 2; le 32 2; le "$size" 4; le "$offset" 4
      offset=$((offset + size))
    done
    cat "$@"
  } > "$out"
}
make_ico "$src/sonostune.ico" "$tmp"/ico-16.png "$tmp"/ico-24.png "$tmp"/ico-32.png "$tmp"/ico-48.png "$tmp"/ico-256.png

# the window (Windows and Linux) and the Linux download
png full 256 "$src/sonostune-256.png"
# the window on a Mac
png mac 512 "$src/sonostune-mac-512.png"

# Mac app: the pairs are pixel sizes
set_dir=$tmp/sonostune.iconset
mkdir "$set_dir"
png mac-small 16 "$set_dir/icon_16x16.png"
png mac-small 32 "$set_dir/icon_16x16@2x.png"
png mac-small 32 "$set_dir/icon_32x32.png"
png mac-small 64 "$set_dir/icon_32x32@2x.png"
png mac 128 "$set_dir/icon_128x128.png"
png mac 256 "$set_dir/icon_128x128@2x.png"
png mac 256 "$set_dir/icon_256x256.png"
png mac 512 "$set_dir/icon_256x256@2x.png"
png mac 512 "$set_dir/icon_512x512.png"
png mac 1024 "$set_dir/icon_512x512@2x.png"
mkdir -p "$root/packaging/macos"
iconutil -c icns "$set_dir" -o "$root/packaging/macos/sonostune.icns"

# Android: vector drawables from the rectangles in the SVGs.
# vector SVG X0 Y0 SCALE CENTRE SIZE VIEWPORT COLOUR: every rectangle becomes a path, centred on the middle of the 1024 canvas.
# COLOUR is empty to keep the drawing's own colours.
vector() {
  awk -v scale="$3" -v size="$4" -v colour="$5" '
    function attr(line, name,   m) {
      if (match(line, " " name "=\"[^\"]*\"")) { m = substr(line, RSTART + length(name) + 3, RLENGTH - length(name) - 4); return m }
      return ""
    }
    function num(v) { v = sprintf("%.2f", v); sub(/0+$/, "", v); sub(/\.$/, "", v); return v }
    BEGIN {
      print "<?xml version=\"1.0\" encoding=\"utf-8\"?>"
      print "<!-- Made by scripts/make-icons.sh from assets/icon. Do not edit by hand. -->"
      printf "<vector xmlns:android=\"http://schemas.android.com/apk/res/android\"\n    android:width=\"%sdp\"\n    android:height=\"%sdp\"\n    android:viewportWidth=\"%s\"\n    android:viewportHeight=\"%s\">\n", size, size, size, size
    }
    /<g / { fill = attr($0, "fill") }
    /<rect / && attr($0, "x") != "" {
      x = attr($0, "x"); y = attr($0, "y"); w = attr($0, "width"); h = attr($0, "height")
      c = attr($0, "fill"); if (c == "") c = fill
      if (colour != "") c = colour
      px = size / 2 + (x - 512) * scale; py = size / 2 + (y - 512) * scale; pw = w * scale; ph = h * scale
      printf "    <path\n        android:fillColor=\"%s\"\n        android:pathData=\"M%s,%sh%sv%sh-%sz\" />\n", c, num(px), num(py), num(pw), num(ph), num(pw)
    }
    END { print "</vector>" }
  ' "$1" > "$2"
}
# the launcher icon's layers sit in a 108 dp square; the bars stay inside the 66 dp circle that is never cut off
vector "$src/icon.svg" "$res/drawable/ic_launcher_foreground.xml" 0.1 108 ""
vector "$src/icon.svg" "$res/drawable/ic_launcher_monochrome.xml" 0.1 108 "#FF000000"
# the notification's icon: one colour, 24 dp, from the small drawing
vector "$src/icon-small.svg" "$res/drawable/ic_notification.xml" 0.0223214 24 "#FFFFFFFF"

echo "Done. Check in: assets/icon, packaging/macos/sonostune.icns and android/app/src/main/res."
