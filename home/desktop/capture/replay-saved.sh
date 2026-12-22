file="${1:-}"
[ -n "$file" ] || exit 0
printf '%s' "$file" | wl-copy
notify-send -a "Instant replay" -i video-x-generic "Last 60s saved (path copied)" "$file"
