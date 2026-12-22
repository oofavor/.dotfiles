hex=$(niri msg pick-color | awk '/^Hex:/ { print $2 }')
[ -n "$hex" ] || exit 0
printf '%s' "$hex" | wl-copy
notify-send -a "Color picker" "$hex" "Copied to clipboard"
