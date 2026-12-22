pidfile="${XDG_RUNTIME_DIR:-/tmp}/screen-replay.pid"
if [ -f "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; then
  kill -USR1 "$(cat "$pidfile")"
else
  notify-send -a "Instant replay" "Replay buffer is off" "Press Mod+Alt+R to arm 60s buffer"
fi
