import contextlib
import glob
import os
import shlex
import subprocess

from renderers import strip_hash
from state import THEME_DIR


def run_quiet(cmd):
    with contextlib.suppress(OSError, subprocess.SubprocessError):
        subprocess.run(
            cmd,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=2,
            check=False,
        )


def osc_rgb(hex_color):
    h = strip_hash(hex_color)
    return f"rgb:{h[0:2]}/{h[2:4]}/{h[4:6]}"


def push_ghostty_osc(b):
    """Push live OSC color updates directly to every open Ghostty surface PTY."""
    palette = [
        b["base00"], b["base08"], b["base0B"], b["base0A"],
        b["base0D"], b["base0E"], b["base0C"], b["base05"],
        b["base03"], b["base08"], b["base0B"], b["base0A"],
        b["base0D"], b["base0E"], b["base0C"], b["base07"],
    ]
    seqs = [
        f"\033]10;{osc_rgb(b['base05'])}\033\\",
        f"\033]11;{osc_rgb(b['base00'])}\033\\",
        f"\033]12;{osc_rgb(b['base05'])}\033\\",
        f"\033]17;{osc_rgb(b['base02'])}\033\\",
        f"\033]19;{osc_rgb(b['base05'])}\033\\",
    ] + [f"\033]4;{i};{osc_rgb(col)}\033\\" for i, col in enumerate(palette)]
    payload = "".join(seqs).encode("ascii")

    uid = os.getuid()
    ptys = set()
    for proc in glob.glob("/proc/[0-9]*"):
        try:
            if os.stat(proc).st_uid != uid:
                continue
            with open(f"{proc}/comm", "r", encoding="utf-8") as f:
                comm = f.read().strip()
            if comm not in (".ghostty-wrappe", "ghostty"):
                continue
            for fd_link in glob.glob(f"{proc}/fd/*"):
                try:
                    if os.readlink(fd_link) != "/dev/ptmx":
                        continue
                    with open(fd_link.replace("/fd/", "/fdinfo/"), "r", encoding="utf-8") as f:
                        info = f.read()
                    for line in info.splitlines():
                        if line.startswith("tty-index:"):
                            idx = line.split(":", 1)[1].strip()
                            ptys.add(f"/dev/pts/{idx}")
                except OSError:
                    continue
        except OSError:
            continue

    for pts in sorted(ptys):
        try:
            fd = os.open(pts, os.O_WRONLY | os.O_NOCTTY | os.O_NONBLOCK)
            try:
                os.write(fd, payload)
            finally:
                os.close(fd)
        except OSError:
            pass


def reload_apps(b):
    fish_path = os.path.join(THEME_DIR, "fish.fish")
    # Live reloads (best-effort; safe during activation when session isn't running).
    # NixOS wrappers truncate process comm to 15 chars (e.g. `.ghostty-wrappe`).
    push_ghostty_osc(b)
    run_quiet(["quickshell", "ipc", "call", "theme", "reload"])
    run_quiet(["niri", "msg", "action", "load-config-file"])
    run_quiet(["pkill", "-USR2", "-x", ".ghostty-wrappe"])
    run_quiet(["pkill", "-USR2", "-x", "ghostty"])
    run_quiet(["pkill", "-USR1", "-x", "nvim"])
    run_quiet(["pkill", "-USR1", "-x", ".nvim-wrapped"])
    run_quiet(["fish", "-c", f"source {shlex.quote(fish_path)}"])

    uid = os.getuid()
    tmux_path = os.path.join(THEME_DIR, "tmux.conf")
    for pattern in (f"/run/user/{uid}/tmux-{uid}/*", f"/tmp/tmux-{uid}/*"):
        for sock in glob.glob(pattern):
            if os.path.basename(sock) == "dasi-scratch":
                continue
            run_quiet(["tmux", "-S", sock, "source-file", tmux_path])
