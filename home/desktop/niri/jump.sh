pattern="$1"
shift

focused_app=$(niri msg --json focused-window 2>/dev/null | jq -r '.app_id // empty')
if [ -n "$focused_app" ] && printf '%s' "$focused_app" | grep -Eq "$pattern"; then
  exec niri msg action focus-window-previous
fi

target_id=$(niri msg --json windows 2>/dev/null | jq -r --arg re "$pattern" '
  first(.[] | select((.app_id // "") | test($re)) | .id) // empty
')
if [ -n "$target_id" ]; then
  exec niri msg action focus-window --id "$target_id"
fi

exec "$@"
