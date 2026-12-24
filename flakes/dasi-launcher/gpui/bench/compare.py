"""Run from the launcher directory under the GPUI dev shell, with sway, grim and wtype on PATH."""

import hashlib
import json
import math
import os
import re
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

clock = time.monotonic
sleep = time.sleep
out = Path(sys.argv[1]).absolute()
out.mkdir(exist_ok=True)
rounds = int(sys.argv[2])
traces = []


def record():
    with (out / "server.log").open("wb") as log:
        for line in compositor.stderr:
            now = clock()
            if (
                b"wl_surface" in line
                or b"wl_keyboard" in line
                or b"layer_surface" in line
            ):
                traces.append((now, line))
                log.write(str(now).encode() + b" " + line)


def wait_for(test, timeout=8):
    deadline = clock() + timeout
    while not test():
        if clock() > deadline:
            raise TimeoutError("See logs in " + str(out))
        sleep(0.005)


def find(start, pattern):
    match = None
    regex = re.compile(pattern)
    cursor = start

    def poll():
        nonlocal match, cursor
        while cursor < len(traces):
            _at, line = traces[cursor]
            cursor += 1
            match = regex.search(line)
            if match:
                return True

    wait_for(poll)
    return traces[cursor - 1][0], match, cursor


def frame(start, surface):
    _, _, index = find(start, surface + rb"\.attach\(wl_buffer")
    return find(index, surface + rb"\.commit\(")[0]


def send(cmd, prefix=""):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.connect(str(ipc))
        start = clock()
        sock.sendall((json.dumps({"cmd": cmd, "prefix": prefix}) + "\n").encode())
    return start


def shot(name):
    path = out / (label + "-" + name + ".png")
    subprocess.run(
        ["grim", "-g", "70,54 760x492", str(path)],
        env=env,
        check=True,
    )

    return hashlib.sha256(path.read_bytes()).digest()


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    ipc = root / "launcher.sock"
    env = dict(
        os.environ,
        HOME=tmp,
        XDG_RUNTIME_DIR=tmp,
        XDG_STATE_HOME=tmp,
        XDG_CONFIG_HOME=tmp,
        XDG_CACHE_HOME=tmp,
        XDG_DATA_HOME=tmp,
        DASI_LAUNCHER_SOCK=str(ipc),
        DASI_GPUI_SOCK=str(ipc),
        DASI_QS_SOCK=tmp + "/no-qs",
        DASI_REDUCED_MOTION="1",
        WLR_BACKENDS="headless",
        WLR_RENDERER="pixman",
        WLR_LIBINPUT_NO_DEVICES="1",
    )
    for key in (
        "DISPLAY",
        "NIRI_SOCKET",
        "WAYLAND_DISPLAY",
        "SWAYSOCK",
        "DBUS_SESSION_BUS_ADDRESS",
        "WAYLAND_SOCKET",
    ):
        env.pop(key, None)
    cfg = root / "config"
    cfg.write_text("output * mode 900x600\n")
    compositor = subprocess.Popen(
        ["sway", "-c", cfg],
        env=dict(env, WAYLAND_DEBUG="server"),
        stderr=subprocess.PIPE,
    )
    thread = threading.Thread(target=record, daemon=True)
    thread.start()
    try:
        wait_for(lambda: any(p.is_socket() for p in root.glob("wayland-*")))
        env["WAYLAND_DISPLAY"] = str(
            next(p for p in root.glob("wayland-*") if p.is_socket())
        )
        seat = subprocess.Popen(["wtype", "-s", "120000"], env=env)
        sleep(0.2)
        for binary in sys.argv[3:]:
            label = Path(binary).name + "-" + Path(binary).parent.name
            with (out / (label + ".log")).open("wb") as err:
                app = subprocess.Popen(
                    [binary, "daemon"], env=env, stderr=err, stdout=err
                )
                try:
                    wait_for(ipc.is_socket)
                    # Populate the headless seat keymap before focus enters a layer.
                    sleep(1)
                    subprocess.run(["wtype", "a"], env=env, check=True)
                    sleep(1.5)
                    samples = []
                    for i in range(rounds + 1):
                        index = len(traces)
                        t = send("open")
                        layer, match, cursor = find(
                            index, rb"get_layer_surface.*?(wl_surface#\d+)"
                        )
                        if "launcher" in label:
                            _, match, cursor = find(
                                cursor, rb"get_subsurface.*?(wl_surface#\d+)"
                            )
                        surface = match[1]
                        ready = frame(cursor, surface)
                        sleep(0.41)
                        if not i:
                            before = shot("search")
                        index = len(traces)
                        subprocess.run(["wtype", "a"], env=env, check=True)
                        key, _, cursor = find(index, rb"wl_keyboard#\d+\.key\(.*?, 1\)")
                        typed = frame(cursor, surface)
                        sleep(0.1)
                        if not i and shot("letter") == before:
                            raise RuntimeError(f"{label} did not redraw after typing")
                        rss = (
                            int(
                                next(
                                    l.split()[1]
                                    for l in Path(f"/proc/{app.pid}/status")
                                    .read_text()
                                    .splitlines()
                                    if l.startswith("VmRSS:")
                                )
                            )
                            / 1024
                        )
                        values = {
                            "open_ms": (ready - t) * 1e3,
                            "layer_ms": (layer - t) * 1e3,
                            "key_ms": (typed - key) * 1e3,
                            "rss_mib": rss,
                        }
                        samples.append(values)
                        print(
                            label,
                            i,
                            {k: round(v, 2) for k, v in values.items()},
                            flush=True,
                        )
                        send("close")
                        sleep(0.19)
                    (out / (label + ".json")).write_text(json.dumps(samples, indent=2))
                    for k in samples[0]:
                        warm = sorted(row[k] for row in samples[1:])
                        print(
                            label,
                            k,
                            "warm median, p95:",
                            round(statistics.median(warm), 2),
                            round(warm[math.ceil(0.95 * rounds) - 1], 2),
                            flush=True,
                        )
                    for name, query in [
                        ("controls", "@"),
                        ("power", "@power "),
                        ("dashboard", "dashboard"),
                        ("emoji", ":"),
                    ]:
                        index = len(traces)
                        send("open", query)
                        wait_for(
                            lambda index=index: any(
                                b".attach(wl_buffer" in line
                                for _, line in traces[index:]
                            )
                        )
                        sleep(0.85)
                        shot(name)
                        send("close")
                        sleep(0.2)
                    app.terminate()
                    app.wait(timeout=4)
                finally:
                    if app.poll() is None:
                        app.kill()
                        app.wait()
                    ipc.unlink(missing_ok=True)
    finally:
        if "seat" in locals():
            seat.terminate()
            seat.wait()
        compositor.terminate()
        compositor.wait(timeout=5)
        thread.join(timeout=1)
