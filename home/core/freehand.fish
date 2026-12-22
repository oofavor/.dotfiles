if not set -q WAYLAND_DISPLAY[1]; and set -q XDG_RUNTIME_DIR[1]; and not set -q SSH_CONNECTION
  set -l display (systemctl --user show-environment 2>/dev/null | string replace -rf '^WAYLAND_DISPLAY=' "")
  if test -n "$display"; and test -S "$XDG_RUNTIME_DIR/$display"
    set -fx WAYLAND_DISPLAY "$display"
  end
end
command freehand $argv
