function __command_done --inherit-variable python --inherit-variable notify_script --on-event fish_postexec
  set -l result $status
  test "$CMD_DURATION" -ge 15000; or return
  set -q NIRI_SOCKET; or return
  set -q SSH_CONNECTION; and return
  contains -- $result 130 143; and return
  string match -qr '^\s*(n?vim|less|man|ssh|tmux|tms|fzf|btop|top|htop|worktrees)(\s|$)' -- "$argv[1]"; and return
  "$python" "$notify_script" $fish_pid $result $CMD_DURATION >/dev/null 2>&1 &
  disown $last_pid
end
