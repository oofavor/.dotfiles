"""Only notify for a command that finished outside the focused terminal."""

import json
import os
import subprocess as sp
import sys
from pathlib import Path


def visible(shell_pid):
    focused = json.loads(
        sp.check_output(["niri", "msg", "-j", "focused-window"], timeout=2)
    )
    pid = (focused or {}).get("pid")
    if not pid:
        return False
    processes = [shell_pid]
    if pane := os.getenv("TMUX_PANE"):
        clients = sp.check_output(
            ["tmux", "list-clients", "-F", "#{pane_id} #{client_pid}"],
            text=True,
            timeout=2,
        )
        processes = [
            line.split()[1]
            for line in clients.splitlines()
            if line.startswith(pane + " ")
        ]
    for child in processes:
        while int(child) > 1:
            if int(child) == pid:
                return True
            child = Path(f"/proc/{child}/stat").read_text().rsplit(")", 1)[1].split()[1]
    return False


if __name__ == "__main__":
    shell, status, duration = sys.argv[1:]
    try:
        if visible(shell):
            sys.exit(0)
    except (OSError, sp.SubprocessError, ValueError):
        pass
    title = "Command finished" if status == "0" else f"Command failed (exit {status})"
    sp.run(
        [
            "notify-send",
            "-a",
            "Fish",
            title,
            f"{Path.cwd().name} · {int(duration) // 1000}s",
        ],
        check=False,
    )
