shell() { quickshell ipc call recorder "$1" >/dev/null 2>&1 || true; }

pidfile="${XDG_RUNTIME_DIR:-/tmp}/screen-replay.pid"
if [ -f "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; then
  kill -INT "$(cat "$pidfile")"
  rm -f "$pidfile"
  shell replayStopped
  notify-send -a "Instant replay" "Replay buffer stopped"
  exit 0
fi

dir="$RECORDINGS"
mkdir -p "$dir"
output=$(niri msg --json focused-output | jq -r .name)

gpu-screen-recorder -w "$output" -f 60 -a default_output -c mp4 -r 60 -replay-storage ram -o "$dir" -sc "$REPLAY_SAVED" &
rec_pid=$!
echo "$rec_pid" > "$pidfile"
shell replayStarted
notify-send -a "Instant replay" "60s RAM buffer armed on $output" "Mod+Ctrl+R to save clip"
wait "$rec_pid" || true
if [ "$(cat "$pidfile" 2>/dev/null || true)" = "$rec_pid" ]; then
  rm -f "$pidfile"
  shell replayStopped
fi
