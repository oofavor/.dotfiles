"""On-the-fly desktop theme switcher for Niri, Quickshell, Ghostty, tmux, Fish, Starship, Neovim, GTK, btop, and Zathura."""

import os
import random
import sys

from catalog import current_id, load_themes
from reload_apps import reload_apps
from renderers import render
from state import THEME_DIR, write_atomic


def apply_theme(theme, quiet=False):
    with open(os.environ["STARSHIP_TEMPLATE"], encoding="utf-8") as template:
        files = render(theme, THEME_DIR, template.read())
    for name, content in files.items():
        write_atomic(os.path.join(THEME_DIR, name), content)
    reload_apps(theme)
    if not quiet:
        print(f"Switched theme -> {theme['name']} ({theme['id']})")


def main():
    themes = load_themes()
    args = [a for a in sys.argv[1:] if a != "--quiet"]
    quiet = "--quiet" in sys.argv[1:]

    if not args or args[0] == "current":
        cid = current_id(themes)
        t = next(x for x in themes if x["id"] == cid)
        print(f"{t['id']}\t{t['name']}\t{t['category']}")
        return

    cmd = args[0]
    if cmd == "list":
        cid = current_id(themes)
        for t in themes:
            mark = "*" if t["id"] == cid else " "
            print(f"{mark} {t['id']:22s}  [{t['category']:10s}]  {t['name']} — {t['desc']}")
        return

    if cmd == "init":
        cid = current_id(themes)
        t = next(x for x in themes if x["id"] == cid)
        apply_theme(t, quiet=True)
        return

    if cmd in ("next", "prev"):
        cid = current_id(themes)
        idx = next(i for i, x in enumerate(themes) if x["id"] == cid)
        step = 1 if cmd == "next" else -1
        apply_theme(themes[(idx + step) % len(themes)], quiet=quiet)
        return

    if cmd == "random":
        cid = current_id(themes)
        pool = [t for t in themes if t["id"] != cid] or themes
        apply_theme(random.choice(pool), quiet=quiet)
        return

    q = cmd.lower()
    match = next((t for t in themes if t["id"] == q), None)
    if match is None:
        match = next((t for t in themes if t["name"].lower() == q), None)
    if match is None:
        match = next((t for t in themes if q in t["id"] or q in t["name"].lower()), None)
    if match is None:
        print(f"Unknown theme: {cmd}\nRun `theme-switch list` to see available themes.", file=sys.stderr)
        sys.exit(1)

    apply_theme(match, quiet=quiet)


if __name__ == "__main__":
    main()
