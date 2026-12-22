region=$(slurp -d) || exit 0
file="/tmp/snap-$(date +%Y%m%d-%H%M%S).png"
grim -g "$region" "$file"
if [ "${1:-}" = "--path" ]; then
  printf '%s' "$file" | wl-copy
  notify-send -a "Snap" "Path copied" "$file"
else
  wl-copy --type image/png < "$file"
  notify-send -a "Snap" "Image copied" "$file"
fi
