shell() { quickshell ipc call recorder "$1" >/dev/null 2>&1 || true; }

pidfile="${XDG_RUNTIME_DIR:-/tmp}/screen-record.pid"
if [ -f "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; then
  kill -INT "$(cat "$pidfile")"
  exit 0
fi

dir="$RECORDINGS"
mkdir -p "$dir"
file="$dir/$(date +%Y-%m-%d_%H-%M-%S).mp4"
output=$(niri msg --json focused-output | jq -r .name)

gpu-screen-recorder -w "$output" -f 60 -a default_output -o "$file" &
rec_pid=$!
echo "$rec_pid" > "$pidfile"
shell started
notify-send -a "Screen recorder" -i media-record "Recording $output" "Mod+Shift+R again to stop"

status=0
wait "$rec_pid" || status=$?
if [ "$(cat "$pidfile" 2>/dev/null || true)" = "$rec_pid" ]; then
  rm -f "$pidfile"
  shell stopped
fi
if [ -s "$file" ]; then
  notify-send -a "Screen recorder" -i video-x-generic "Recording saved" "$file"
else
  notify-send -a "Screen recorder" -u critical "Recording failed" "gpu-screen-recorder exited with $status"
fi
