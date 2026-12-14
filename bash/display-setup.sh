#!/bin/sh
# Resolve RandR outputs by EDID serial, then the same layout as before.
set -eu

# ASUS XG43UQ, HP E232 portrait, HP E232 landscape
MAIN_SERIAL=1322131231233
PIVOT_SERIAL=3CQ71927RX
SIDE_SERIAL=3CQ719288Q

output_for_serial() {
	needle=$(printf '%s' "$1" | od -An -tx1 | tr -d ' \n')
	xrandr --props | awk -v n="$needle" '
		$2 == "connected" { o = $1 }
		$2 == "disconnected" { o = "" }
		{
			gsub(/[[:space:]]/, "")
			if (o != "" && index($0, n)) { print o; exit }
		}
	'
}

main=$(output_for_serial "$MAIN_SERIAL")
pivot=$(output_for_serial "$PIVOT_SERIAL")
side=$(output_for_serial "$SIDE_SERIAL")

xrandr \
	--output "$main" --primary --mode 3840x2160 --pos 0x0 --rotate normal \
	--output "$pivot" --mode 1920x1080 --pos 3840x0 --rotate left \
	--output "$side" --mode 1920x1080 --pos 4920x0 --rotate normal
