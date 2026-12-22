# Detaching closes only the Ghostty client. Keep the shell on a private server.
id=$(niri msg -j windows | jq -r 'first(.[] | select(.app_id == "dev.dasi.Scratchpad") | .id) // empty')
if [[ -n "$id" ]]; then
  if [[ $(niri msg -j focused-window | jq -r '.id') == "$id" ]]; then
    exec tmux -L dasi-scratch detach-client -s scratch
  fi
  desk=$(niri msg -j workspaces | jq -r '.[] | select(.is_focused) | .name // .idx')
  niri msg action move-window-to-workspace --window-id "$id" "$desk"
  exec niri msg action focus-window --id "$id"
fi
exec ghostty --gtk-single-instance=false --class=dev.dasi.Scratchpad \
  -e tmux -L dasi-scratch -f /dev/null new-session -As scratch
